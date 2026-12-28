use super::backend::AudioFactory;
use super::backend::SourceProvider;
use super::controller::PlaybackController;
use super::test_support::*;
use super::types::*;
use crate::audio_core::{PlaybackError, PlaybackState};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn seek_restarts_from_target_frame_and_keeps_pause_state() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    controller.send(PlaybackCommand::Seek { secs: 30.0 });
    assert!(wait_until(|| fake.lock().starts.contains(&30_000)));
    wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    duration_secs
                } if (*position_secs - 30.0).abs() < 0.01 && (*duration_secs - 100.0).abs() < 0.01
            )
        })
    });

    controller.send(PlaybackCommand::TogglePlay);
    wait_for(&events, |events| {
        events
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Paused)))
    });
    controller.send(PlaybackCommand::Seek { secs: 10.0 });
    assert!(wait_until(|| {
        fake.lock().starts.contains(&10_000) && fake.lock().state == Some(PlaybackState::Paused)
    }));
    let log = wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Paused)
    });
    assert_eq!(last_queue(&log).unwrap().current_index, Some(0));
}

#[test]
fn volume_is_forwarded_to_engine_and_invalid_values_ignored() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::SetVolume(0.35));
    controller.send(PlaybackCommand::SetVolume(f32::NAN));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    assert!((fake.lock().volume - 0.35).abs() < 1e-6);
}

#[test]
fn playback_error_reports_friendly_message_and_allows_retry() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    fake.fail(PlaybackError::Http(403));
    let log = wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(event, PlaybackEvent::Error { message } if message.contains("播放地址已失效"))
        })
    });
    assert!(
        log.iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Error)))
    );
    assert_eq!(fake.lock().starts.len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert_eq!(fake.lock().starts.len(), 1);

    controller.send(PlaybackCommand::TogglePlay);
    assert!(wait_until(|| fake.lock().starts.len() == 2));
}

#[test]
fn progress_events_are_emitted_while_playing() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    fake.set_position(25_000);
    wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    duration_secs
                } if (*position_secs - 25.0).abs() < 0.01 && (*duration_secs - 100.0).abs() < 0.01
            )
        })
    });
}

#[test]
fn stop_resets_status_and_position() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    fake.set_position(5_000);
    controller.send(PlaybackCommand::Stop);
    wait_for(&events, |events| {
        events
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Stopped)))
    });
    assert!(fake.lock().stops >= 1);
    wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(
                event,
                PlaybackEvent::Progress {
                    position_secs,
                    ..
                } if *position_secs == 0.0
            )
        })
    });
}

#[test]
fn empty_queue_stops_without_starting_playback() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: Vec::new(),
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events)
            .is_some_and(|q| q.items.is_empty() && q.status == PlaybackStatus::Stopped)
    });
    assert!(fake.lock().starts.is_empty());
}

#[test]
fn engine_creation_failure_reports_device_error() {
    let events = EventLog::default();
    let failing_factory: AudioFactory =
        Box::new(move || Err(PlaybackError::Device("没有可用的音频输出设备".into())));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider: Arc<dyn SourceProvider> = Arc::new(RecordingProvider { calls });
    let log = Arc::clone(&events);
    let controller = PlaybackController::spawn_with(
        provider,
        failing_factory,
        Box::new(move |event| log.lock().unwrap().push(event)),
    );
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    let log = wait_for(&events, |events| {
        events.iter().any(|event| {
            matches!(event, PlaybackEvent::Error { message } if message.contains("音频输出设备不可用"))
        })
    });
    assert!(
        log.iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Error)))
    );
}

#[test]
fn play_and_pause_are_idempotent() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    // 播放中 Play 忽略，不重建引擎。
    controller.send(PlaybackCommand::Play);
    std::thread::sleep(Duration::from_millis(180));
    assert_eq!(fake.lock().starts, vec![0]);
    assert_eq!(fake.lock().resumes, 0);

    let base = events.lock().unwrap().len();
    controller.send(PlaybackCommand::Pause);
    wait_for(&events, |events| {
        events[base..]
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Paused)))
    });
    assert_eq!(fake.lock().state, Some(PlaybackState::Paused));
    let pauses = fake.lock().pauses;

    // 已暂停时 Pause 忽略。
    controller.send(PlaybackCommand::Pause);
    std::thread::sleep(Duration::from_millis(180));
    assert_eq!(fake.lock().pauses, pauses);
    assert_eq!(fake.lock().state, Some(PlaybackState::Paused));

    // 暂停后 Play 恢复并保持原起始帧，不重建引擎。
    let base = events.lock().unwrap().len();
    controller.send(PlaybackCommand::Play);
    wait_for(&events, |events| {
        events[base..]
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Playing)))
    });
    assert_eq!(fake.lock().resumes, 1);
    assert_eq!(fake.lock().starts, vec![0]);
}
