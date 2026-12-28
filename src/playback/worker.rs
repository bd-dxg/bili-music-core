use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::queue::{PlayMode, PlaybackQueue};

use super::backend::{AudioFactory, AudioSink, SourceProvider};
use super::friendly_error;
use super::types::{PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus};

#[path = "worker_poll.rs"]
mod poll;

const TICK: Duration = Duration::from_millis(100);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

struct Session {
    prev_generation: u64,
    generation: Option<u64>,
    sample_rate: u32,
    start_frame: u64,
    want_paused: bool,
}

pub(crate) struct PlaybackWorker {
    queue: PlaybackQueue<PlaybackItem>,
    mode: PlayMode,
    volume: f32,
    engine: Option<Box<dyn AudioSink>>,
    factory: AudioFactory,
    provider: Arc<dyn SourceProvider>,
    emit: Box<dyn Fn(PlaybackEvent) + Send>,
    session: Option<Session>,
    status: PlaybackStatus,
    last_progress: Instant,
}

impl PlaybackWorker {
    pub(crate) fn new(
        provider: Arc<dyn SourceProvider>,
        factory: AudioFactory,
        emit: Box<dyn Fn(PlaybackEvent) + Send>,
    ) -> Self {
        Self {
            queue: PlaybackQueue::with_mode(PlayMode::RepeatAll),
            mode: PlayMode::RepeatAll,
            volume: 0.7,
            engine: None,
            factory,
            provider,
            emit,
            session: None,
            status: PlaybackStatus::Stopped,
            last_progress: Instant::now(),
        }
    }

    pub(crate) fn run(mut self, rx: Receiver<PlaybackCommand>) {
        loop {
            match rx.recv_timeout(TICK) {
                Ok(PlaybackCommand::Shutdown) => break,
                Ok(command) => self.handle_command(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.poll();
        }
        self.session = None;
        if let Some(engine) = self.engine.take() {
            engine.stop();
        }
    }

    fn handle_command(&mut self, command: PlaybackCommand) {
        match command {
            PlaybackCommand::PlayQueue { items, start_index } => {
                self.play_queue(items, start_index);
            }
            PlaybackCommand::PlayIndex(index) => {
                if self.queue.set_current(index) {
                    self.start_play(0, false);
                }
            }
            PlaybackCommand::TogglePlay => self.toggle_play(),
            PlaybackCommand::Next => {
                if self.queue.next().is_some() {
                    self.start_play(0, false);
                }
            }
            PlaybackCommand::Previous => {
                if self.queue.previous().is_some() {
                    self.start_play(0, false);
                }
            }
            PlaybackCommand::Seek { secs } => self.seek(secs),
            PlaybackCommand::SetVolume(volume) => {
                if volume.is_finite() {
                    self.volume = volume.clamp(0.0, 1.0);
                    if let Some(engine) = self.engine.as_deref() {
                        engine.set_volume(self.volume);
                    }
                }
            }
            PlaybackCommand::SetMode(mode) => {
                self.mode = mode;
                self.queue.set_mode(mode);
                self.emit_queue();
            }
            PlaybackCommand::Stop => self.stop(),
            PlaybackCommand::Shutdown => {}
        }
    }

    fn play_queue(&mut self, items: Vec<PlaybackItem>, start_index: usize) {
        let mut queue = PlaybackQueue::with_mode(self.mode);
        for item in items {
            queue.add(item);
        }
        if !queue.is_empty() {
            let index = start_index.min(queue.len() - 1);
            queue.set_current(index);
        }
        self.queue = queue;
        self.session = None;
        if self.queue.is_empty() {
            if let Some(engine) = self.engine.as_deref() {
                engine.stop();
            }
            self.set_status(PlaybackStatus::Stopped);
            self.emit_queue();
            return;
        }
        self.start_play(0, false);
    }

    fn start_play(&mut self, start_frame: u64, paused: bool) {
        let Some(item) = self.queue.current().cloned() else {
            return;
        };
        if self.engine.is_none() {
            match (self.factory)() {
                Ok(engine) => {
                    engine.set_volume(self.volume);
                    self.engine = Some(engine);
                }
                Err(err) => {
                    self.session = None;
                    self.set_status(PlaybackStatus::Error);
                    self.emit_queue();
                    self.emit(PlaybackEvent::Error {
                        message: friendly_error(&err),
                    });
                    return;
                }
            }
        }
        let Some(engine) = self.engine.as_deref() else {
            return;
        };
        let prev_generation = engine.generation();
        let source = self.provider.source_for(&item);
        engine.play(source, start_frame);
        if paused {
            engine.pause();
        }
        self.session = Some(Session {
            prev_generation,
            generation: None,
            sample_rate: engine.sample_rate().max(1),
            start_frame,
            want_paused: paused,
        });
        self.set_status(if paused {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        });
        self.emit_queue();
        self.emit_progress_now();
    }

    fn toggle_play(&mut self) {
        match self.status {
            PlaybackStatus::Playing => {
                if let Some(session) = self.session.as_mut() {
                    session.want_paused = true;
                }
                if let Some(engine) = self.engine.as_deref() {
                    engine.pause();
                }
                self.set_status(PlaybackStatus::Paused);
                self.emit_progress_now();
            }
            PlaybackStatus::Paused => {
                if let Some(session) = self.session.as_mut() {
                    session.want_paused = false;
                }
                if let Some(engine) = self.engine.as_deref() {
                    engine.resume();
                }
                self.set_status(PlaybackStatus::Playing);
            }
            PlaybackStatus::Stopped | PlaybackStatus::Error => {
                if self.queue.current().is_none() && !self.queue.is_empty() {
                    self.queue.set_current(0);
                }
                if self.queue.current().is_some() {
                    self.start_play(0, false);
                }
            }
        }
    }

    fn stop(&mut self) {
        self.session = None;
        if let Some(engine) = self.engine.as_deref() {
            engine.stop();
        }
        self.set_status(PlaybackStatus::Stopped);
        self.emit_progress_now();
    }

    fn seek(&mut self, secs: f64) {
        if !secs.is_finite() || !self.status.is_active() {
            return;
        }
        let Some(item) = self.queue.current().cloned() else {
            return;
        };
        let duration = item.duration.max(0) as f64;
        if duration <= 0.0 {
            return;
        }
        let target = secs.clamp(0.0, duration);
        let rate = self
            .engine
            .as_deref()
            .map(|engine| engine.sample_rate())
            .filter(|rate| *rate > 0)
            .unwrap_or(48_000);
        let frame = (target * rate as f64).round().max(0.0) as u64;
        let paused = self.status == PlaybackStatus::Paused;
        self.start_play(frame, paused);
    }
}
