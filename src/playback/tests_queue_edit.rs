use std::sync::{Arc, Mutex};

use crate::playback::test_support::{EventLog, item, last_queue, spawn_controller, wait_for};
use crate::playback::types::{PlaybackCommand, PlaybackStatus};
use crate::playback::PlaybackController;

fn setup() -> (PlaybackController, EventLog) {
    let events: EventLog = Arc::new(Mutex::new(Vec::new()));
    let (controller, _fake) = spawn_controller(Arc::clone(&events));
    (controller, events)
}

fn queue_ids(snapshot: &crate::playback::QueueSnapshot) -> Vec<i64> {
    snapshot.items.iter().map(|item| item.song_id).collect()
}

#[test]
fn enqueue_appends_and_insert_next_places_after_current() {
    let (controller, events) = setup();
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.items.len() == 2 && q.status == PlaybackStatus::Playing)
    });

    controller.send(PlaybackCommand::QueueEnqueue {
        items: vec![item(3)],
    });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![1, 2, 3])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.status, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::QueueInsertNext {
        items: vec![item(4), item(5)],
    });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![1, 4, 5, 2, 3])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.status, PlaybackStatus::Playing);
}

#[test]
fn remove_current_switches_to_next_and_removing_others_keeps_current() {
    let (controller, events) = setup();
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2), item(3)],
        start_index: 1,
    });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    assert_eq!(last_queue(&events_snapshot).unwrap().current_index, Some(1));

    controller.send(PlaybackCommand::QueueRemove { index: 0 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![2, 3])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.items[0].song_id, 2);
    assert_eq!(snapshot.status, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::QueueRemove { index: 0 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![3])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.status, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::QueueRemove { index: 0 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.items.is_empty())
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, None);
    assert_eq!(snapshot.status, PlaybackStatus::Stopped);

    controller.send(PlaybackCommand::QueueRemove { index: 5 });
    controller.send(PlaybackCommand::QueueMove { from: 0, to: 3 });
}

#[test]
fn move_queue_item_reorders_and_updates_current_index() {
    let (controller, events) = setup();
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2), item(3)],
        start_index: 1,
    });
    wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    controller.send(PlaybackCommand::QueueMove { from: 0, to: 2 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![2, 3, 1])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.status, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::QueueMove { from: 0, to: 2 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![3, 1, 2])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(2));
    assert_eq!(snapshot.items[2].song_id, 2);
    assert_eq!(snapshot.status, PlaybackStatus::Playing);
}

#[test]
fn clear_queue_stops_playback() {
    let (controller, events) = setup();
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });

    controller.send(PlaybackCommand::QueueClear);
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.items.is_empty() && q.status == PlaybackStatus::Stopped)
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, None);
}

#[test]
fn paused_remove_current_keeps_new_current_paused() {
    let (controller, events) = setup();
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| q.status == PlaybackStatus::Playing)
    });
    controller.send(PlaybackCommand::Pause);
    wait_for(&events, |log| {
        log.iter()
            .any(|event| matches!(event, crate::playback::PlaybackEvent::State(PlaybackStatus::Paused)))
    });

    controller.send(PlaybackCommand::QueueRemove { index: 0 });
    let events_snapshot = wait_for(&events, |log| {
        last_queue(log).is_some_and(|q| queue_ids(q) == vec![2])
    });
    let snapshot = last_queue(&events_snapshot).unwrap();
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(snapshot.status, PlaybackStatus::Paused);
}
