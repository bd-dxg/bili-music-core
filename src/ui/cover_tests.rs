use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use bili_music_core::cover::{CoverError, CoverImage};

use crate::platform::PlatformPlaybackState;
use crate::ui::cover::MAX_COVER_IMAGES;
use crate::ui::cover_worker::CoverWorker;
use crate::ui::model::{CoverCommand, CoverEvent, UiSong};
use crate::ui::test_support::Harness;

const URL_A: &str = "https://i0.hdslb.com/bfs/archive/a.jpg";
const URL_B: &str = "https://i0.hdslb.com/bfs/archive/b.jpg";
const URL_C: &str = "https://i0.hdslb.com/bfs/archive/c.jpg";

fn song_with_cover(id: i64, cover: &str) -> UiSong {
    UiSong {
        id,
        bvid: format!("BVcover0000{id}"),
        cid: 1,
        title: format!("歌曲{id}"),
        artist: "测试UP主".to_string(),
        duration: 180,
        favorite: false,
        accent: 0,
        cover: cover.to_string(),
        cache_status: None,
        page: None,
    }
}

fn ready_event(url: &str, width: u32, height: u32, pixels: Vec<u8>) -> CoverEvent {
    CoverEvent::Ready {
        url: url.to_string(),
        path: PathBuf::from(format!("C:/covers/{}.jpg", width)),
        width,
        height,
        pixels,
    }
}

#[test]
fn request_missing_covers_prioritizes_current_song_and_dedups() {
    let mut harness = Harness::in_memory();
    harness.state.current_song = Some(song_with_cover(9, URL_C));
    harness.state.songs = vec![
        song_with_cover(1, URL_A),
        song_with_cover(2, URL_B),
        song_with_cover(3, URL_A),
    ];
    let (tx, rx) = mpsc::channel();
    harness.state.request_missing_covers(&tx);
    let urls: Vec<String> = rx
        .try_iter()
        .map(|command| match command {
            CoverCommand::Request { url } => url,
            CoverCommand::Shutdown => unreachable!(),
        })
        .collect();
    assert_eq!(
        urls,
        vec![URL_C.to_string(), URL_A.to_string(), URL_B.to_string()]
    );

    // 仍在加载中时重复调用不会再发请求。
    assert!(harness.state.covers.is_pending(URL_A));
    harness.state.request_missing_covers(&tx);
    assert!(rx.try_iter().next().is_none());

    // 失败后的 URL 不再重试请求。
    harness.state.handle_cover_event(CoverEvent::Failed {
        url: URL_A.to_string(),
    });
    harness.state.request_missing_covers(&tx);
    assert!(rx.try_iter().next().is_none());
    assert!(harness.state.covers.is_failed(URL_A));
}

#[test]
fn cover_ready_event_stores_pixels_path_and_renders_in_models() {
    let mut harness = Harness::in_memory();
    harness.state.songs = vec![song_with_cover(1, URL_A)];
    let pixels = vec![200u8; 4];
    harness
        .state
        .handle_cover_event(ready_event(URL_A, 1, 1, pixels.clone()));

    let stored = harness.state.covers.pixels(URL_A).unwrap();
    assert_eq!(stored.width, 1);
    assert_eq!(stored.height, 1);
    assert_eq!(stored.rgba, pixels);
    assert_eq!(
        harness.state.cover_path(URL_A),
        Some(PathBuf::from("C:/covers/1.jpg"))
    );

    let snapshot = harness.snapshot();
    assert_eq!(snapshot.songs[0].cover.size().width, 1);
    assert_eq!(snapshot.songs[0].cover.size().height, 1);

    harness.state.current_song = Some(song_with_cover(1, URL_A));
    let snapshot = harness.snapshot();
    assert_eq!(snapshot.current_cover.size().width, 1);

    // SMTC 使用的当前曲目信息也带上了本地封面路径。
    let (_, _, _, cover) = harness.state.platform_now_playing();
    assert_eq!(cover, Some(PathBuf::from("C:/covers/1.jpg")));
    assert_eq!(
        harness.snapshot().songs[0].cover.size().width,
        1,
        "重复快照应复用缓存图像"
    );
}

#[test]
fn invalid_cover_pixels_mark_failed() {
    let mut harness = Harness::in_memory();
    harness
        .state
        .handle_cover_event(ready_event(URL_B, 4, 4, vec![1, 2, 3]));
    assert!(harness.state.covers.is_failed(URL_B));
    assert!(harness.state.covers.pixels(URL_B).is_none());
}

#[test]
fn cover_pixel_cache_is_bounded() {
    let mut harness = Harness::in_memory();
    for index in 0..(MAX_COVER_IMAGES + 5) {
        let url = format!("https://i0.hdslb.com/bfs/archive/{index}.jpg");
        harness
            .state
            .handle_cover_event(ready_event(&url, 1, 1, vec![1, 2, 3, 255]));
    }
    assert_eq!(harness.state.covers.image_count(), MAX_COVER_IMAGES);
    assert!(
        harness
            .state
            .covers
            .pixels("https://i0.hdslb.com/bfs/archive/0.jpg")
            .is_none()
    );
    assert!(
        harness
            .state
            .covers
            .pixels(&format!(
                "https://i0.hdslb.com/bfs/archive/{}.jpg",
                MAX_COVER_IMAGES + 4
            ))
            .is_some()
    );
}

#[test]
fn state_remains_send_and_sync_for_background_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<crate::ui::state::AppState>();
}

#[test]
fn cover_worker_emits_ready_and_failed_events() {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let worker = CoverWorker::spawn_with(
        command_tx.clone(),
        command_rx,
        move |event| {
            let _ = event_tx.send(event);
        },
        |url| {
            if url.contains("broken") {
                Err(CoverError::Decode("bad image".to_string()))
            } else {
                Ok(CoverImage {
                    path: PathBuf::from("C:/covers/ok.jpg"),
                    width: 2,
                    height: 2,
                    rgba: vec![9; 16],
                })
            }
        },
    );

    command_tx
        .send(CoverCommand::Request {
            url: URL_A.to_string(),
        })
        .unwrap();
    match event_rx.recv_timeout(Duration::from_secs(2)).unwrap() {
        CoverEvent::Ready {
            url,
            path,
            width,
            height,
            pixels,
        } => {
            assert_eq!(url, URL_A);
            assert_eq!(path, PathBuf::from("C:/covers/ok.jpg"));
            assert_eq!((width, height), (2, 2));
            assert_eq!(pixels, vec![9; 16]);
        }
        other => panic!("应返回 Ready 事件，实际: {other:?}"),
    }

    command_tx
        .send(CoverCommand::Request {
            url: "https://i0.hdslb.com/broken.jpg".to_string(),
        })
        .unwrap();
    match event_rx.recv_timeout(Duration::from_secs(2)).unwrap() {
        CoverEvent::Failed { url } => assert_eq!(url, "https://i0.hdslb.com/broken.jpg"),
        other => panic!("应返回 Failed 事件，实际: {other:?}"),
    }
    drop(worker);
}

#[test]
fn cover_path_drives_platform_now_playing_even_before_playback_state() {
    let mut harness = Harness::in_memory();
    harness.state.current_song = Some(song_with_cover(1, URL_A));
    let (_, _, state, cover) = harness.state.platform_now_playing();
    assert_eq!(state, PlatformPlaybackState::Stopped);
    assert!(cover.is_none());
    harness
        .state
        .handle_cover_event(ready_event(URL_A, 1, 1, vec![0; 4]));
    let (_, _, _, cover) = harness.state.platform_now_playing();
    assert_eq!(cover, Some(PathBuf::from("C:/covers/1.jpg")));
}
