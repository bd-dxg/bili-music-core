mod common;

use bili_music_core::audio_core::{
    AudioEngine, FnSource, PlaybackState, ResolvedAudio, StaticSource,
};
use common::{load_fixture, MockConfig, MockServer};
use std::sync::atomic::{AtomicUsize, Ordering};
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
#[ignore = "requires Windows audio device and target/research/audio-30232.m4s fixture"]
fn normal_playback_pause_resume_stop_and_replay() {
    let body = load_fixture();
    let server = MockServer::start(MockConfig {
        body,
        fail_first_status: None,
        drop_after: None,
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    println!("output info: {:?}", engine.output_info());
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    assert!(
        wait_until(Duration::from_secs(15), || {
            engine.stats().frames_read > 24_000
        }),
        "未开始正常播放: state={:?} err={:?} stats={:?}",
        engine.state(),
        engine.last_error(),
        engine.stats()
    );
    assert_eq!(engine.state(), PlaybackState::Playing);
    assert_eq!(engine.last_error(), None);
    let before_pause = engine.stats().frames_read;

    engine.pause();
    assert_eq!(engine.state(), PlaybackState::Paused);
    assert!(wait_until(Duration::from_secs(2), || {
        let a = engine.stats().frames_read;
        std::thread::sleep(Duration::from_millis(120));
        let b = engine.stats().frames_read;
        a == b || b - a <= 4096
    }));
    let paused_frames = engine.stats().frames_read;
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        engine.stats().frames_read <= paused_frames + 4096,
        "暂停后仍在持续消费帧: {} -> {}",
        paused_frames,
        engine.stats().frames_read
    );
    assert!(engine.stats().frames_read >= before_pause);

    engine.resume();
    assert_eq!(engine.state(), PlaybackState::Playing);
    let resumed = engine.stats().frames_read;
    assert!(
        wait_until(Duration::from_secs(3), || {
            engine.stats().frames_read > resumed + 4800
        }),
        "恢复后未继续播放"
    );

    engine.stop();
    assert_eq!(engine.state(), PlaybackState::Stopped);
    std::thread::sleep(Duration::from_millis(120));
    let stopped = engine.stats().frames_read;
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(engine.stats().frames_read, stopped, "停止后仍有帧被消费");

    // 再次播放同一音源，确认旧解码/网络线程被释放且可重新启动
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    assert!(
        wait_until(Duration::from_secs(10), || {
            engine.stats().frames_read > 4800
        }),
        "停止后重新播放失败: state={:?} err={:?}",
        engine.state(),
        engine.last_error()
    );
    engine.stop();
}

#[test]
#[ignore = "requires Windows audio device and target/research/audio-30232.m4s fixture"]
fn rapid_switching_keeps_latest_track_and_releases_old_resources() {
    let body = load_fixture();
    let server_a = MockServer::start(MockConfig {
        body: body.clone(),
        fail_first_status: None,
        drop_after: None,
    });
    let server_b = MockServer::start(MockConfig {
        body,
        fail_first_status: None,
        drop_after: None,
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    for i in 0..12 {
        let url = if i % 2 == 0 {
            server_a.url.clone()
        } else {
            server_b.url.clone()
        };
        engine.play(Arc::new(StaticSource::from_urls(vec![url])));
    }
    engine.play(Arc::new(StaticSource::from_urls(vec![
        server_b.url.clone(),
    ])));
    assert!(
        wait_until(Duration::from_secs(15), || {
            engine.stats().frames_read > 24_000
        }),
        "快速切歌后最终曲目未播放: state={:?} err={:?} stats={:?}",
        engine.state(),
        engine.last_error(),
        engine.stats()
    );
    assert_eq!(engine.last_error(), None);
    engine.stop();
}

#[test]
#[ignore = "requires Windows audio device and target/research/audio-30232.m4s fixture"]
fn immediate_stop_after_play_settles_stopped() {
    let body = load_fixture();
    let server = MockServer::start(MockConfig {
        body,
        fail_first_status: None,
        drop_after: None,
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    engine.stop();
    assert!(wait_until(Duration::from_secs(2), || {
        engine.state() == PlaybackState::Stopped
    }));
    std::thread::sleep(Duration::from_millis(250));
    let frozen = engine.stats().frames_read;
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(engine.state(), PlaybackState::Stopped);
    assert_eq!(engine.stats().frames_read, frozen, "停止后仍在播放旧会话");
    assert_eq!(engine.last_error(), None);
}

#[test]
#[ignore = "requires Windows audio device and target/research/audio-30232.m4s fixture"]
fn network_interruption_recovers_with_range_resume() {
    let body = load_fixture();
    let body_len = body.len();
    let server = MockServer::start(MockConfig {
        body,
        fail_first_status: None,
        drop_after: Some((1, 150_000)),
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(Arc::new(StaticSource::from_urls(vec![server.url.clone()])));
    assert!(
        wait_until(Duration::from_secs(20), || {
            let ranges = server.ranges.lock().unwrap();
            let has_range = ranges
                .iter()
                .flatten()
                .any(|r| r.starts_with("bytes="));
            engine.stats().frames_read > 48_000
                && engine.stats().network_retries >= 1
                && server.requests.load(Ordering::SeqCst) >= 2
                && has_range
        }),
        "断线后未恢复: state={:?} err={:?} stats={:?} ranges={:?}",
        engine.state(),
        engine.last_error(),
        engine.stats(),
        server.ranges.lock().unwrap()
    );
    assert_eq!(engine.last_error(), None);
    assert!(server.requests.load(Ordering::SeqCst) >= 2);
    let ranges = server.ranges.lock().unwrap().clone();
    let resumed = ranges.iter().flatten().find(|r| r.starts_with("bytes="));
    assert!(resumed.is_some(), "未发送 Range 续传请求: {ranges:?}");
    let start: usize = resumed
        .unwrap()
        .trim_start_matches("bytes=")
        .split('-')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(start > 0 && start < body_len, "续传偏移异常: {start}");
    engine.stop();
}

#[test]
#[ignore = "requires Windows audio device and target/research/audio-30232.m4s fixture"]
fn expired_url_is_refreshed_by_resolver() {
    let body = load_fixture();
    let expired_server = MockServer::start(MockConfig {
        body: body.clone(),
        fail_first_status: Some((999, 403)),
        drop_after: None,
    });
    let fresh_server = MockServer::start(MockConfig {
        body,
        fail_first_status: None,
        drop_after: None,
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_source = calls.clone();
    let expired_url = expired_server.url.clone();
    let fresh_url = fresh_server.url.clone();
    let source = FnSource::new(move || {
        let n = calls_for_source.fetch_add(1, Ordering::SeqCst);
        let url = if n == 0 {
            expired_url.clone()
        } else {
            fresh_url.clone()
        };
        Box::pin(async move { Ok(ResolvedAudio::new(vec![url])) })
    });
    let engine = AudioEngine::new().expect("打开音频输出设备");
    engine.play(Arc::new(source));
    assert!(
        wait_until(Duration::from_secs(15), || {
            engine.stats().frames_read > 24_000
        }),
        "URL 过期刷新后未播放: state={:?} err={:?} stats={:?}",
        engine.state(),
        engine.last_error(),
        engine.stats()
    );
    assert_eq!(engine.last_error(), None);
    assert_eq!(engine.stats().url_refreshes, 1);
    assert!(expired_server.requests.load(Ordering::SeqCst) >= 1);
    assert!(fresh_server.requests.load(Ordering::SeqCst) >= 1);
    engine.stop();
}
