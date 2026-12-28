// Phase 1A 真实音源验证：匿名请求公开 B 站视频 playurl，下载 DASH 音轨并用 Symphonia 探测/解码。
// 运行：cargo test --test live_bilibili_probe -- --ignored --nocapture

use serde::Deserialize;
use std::io::Write;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const BVID: &str = "BV1GJ411x7h7";

#[derive(Deserialize)]
struct Api<T> {
    code: i64,
    message: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct ViewData {
    bvid: String,
    title: String,
    cid: i64,
}

#[derive(Deserialize)]
struct PlayData {
    dash: Option<Dash>,
}

#[derive(Deserialize)]
struct Dash {
    #[serde(default)]
    audio: Vec<DashAudio>,
}

#[derive(Deserialize)]
struct DashAudio {
    id: u32,
    codecs: String,
    #[serde(rename = "mimeType", default)]
    mime_type: String,
    #[serde(default)]
    bandwidth: u64,
    #[serde(rename = "baseUrl", default)]
    base_url: String,
    #[serde(rename = "base_url", default)]
    base_url_snake: String,
}

impl DashAudio {
    fn url(&self) -> &str {
        if self.base_url.is_empty() {
            &self.base_url_snake
        } else {
            &self.base_url
        }
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(UA)
        .build()
        .expect("client")
}

async fn get_json<T: for<'de> Deserialize<'de>>(url: &str) -> T {
    let resp = client()
        .get(url)
        .header("Referer", "https://www.bilibili.com/")
        .header("Origin", "https://www.bilibili.com")
        .send()
        .await
        .expect("send")
        .error_for_status()
        .expect("status");
    resp.json::<T>().await.expect("json")
}

fn probe_and_decode(path: &std::path::Path, non_seekable: bool) {
    struct NoSeek(std::fs::File);
    impl std::io::Read for NoSeek {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl std::io::Seek for NoSeek {
        fn seek(&mut self, _pos: std::io::SeekFrom) -> std::io::Result<u64> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "non-seekable stream",
            ))
        }
    }
    impl symphonia::core::io::MediaSource for NoSeek {
        fn is_seekable(&self) -> bool {
            false
        }
        fn byte_len(&self) -> Option<u64> {
            None
        }
    }

    let src = if non_seekable {
        Box::new(NoSeek(std::fs::File::open(path).expect("open"))) as Box<dyn symphonia::core::io::MediaSource>
    } else {
        Box::new(std::fs::File::open(path).expect("open")) as Box<dyn symphonia::core::io::MediaSource>
    };
    let mss = MediaSourceStream::new(src, Default::default());
    let mut hint = Hint::new();
    hint.with_extension("m4s");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .expect("symphonia 无法探测该容器");

    let track = format
        .default_track(TrackType::Audio)
        .expect("没有音频轨")
        .clone();
    let codec_params = track
        .codec_params
        .as_ref()
        .expect("缺少 codec 参数")
        .audio()
        .expect("不是音频 codec 参数");
    println!(
        "  symphonia track id={} codec={:?} profile={:?} sample_rate={:?} channels={:?} frames_per_block={:?}",
        track.id,
        codec_params.codec,
        codec_params.profile,
        codec_params.sample_rate,
        codec_params.channels,
        codec_params.frames_per_block
    );

    let mut decoder = match symphonia::default::get_codecs()
        .make_audio_decoder(codec_params, &AudioDecoderOptions::default())
    {
        Ok(decoder) => decoder,
        Err(err) => {
            println!("  symphonia 不支持该解码器: {err}");
            return;
        }
    };

    let track_id = track.id;
    let mut packets = 0u64;
    let mut decoded_frames = 0usize;
    let mut decode_errors = 0u64;
    let mut out_rate = 0u32;
    let mut out_channels = 0usize;
    while let Some(packet) = format.next_packet().expect("读取 packet 失败") {
        if packet.track_id != track_id {
            continue;
        }
        packets += 1;
        match decoder.decode(&packet) {
            Ok(audio_buf) => {
                out_rate = audio_buf.spec().rate();
                out_channels = audio_buf.spec().channels().count();
                decoded_frames += audio_buf.frames();
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => decode_errors += 1,
            Err(err) => {
                println!("  解码终止: {err}");
                break;
            }
        }
    }
    println!(
        "  packets={packets} decoded_frames={decoded_frames} ({:.1}s) decode_errors={decode_errors} out_rate={out_rate} out_channels={out_channels}",
        decoded_frames as f64 / out_rate.max(1) as f64
    );
}

#[tokio::test]
#[ignore = "requires live Bilibili network access"]
async fn probe_public_bilibili_audio_formats() {
    let view: Api<ViewData> = get_json(&format!(
        "https://api.bilibili.com/x/web-interface/view?bvid={BVID}"
    ))
    .await;
    let view = view.data.expect("view data");
    println!("view: {} {} cid={}", view.bvid, view.title, view.cid);

    let play: Api<PlayData> = get_json(&format!(
        "https://api.bilibili.com/x/player/playurl?bvid={BVID}&cid={}&qn=80&fnver=0&fnval=4048&fourk=0&voice_balance=1",
        view.cid
    ))
    .await;
    assert_eq!(play.code, 0, "playurl failed: {}", play.message);
    let dash = play.data.and_then(|d| d.dash).expect("dash");

    let dir = std::path::Path::new("target/research");
    std::fs::create_dir_all(dir).expect("mkdir");
    for audio in &dash.audio {
        println!(
            "audio id={} codecs={} mime={} bw={}",
            audio.id, audio.codecs, audio.mime_type, audio.bandwidth
        );
        let resp = client()
            .get(audio.url())
            .header("Referer", "https://www.bilibili.com/")
            .header("Origin", "https://www.bilibili.com")
            .send()
            .await
            .expect("fetch audio")
            .error_for_status()
            .expect("audio status");
        println!(
            "  http={} content-type={:?} content-length={:?} accept-ranges={:?}",
            resp.status(),
            resp.headers().get("content-type"),
            resp.headers().get("content-length"),
            resp.headers().get("accept-ranges")
        );
        let path = dir.join(format!("audio-{}.m4s", audio.id));
        let mut file = std::fs::File::create(&path).expect("create");
        let mut resp = resp;
        let mut total = 0u64;
        while let Some(chunk) = resp.chunk().await.expect("chunk") {
            file.write_all(&chunk).expect("write");
            total += chunk.len() as u64;
        }
        drop(file);
        println!("  downloaded {total} bytes -> {}", path.display());
        probe_and_decode(&path, false);
        println!("  [non-seekable 流式读取验证]");
        probe_and_decode(&path, true);
    }
}
