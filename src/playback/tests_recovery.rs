use super::backend::{AudioFactory, SourceProvider};
use super::controller::PlaybackController;
use super::test_support::*;
use super::types::*;
use crate::audio_core::{PlaybackError, PlaybackState};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[test]
fn recover_after_suspend_rebuilds_engine_and_resumes_at_position() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    assert_eq!(fake.lock().starts, vec![0]);

    controller.send(PlaybackCommand::RecoverAfterSuspend {
        position_secs: 30.0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
            && events.iter().any(|event| {
                matches!(
                    event,
                    PlaybackEvent::Progress {
                        position_secs,
                        ..
                    } if (*position_secs - 30.0).abs() < 0.01
                )
            })
    });
    let inner = fake.lock();
    assert!(inner.stops >= 1, "恢复时应先停止旧引擎");
    assert_eq!(inner.starts, vec![0, 30_000]);
    assert_eq!(inner.state, Some(PlaybackState::Playing));
}

#[test]
fn recover_after_suspend_without_queue_is_noop() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::RecoverAfterSuspend {
        position_secs: 12.0,
    });
    std::thread::sleep(std::time::Duration::from_millis(180));
    assert!(fake.lock().starts.is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[test]
fn recover_after_suspend_retries_transient_device_error() {
    let events = EventLog::default();
    let (fake, ok_factory) = FakeAudio::new();
    let inner = Arc::new(Mutex::new(ok_factory));
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempt_count = Arc::clone(&attempts);
    let factory: AudioFactory = Box::new(move || {
        let n = attempt_count.fetch_add(1, Ordering::SeqCst);
        // 首次播放建引擎成功；恢复时前两次设备尚未就绪，第三次成功。
        if n == 1 || n == 2 {
            return Err(PlaybackError::Device("没有可用的音频输出设备".into()));
        }
        let mut factory = inner.lock().unwrap_or_else(|err| err.into_inner());
        factory()
    });
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider: Arc<dyn SourceProvider> = Arc::new(RecordingProvider { calls });
    let log = Arc::clone(&events);
    let controller = PlaybackController::spawn_with(
        provider,
        factory,
        Box::new(move |event| log.lock().unwrap().push(event)),
    );
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    assert_eq!(fake.lock().starts, vec![0]);

    let base = events.lock().unwrap().len();
    controller.send(PlaybackCommand::RecoverAfterSuspend {
        position_secs: 30.0,
    });
    wait_for(&events, |events| {
        events[base..].iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    ..
                } if (*position_secs - 30.0).abs() < 0.01
            )
        })
    });
    assert!(
        events.lock().unwrap()[base..]
            .iter()
            .all(|event| !matches!(event, PlaybackEvent::Error { .. })),
        "瞬时设备错误应重试而不提示错误"
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 4);
    let inner = fake.lock();
    assert_eq!(inner.starts, vec![0, 30_000]);
    assert_eq!(inner.state, Some(PlaybackState::Playing));
}

#[test]
fn play_after_recovery_timeout_resumes_from_saved_position() {
    let events = EventLog::default();
    let (fake, ok_factory) = FakeAudio::new();
    let inner = Arc::new(Mutex::new(ok_factory));
    let fail = Arc::new(AtomicBool::new(false));
    let fail_flag = Arc::clone(&fail);
    let factory: AudioFactory = Box::new(move || {
        if fail_flag.load(Ordering::SeqCst) {
            return Err(PlaybackError::Device("没有可用的音频输出设备".into()));
        }
        let mut factory = inner.lock().unwrap_or_else(|err| err.into_inner());
        factory()
    });
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider: Arc<dyn SourceProvider> = Arc::new(RecordingProvider { calls });
    let log = Arc::clone(&events);
    let controller = PlaybackController::spawn_with(
        provider,
        factory,
        Box::new(move |event| log.lock().unwrap().push(event)),
    );
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    fail.store(true, Ordering::SeqCst);
    controller.send(PlaybackCommand::RecoverAfterSuspend {
        position_secs: 30.0,
    });
    wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(event, PlaybackEvent::Error { message } if message.contains("音频输出设备不可用"))
        })
    });
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|event| { matches!(event, PlaybackEvent::State(PlaybackStatus::Error)) })
    );

    // 设备恢复后用户点击播放：从休眠位置重试而不是从头开始。
    fail.store(false, Ordering::SeqCst);
    controller.send(PlaybackCommand::Play);
    assert!(wait_until(|| fake.lock().starts.len() >= 2));
    let base = events.lock().unwrap().len();
    fake.fail(PlaybackError::Source("网络连接中断".into()));
    wait_for(&events, |events| {
        events[base..].iter().any(|event| {
            matches!(event, PlaybackEvent::Error { message } if message.contains("无法获取播放地址"))
        })
    });
    // 再次点击播放仍从保存的休眠位置重试。
    let base = events.lock().unwrap().len();
    controller.send(PlaybackCommand::Play);
    assert!(wait_until(|| fake.lock().starts.len() >= 3));
    wait_for(&events, |events| {
        events[base..].iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    ..
                } if (*position_secs - 30.0).abs() < 0.01
            )
        })
    });
    let inner = fake.lock();
    assert_eq!(inner.starts, vec![0, 30_000, 30_000]);
    assert_eq!(inner.state, Some(PlaybackState::Playing));
}

#[test]
fn device_change_during_playback_rebuilds_engine_on_next_play() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    // 切换默认输出设备：旧流回调上报设备错误，工作器丢弃旧引擎。
    fake.lock().device_failed = true;
    fake.fail(PlaybackError::Device("设备已被移除".into()));
    wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(event, PlaybackEvent::Error { message } if message.contains("音频输出设备不可用"))
        })
    });

    // 用户再次点击播放：用新默认设备重建引擎并从当前位置继续，不应停在错误状态。
    fake.lock().device_failed = false;
    fake.set_position(12_000);
    let base = events.lock().unwrap().len();
    controller.send(PlaybackCommand::Play);
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    assert!(
        events.lock().unwrap()[base..]
            .iter()
            .all(|event| !matches!(event, PlaybackEvent::Error { .. })),
        "换设备后重新播放应成功"
    );
    assert!(
        wait_until(|| fake.lock().starts.len() >= 2),
        "应重新打开设备并开始播放: {:?}",
        fake.lock().starts
    );
    let inner = fake.lock();
    assert_eq!(inner.state, Some(PlaybackState::Playing));
}

#[test]
fn recover_retries_network_error_and_keeps_position() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    controller.send(PlaybackCommand::RecoverAfterSuspend {
        position_secs: 30.0,
    });
    assert!(wait_until(|| fake.lock().starts == vec![0, 30_000]));
    let base = events.lock().unwrap().len();

    // 唤醒后前两次播放因网络未就绪失败：不报错、保留位置并重试。
    fake.fail(PlaybackError::Source("网络连接中断".into()));
    assert!(wait_until(|| fake.lock().starts.len() >= 3));
    fake.fail(PlaybackError::Source("网络连接中断".into()));
    assert!(wait_until(|| fake.lock().starts.len() >= 4));

    // 第三次开始真正播放数据，监测窗口结束。
    fake.set_position(31_000);
    wait_for(&events, |events| {
        events[base..].iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    ..
                } if *position_secs >= 30.5
            )
        })
    });
    assert!(
        events.lock().unwrap()[base..]
            .iter()
            .all(|event| !matches!(event, PlaybackEvent::Error { .. })),
        "恢复阶段网络未就绪应重试而不提示错误"
    );
    let inner = fake.lock();
    assert_eq!(inner.starts, vec![0, 30_000, 30_000, 30_000]);
    assert_eq!(inner.state, Some(PlaybackState::Playing));
}
