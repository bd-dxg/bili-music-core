use std::fs;
use std::time::{Duration, SystemTime};

use image::ImageEncoder;
use image::{ImageFormat, Rgb, RgbImage};

use crate::cover::COVER_THUMB_SIZE;
use crate::cover::fetch::{is_allowed_cover_url, process_and_store};
use crate::cover::store::CoverStore;
use crate::cover::thumbnail::{decode_thumbnail, encode_thumbnail};

const URL: &str = "https://i0.hdslb.com/bfs/archive/sample.jpg";

fn temp_store(prefix: &str, limit: u64) -> (CoverStore, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "bilimusic-cover-test-{prefix}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let store = CoverStore::new(&root, limit);
    store.ensure_dir().unwrap();
    (store, root)
}

fn sample_png(width: u32, height: u32) -> Vec<u8> {
    let mut image = RgbImage::new(width, height);
    for (x, _, pixel) in image.enumerate_pixels_mut() {
        *pixel = if x < width / 2 {
            Rgb([220, 40, 40])
        } else {
            Rgb([40, 60, 220])
        };
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    bytes
}

fn sample_jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([80, 160, 90]));
    let mut bytes = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Jpeg)
        .unwrap();
    bytes
}

#[test]
fn cover_url_whitelist_only_allows_bilibili_https_hosts() {
    assert!(is_allowed_cover_url(
        "https://i0.hdslb.com/bfs/archive/a.jpg"
    ));
    assert!(is_allowed_cover_url(
        "https://archive.biliimg.com/bfs/archive/a.jpg"
    ));
    assert!(!is_allowed_cover_url(
        "http://i0.hdslb.com/bfs/archive/a.jpg"
    ));
    assert!(!is_allowed_cover_url(
        "https://i0.hdslb.com.evil.example/a.jpg"
    ));
    assert!(!is_allowed_cover_url(
        "https://user:pass@i0.hdslb.com/a.jpg"
    ));
    assert!(!is_allowed_cover_url("https://example.com/a.jpg"));
    assert!(!is_allowed_cover_url(""));
}

#[test]
fn cover_file_name_is_opaque_and_deterministic() {
    let first = CoverStore::file_name(URL);
    let second = CoverStore::file_name(URL);
    assert_eq!(first, second);
    assert_eq!(first.len(), 32);
    assert!(!first.contains("hdslb"));
    assert!(!first.contains('/'));
    assert_ne!(
        first,
        CoverStore::file_name("https://i0.hdslb.com/bfs/archive/other.jpg")
    );
}

#[test]
fn thumbnail_is_center_cropped_square_jpeg() {
    // 宽 320 高 160 的左红右蓝图，裁切到正方形后左边缘应为红色、右边缘为蓝色。
    let png = sample_png(320, 160);
    let (jpeg, decoded) = encode_thumbnail(&png).unwrap();
    assert_eq!(decoded.width, COVER_THUMB_SIZE);
    assert_eq!(decoded.height, COVER_THUMB_SIZE);
    assert_eq!(
        decoded.rgba.len(),
        (COVER_THUMB_SIZE * COVER_THUMB_SIZE * 4) as usize
    );
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));

    let reloaded = decode_thumbnail(&jpeg).unwrap();
    assert_eq!(reloaded.width, COVER_THUMB_SIZE);
    assert_eq!(reloaded.height, COVER_THUMB_SIZE);
    assert_eq!(reloaded.rgba.len(), decoded.rgba.len());

    // 检查左右两侧主色（JPEG 压缩允许少量误差）。
    let pixel = |rgba: &[u8], x: u32| {
        let idx = ((80 * COVER_THUMB_SIZE + x) * 4) as usize;
        (rgba[idx], rgba[idx + 1], rgba[idx + 2])
    };
    let left = pixel(&reloaded.rgba, 4);
    let right = pixel(&reloaded.rgba, COVER_THUMB_SIZE - 5);
    assert!(left.0 > 150 && left.2 < 100, "left={left:?}");
    assert!(right.2 > 150 && right.0 < 100, "right={right:?}");
}

#[test]
fn invalid_image_bytes_are_rejected() {
    assert!(encode_thumbnail(b"not an image").is_err());
}

#[test]
fn process_and_store_writes_cache_and_reuses_hit() {
    let (store, root) = temp_store("hit", 200 * 1024 * 1024);
    let image = process_and_store(&store, URL, &sample_jpeg(200, 120)).unwrap();
    assert!(image.path.is_file());
    assert_eq!(image.path, store.path_for(URL));
    assert_eq!(image.width, COVER_THUMB_SIZE);
    assert_eq!(image.height, COVER_THUMB_SIZE);

    // 第二次传入坏数据仍命中缓存，证明未重复解码/覆盖。
    let cached = process_and_store(&store, URL, b"broken").unwrap();
    assert_eq!(cached.rgba, image.rgba);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn prune_removes_oldest_files_over_limit() {
    let (store, root) = temp_store("prune", 120);
    let url_a = "https://i0.hdslb.com/bfs/archive/a.jpg";
    let url_b = "https://i0.hdslb.com/bfs/archive/b.jpg";
    let path_a = store.write_cached(url_a, &[1u8; 80]).unwrap();
    let path_b = store.write_cached(url_b, &[2u8; 80]).unwrap();
    let old = SystemTime::now() - Duration::from_secs(120);
    fs::File::options()
        .write(true)
        .open(&path_a)
        .unwrap()
        .set_modified(old)
        .unwrap();

    let total = store.prune().unwrap();
    assert!(total <= 120);
    assert!(!path_a.exists(), "最旧文件应被清理");
    assert!(path_b.exists(), "较新文件应保留");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn read_cached_refreshes_access_time() {
    let (store, root) = temp_store("touch", 200 * 1024 * 1024);
    let path = store.write_cached(URL, &[9u8; 32]).unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(store.read_cached(URL).is_some());
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    assert!(modified > old + Duration::from_secs(60));
    let _ = fs::remove_dir_all(root);
}
