use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::audio_core::PlaybackError;
use crate::queue::{PlayMode, PlaybackQueue};

use super::backend::{AudioFactory, AudioSink, SourceProvider};
use super::friendly_error;
use super::types::{PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus};

#[path = "worker_control.rs"]
mod control;
#[path = "worker_poll.rs"]
mod poll;
#[path = "worker_queue.rs"]
mod queue_ops;
#[path = "worker_recovery.rs"]
mod recovery;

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
    pending_recovery: Option<recovery::PendingRecovery>,
    recovery_position: Option<f64>,
    recovery_watch: Option<recovery::RecoveryWatch>,
    /// 输出流重建连续失败次数，仅用于节流日志。
    rebuild_failures: u32,
    /// 试听槽：与队列分离的临时歌曲，播完或停止后仍保留，按播放键可重播；
    /// 其他播放命令会清掉它。
    preview: Option<PlaybackItem>,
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
            pending_recovery: None,
            recovery_position: None,
            recovery_watch: None,
            rebuild_failures: 0,
            preview: None,
        }
    }

    pub(crate) fn run(mut self, rx: Receiver<PlaybackCommand>) {
        loop {
            // 空闲（无会话、无恢复任务）时阻塞等待命令，避免 100ms 定时轮询。
            let command = if self.needs_tick() {
                match rx.recv_timeout(TICK) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv() {
                    Ok(command) => Some(command),
                    Err(_) => break,
                }
            };
            match command {
                Some(PlaybackCommand::Shutdown) => break,
                Some(command) => self.handle_command(command),
                None => {}
            }
            self.poll();
        }
        self.session = None;
        if let Some(engine) = self.engine.take() {
            engine.stop();
        }
    }

    fn needs_tick(&self) -> bool {
        // 仅播放中（需要自然结束检测与进度事件）或恢复流程需要定时 tick；
        // 空闲与暂停时阻塞等待命令，避免后台空转。
        (self.session.is_some() && self.status == PlaybackStatus::Playing)
            || self.pending_recovery.is_some()
            || self.recovery_watch.is_some()
    }

    fn handle_command(&mut self, command: PlaybackCommand) {
        self.prepare_command(&command);
        match command {
            PlaybackCommand::PlayQueue { items, start_index } => {
                self.play_queue(items, start_index);
            }
            PlaybackCommand::PlayQueueAt {
                items,
                start_index,
                position_secs,
            } => {
                self.play_queue_at(items, start_index, position_secs);
            }
            PlaybackCommand::QueueEnqueue { items } => self.enqueue(items),
            PlaybackCommand::QueueInsertNext { items } => self.insert_next(items),
            PlaybackCommand::QueueRemove { index } => self.remove_queue_item(index),
            PlaybackCommand::QueueMove { from, to } => self.move_queue_item(from, to),
            PlaybackCommand::QueueClear => self.clear_queue(),
            PlaybackCommand::Preview { item } => self.play_preview(item),
            PlaybackCommand::StopPreview => self.stop_preview(),
            PlaybackCommand::PlayIndex(index) => {
                if self.queue.set_current(index) {
                    self.start_play(0, false);
                }
            }
            PlaybackCommand::Play => self.play(),
            PlaybackCommand::Pause => self.pause(),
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
            PlaybackCommand::RecoverAfterSuspend { position_secs } => {
                self.recover_after_suspend(position_secs);
            }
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

    fn start_play(&mut self, start_frame: u64, paused: bool) {
        let Some(item) = self.active_item().cloned() else {
            return;
        };
        self.recovery_position = None;
        if !self.ensure_engine() {
            return;
        }
        let Some(engine) = self.engine.as_deref() else {
            return;
        };
        let prev_generation = engine.generation();
        let source = if self.preview.is_some() {
            self.provider.preview_source_for(&item)
        } else {
            self.provider.source_for(&item)
        };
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

    /// 当前出声（或停止后停留）的歌曲：试听优先，其次是队列当前曲。
    pub(super) fn active_item(&self) -> Option<&PlaybackItem> {
        self.preview.as_ref().or_else(|| self.queue.current())
    }

    fn play_preview(&mut self, item: PlaybackItem) {
        self.preview = Some(item);
        self.start_play(0, false);
    }

    fn stop_preview(&mut self) {
        if self.preview.take().is_none() {
            return;
        }
        self.stop_output();
        self.set_status(PlaybackStatus::Stopped);
        self.emit_queue();
        self.emit_progress_now();
    }

    /// 通过工厂创建音频后端并恢复当前音量；工厂失败时保留错误供调用方处理。
    fn open_engine(&mut self) -> Result<Box<dyn AudioSink>, PlaybackError> {
        let engine = (self.factory)()?;
        engine.set_volume(self.volume);
        Ok(engine)
    }

    fn ensure_engine(&mut self) -> bool {
        if self.engine.is_none() {
            match self.open_engine() {
                Ok(engine) => self.engine = Some(engine),
                Err(err) => {
                    self.session = None;
                    self.set_status(PlaybackStatus::Error);
                    self.emit_queue();
                    self.emit(PlaybackEvent::Error {
                        message: friendly_error(&err),
                    });
                    return false;
                }
            }
        }
        true
    }
}
