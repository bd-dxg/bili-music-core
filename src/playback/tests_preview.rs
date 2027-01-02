use std::sync::{Arc, Mutex};

use super::backend::SourceProvider;
use super::controller::PlaybackController;
use super::test_support::*;
use super::types::*;
use crate::audio_core::{StaticSource, TrackSource};

fn preview_item() -> PlaybackItem {
    PlaybackItem {
        duration: 50,
        ..item(9)
    }
}

fn wait_status(events: &EventLog, status: PlaybackStatus) -> Vec<PlaybackEvent> {
    wait_for(events, |events| last_queue(events).is_some_and(|q| q.status == status))
}

fn preview_song_id(events: &[PlaybackEvent]) -> Option<i64> {
    last_queue(events)
        .and_then(|snapshot| snapshot.preview.as_ref())
        .map(|item| item.song_id)
}

#[test]
fn preview_plays_outside_queue_and_stays_after_finish() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1), item(2)],
        start_index: 0,
    });
    wait_status(&events, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::Preview {
        item: preview_item(),
    });
    wait_for(&events, |events| preview_song_id(events) == Some(9));
    let log = events.lock().unwrap().clone();
    let snapshot = last_queue(&log).unwrap();
    assert_eq!(preview_song_id(&log), Some(9));
    assert_eq!(
        snapshot.items.iter().map(|item| item.song_id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(snapshot.current_index, Some(0));
    assert_eq!(fake.lock().starts, vec![0, 0]);
    wait_for(&events, |events| {
        events.iter().any(|event| matches!(
            event,
            PlaybackEvent::Progress { duration_secs, .. } if *duration_secs == 50.0
        ))
    });

    // 试听播完：停在停止状态，不切到队列里的下一首，试听项保留。
    fake.finish_track();
    wait_status(&events, PlaybackStatus::Stopped);
    let log = events.lock().unwrap().clone();
    assert_eq!(preview_song_id(&log), Some(9));
    assert_eq!(last_queue(&log).unwrap().current_index, Some(0));
    assert_eq!(fake.lock().starts.len(), 2);

    // 按播放键重播试听，而不是队列当前曲。
    controller.send(PlaybackCommand::TogglePlay);
    wait_status(&events, PlaybackStatus::Playing);
    assert_eq!(fake.lock().starts.len(), 3);
    let log = events.lock().unwrap().clone();
    assert_eq!(preview_song_id(&log), Some(9));
}

#[test]
fn preview_survives_queue_edits_but_ends_on_queue_playback() {
    let events = EventLog::default();
    let (controller, fake) = spawn_controller(Arc::clone(&events));
    controller.send(PlaybackCommand::Preview {
        item: preview_item(),
    });
    wait_status(&events, PlaybackStatus::Playing);

    controller.send(PlaybackCommand::QueueEnqueue {
        items: vec![item(1)],
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.items.len() == 1)
    });
    let log = events.lock().unwrap().clone();
    assert_eq!(preview_song_id(&log), Some(9));
    assert_eq!(fake.lock().starts.len(), 1);

    // 播放队列里的歌：结束试听。
    controller.send(PlaybackCommand::PlayIndex(0));
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| {
            q.preview.is_none() && q.current_index == Some(0) && q.status == PlaybackStatus::Playing
        })
    });
    assert_eq!(fake.lock().starts.len(), 2);

    controller.send(PlaybackCommand::Preview {
        item: preview_item(),
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.preview.is_some())
    });
    controller.send(PlaybackCommand::StopPreview);
    wait_status(&events, PlaybackStatus::Stopped);
    let log = events.lock().unwrap().clone();
    let snapshot = last_queue(&log).unwrap();
    assert!(snapshot.preview.is_none());
    assert_eq!(snapshot.items.len(), 1);

    // 没有试听时再停止试听：不改变任何状态。
    let before = fake.lock().stops;
    let len = log.len();
    controller.send(PlaybackCommand::StopPreview);
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_eq!(fake.lock().stops, before);
    let log = events.lock().unwrap().clone();
    assert_eq!(log.len(), len);
}

struct PreviewProvider {
    preview_calls: Arc<Mutex<Vec<(String, i64)>>>,
}

impl SourceProvider for PreviewProvider {
    fn source_for(&self, _item: &PlaybackItem) -> Arc<dyn TrackSource> {
        static_source()
    }

    fn preview_source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        self.preview_calls
            .lock()
            .unwrap()
            .push((item.bvid.clone(), item.cid));
        static_source()
    }
}

fn static_source() -> Arc<dyn TrackSource> {
    Arc::new(StaticSource::from_urls(vec![
        "https://example.com/audio.m4s".to_string(),
    ]))
}

#[test]
fn preview_uses_cache_free_source_only_for_preview() {
    let events = EventLog::default();
    let preview_calls = Arc::new(Mutex::new(Vec::new()));
    let (fake, factory) = FakeAudio::new();
    let provider: Arc<dyn SourceProvider> = Arc::new(PreviewProvider {
        preview_calls: Arc::clone(&preview_calls),
    });
    let log = Arc::clone(&events);
    let controller = PlaybackController::spawn_with(
        provider,
        factory,
        Box::new(move |event| log.lock().unwrap().push(event)),
    );
    controller.send(PlaybackCommand::Preview {
        item: preview_item(),
    });
    wait_status(&events, PlaybackStatus::Playing);
    controller.send(PlaybackCommand::PlayQueue {
        items: vec![item(1)],
        start_index: 0,
    });
    wait_for(&events, |events| {
        last_queue(events).is_some_and(|q| q.preview.is_none())
    });
    assert_eq!(*preview_calls.lock().unwrap(), vec![("BV9".to_string(), 9)]);
    assert_eq!(fake.lock().starts.len(), 2);
}
