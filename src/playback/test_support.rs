use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::backend::{AudioFactory, AudioSink, SourceProvider};
use super::controller::PlaybackController;
use super::types::*;
use crate::audio_core::{PlaybackError, PlaybackState, StaticSource, TrackSource};

pub(crate) type EventLog = Arc<Mutex<Vec<PlaybackEvent>>>;

#[derive(Default)]
pub(crate) struct FakeInner {
    pub state: Option<PlaybackState>,
    pub generation: u64,
    pub completed: u64,
    pub position_frames: u64,
    pub sample_rate: u32,
    pub volume: f32,
    pub last_error: Option<PlaybackError>,
    pub device_failed: bool,
    pub starts: Vec<u64>,
    pub pauses: usize,
    pub resumes: usize,
    pub stops: usize,
}

pub(crate) struct FakeAudio {
    inner: Mutex<FakeInner>,
}

impl FakeAudio {
    pub(crate) fn new() -> (Arc<Self>, AudioFactory) {
        let shared = Arc::new(Self {
            inner: Mutex::new(FakeInner {
                state: Some(PlaybackState::Stopped),
                sample_rate: 1000,
                ..Default::default()
            }),
        });
        let factory_shared = Arc::clone(&shared);
        let factory: AudioFactory = Box::new(move || {
            Ok(Box::new(FakeSink {
                inner: Arc::clone(&factory_shared),
            }))
        });
        (shared, factory)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, FakeInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn finish_track(&self) {
        let mut inner = self.lock();
        inner.state = Some(PlaybackState::Stopped);
        inner.completed += 1;
    }

    pub(crate) fn fail(&self, err: PlaybackError) {
        let mut inner = self.lock();
        inner.state = Some(PlaybackState::Error);
        inner.last_error = Some(err);
    }

    pub(crate) fn set_position(&self, frames: u64) {
        self.lock().position_frames = frames;
    }
}

struct FakeSink {
    inner: Arc<FakeAudio>,
}

impl AudioSink for FakeSink {
    fn play(&self, _source: Arc<dyn TrackSource>, start_frame: u64) {
        let mut inner = self.inner.lock();
        inner.state = Some(PlaybackState::Playing);
        inner.generation += 1;
        inner.completed = 0;
        inner.position_frames = start_frame;
        inner.last_error = None;
        inner.starts.push(start_frame);
    }

    fn pause(&self) {
        let mut inner = self.inner.lock();
        inner.pauses += 1;
        if inner.state == Some(PlaybackState::Playing) {
            inner.state = Some(PlaybackState::Paused);
        }
    }

    fn resume(&self) {
        let mut inner = self.inner.lock();
        inner.resumes += 1;
        if inner.state == Some(PlaybackState::Paused) {
            inner.state = Some(PlaybackState::Playing);
        }
    }

    fn stop(&self) {
        let mut inner = self.inner.lock();
        inner.stops += 1;
        inner.state = Some(PlaybackState::Stopped);
    }

    fn set_volume(&self, volume: f32) {
        self.inner.lock().volume = volume;
    }

    fn state(&self) -> PlaybackState {
        self.inner.lock().state.unwrap_or(PlaybackState::Stopped)
    }

    fn last_error(&self) -> Option<PlaybackError> {
        self.inner.lock().last_error.clone()
    }

    fn position_frames(&self) -> u64 {
        self.inner.lock().position_frames
    }

    fn sample_rate(&self) -> u32 {
        self.inner.lock().sample_rate
    }

    fn completed(&self) -> u64 {
        self.inner.lock().completed
    }

    fn generation(&self) -> u64 {
        self.inner.lock().generation
    }

    fn device_failed(&self) -> bool {
        self.inner.lock().device_failed
    }
}

pub(crate) struct RecordingProvider {
    pub(crate) calls: Arc<Mutex<Vec<(String, i64)>>>,
}

impl SourceProvider for RecordingProvider {
    fn source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        self.calls
            .lock()
            .unwrap()
            .push((item.bvid.clone(), item.cid));
        Arc::new(StaticSource::from_urls(vec![
            "https://example.com/audio.m4s".to_string(),
        ]))
    }
}

pub(crate) fn spawn_controller(events: EventLog) -> (PlaybackController, Arc<FakeAudio>) {
    let (fake, factory) = FakeAudio::new();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider: Arc<dyn SourceProvider> = Arc::new(RecordingProvider { calls });
    let log = Arc::clone(&events);
    let controller = PlaybackController::spawn_with(
        provider,
        factory,
        Box::new(move |event| log.lock().unwrap().push(event)),
    );
    (controller, fake)
}

pub(crate) fn item(id: i64) -> PlaybackItem {
    PlaybackItem {
        song_id: id,
        bvid: format!("BV{id}"),
        cid: id,
        title: format!("歌曲{id}"),
        artist: "测试作者".to_string(),
        duration: 100,
        favorite: false,
        accent: 0,
        cover: String::new(),
    }
}

pub(crate) fn wait_for(
    events: &EventLog,
    mut predicate: impl FnMut(&[PlaybackEvent]) -> bool,
) -> Vec<PlaybackEvent> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        {
            let log = events.lock().unwrap_or_else(|e| e.into_inner());
            if predicate(&log) {
                return log.clone();
            }
        }
        if Instant::now() >= deadline {
            let log = events.lock().unwrap_or_else(|e| e.into_inner());
            panic!("等待播放事件超时: {log:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    condition()
}

pub(crate) fn last_queue(events: &[PlaybackEvent]) -> Option<&QueueSnapshot> {
    events.iter().rev().find_map(|event| match event {
        PlaybackEvent::Queue(snapshot) => Some(snapshot),
        _ => None,
    })
}
