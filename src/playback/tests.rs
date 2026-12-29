use super::test_support::*;
use super::types::*;
use crate::queue::PlayMode;
use std::time::Duration;

#[test]
fn play_queue_starts_selected_track_and_resolves_metadata_per_playback() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2), item(3)],
        start_index: 1,
    });
    let log = wait_for(&events, |events| {
        last_queue(events).is_some_and(|queue| {
            queue.current_index == Some(1) && queue.status == PlaybackStatus::Playing
        })
    });
    assert_eq!(fake.lock().starts, vec![0]);
    let queue = last_queue(&log).unwrap();
    assert_eq!(queue.items.len(), 3);
    assert_eq!(queue.mode, PlayMode::RepeatAll);
}

#[test]
fn play_queue_at_starts_from_position_and_clamps_to_duration() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueueAt {
        items: vec![item(1), item(2)],
        start_index: 1,
        position_secs: 42.5,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|queue| {
            queue.current_index == Some(1) && queue.status == PlaybackStatus::Playing
        })
    });
    // FakeAudio 采样率 1000Hz → 42.5 秒 = 42500 帧
    assert_eq!(fake.lock().starts, vec![42_500]);

    controller.send(PlaybackCommand::PlayQueueAt {
        items: vec![item(1)],
        start_index: 0,
        position_secs: 999.0,
    });
    assert!(wait_until(|| fake.lock().starts.len() >= 2));
    // 时长 100 秒，超界位置钳制到结尾。
    assert_eq!(fake.lock().starts[1], 100_000);
}

#[test]
fn toggle_play_pauses_resumes_and_starts_when_stopped() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        events
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Playing)))
    });
    controller.send(PlaybackCommand::TogglePlay);
    wait_for(&events, |events| {
        events
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Paused)))
    });
    assert_eq!(
        fake.lock().state,
        Some(crate::audio_core::PlaybackState::Paused)
    );

    controller.send(PlaybackCommand::TogglePlay);
    wait_for(&events, |events| {
        let states: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                PlaybackEvent::State(status) => Some(*status),
                _ => None,
            })
            .collect();
        states
            .iter()
            .filter(|s| **s == PlaybackStatus::Playing)
            .count()
            >= 2
    });
    assert_eq!(
        fake.lock().state,
        Some(crate::audio_core::PlaybackState::Playing)
    );
    assert!(fake.lock().pauses >= 1);
    assert!(fake.lock().resumes >= 1);
}

#[test]
fn next_previous_follow_queue_and_repeat_all_wraps() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2), item(3)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(0))
    });
    controller.send(PlaybackCommand::Next);
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(1))
    });
    controller.send(PlaybackCommand::Previous);
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(0))
    });
    controller.send(PlaybackCommand::Previous);
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(2))
    });
    assert_eq!(fake.lock().starts.len(), 4);
}

#[test]
fn sequential_natural_finish_auto_advances_then_stops_at_end() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::SetMode(PlayMode::Sequential));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events)
            .is_some_and(|q| q.current_index == Some(0) && q.status == PlaybackStatus::Playing)
    });
    fake.finish_track();
    wait_for(&events, |events| {
        last_queue(events)
            .is_some_and(|q| q.current_index == Some(1) && q.status == PlaybackStatus::Playing)
    });
    assert_eq!(fake.lock().starts.len(), 2);

    fake.finish_track();
    wait_for(&events, |events| {
        events
            .iter()
            .any(|event| matches!(event, PlaybackEvent::State(PlaybackStatus::Stopped)))
    });
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(fake.lock().starts.len(), 2);
}

#[test]
fn repeat_one_replays_current_track_on_finish() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::SetMode(PlayMode::RepeatOne));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(0))
    });
    fake.finish_track();
    assert!(wait_until(|| fake.lock().starts.len() >= 2));
    assert_eq!(fake.lock().starts, vec![0, 0]);
    wait_for(&events, |events| {
        last_queue(events)
            .is_some_and(|q| q.current_index == Some(0) && q.status == PlaybackStatus::Playing)
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(fake.lock().starts.len(), 2);
}

#[test]
fn repeat_all_wraps_and_mode_change_is_reported() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(std::sync::Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 1,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.current_index == Some(1))
    });
    fake.finish_track();
    wait_for(&events, |events| {
        last_queue(events)
            .is_some_and(|q| q.current_index == Some(0) && q.status == PlaybackStatus::Playing)
    });
    controller.send(PlaybackCommand::SetMode(PlayMode::Shuffle));
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.mode == PlayMode::Shuffle)
    });
}
