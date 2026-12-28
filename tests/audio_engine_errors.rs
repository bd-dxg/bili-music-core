mod common;

use bili_music_core::audio_core::{AudioEngine, PlaybackError, PlaybackState, StaticSource};
use bili_music_core::bilibili::{BilibiliClient, BilibiliTrack};
use common::{MockConfig, MockServer};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    cond()
}

#[test]
#[ignore = "requires Windows audio device"]
fn decode_failure_sets_error_and_does_not_crash() {
    let server = MockServer::start(MockConfig {
        body: b"this is definitely not an mp4 audio stream".to_vec(),
        fail_first_status: None,
        drop_after: None,
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    assert!(
        wait_until(Duration::from_secs(8), || {
            engine.state() == PlaybackState::Error
        }),
        "错误音源未进入 Error 状态: {:?}",
        engine.state()
    );
    assert!(matches!(
        engine.last_error(),
        Some(PlaybackError::Unsupported(_) | PlaybackError::Decode(_))
    ));
    assert_eq!(engine.stats().frames_read, 0);
    engine.stop();
}

#[test]
#[ignore = "requires Windows audio device"]
fn persistent_http_failure_sets_error() {
    let server = MockServer::start(MockConfig {
        body: vec![0u8; 1024],
        fail_first_status: Some((999, 403)),
        drop_after: None,
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    assert!(
        wait_until(Duration::from_secs(8), || {
            engine.state() == PlaybackState::Error
        }),
        "持续 403 未进入 Error 状态: {:?}",
        engine.state()
    );
    assert_eq!(engine.last_error(), Some(PlaybackError::Http(403)));
    engine.stop();
}

#[test]
#[ignore = "requires Windows audio device and live Bilibili network"]
fn live_bilibili_aac_stream_plays() {
    let client = Arc::new(BilibiliClient::new(None).expect("create client"));
    let track = Arc::new(BilibiliTrack::new(client, "BV1GJ411x7h7", None));
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(track);
    assert!(
        wait_until(Duration::from_secs(30), || {
            engine.stats().frames_read > 48_000
        }),
        "真实 B 站音源未播放: state={:?} err={:?} stats={:?}",
        engine.state(),
        engine.last_error(),
        engine.stats()
    );
    assert_eq!(engine.last_error(), None);
    assert!(engine.stats().bytes_received > 100_000);
    assert_eq!(engine.state(), PlaybackState::Playing);
    engine.stop();
}
