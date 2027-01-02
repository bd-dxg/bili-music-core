use std::time::Instant;

use super::{PROGRESS_INTERVAL, PlaybackWorker};
use crate::audio_core::{PlaybackError, PlaybackState};
use crate::playback::friendly_error;
use crate::playback::types::{PlaybackEvent, PlaybackStatus, QueueSnapshot};

enum PollAction {
    None,
    PauseNow,
    Finished,
    Error(PlaybackError),
}

fn is_transient_recovery_error(err: &PlaybackError) -> bool {
    match err {
        PlaybackError::Device(_) | PlaybackError::Network(_) | PlaybackError::Http(_) => true,
        PlaybackError::Source(msg) => {
            msg.contains("网络") || msg.contains("HTTP") || msg.contains("超时")
        }
        PlaybackError::Unsupported(_) | PlaybackError::Decode(_) => false,
    }
}

impl PlaybackWorker {
    pub(super) fn poll(&mut self) {
        self.check_recovery_watch();
        self.maybe_retry_recovery();
        self.rebuild_output_if_needed();
        match self.plan_poll() {
            PollAction::None => {}
            PollAction::PauseNow => {
                if let Some(engine) = self.engine.as_deref() {
                    engine.pause();
                }
                if let Some(session) = self.session.as_mut() {
                    session.want_paused = false;
                }
                self.set_status(PlaybackStatus::Paused);
                self.emit_progress_now();
            }
            PollAction::Finished => self.handle_track_finished(),
            PollAction::Error(err) => self.handle_error(err),
        }
        self.maybe_emit_progress();
    }

    /// 输出流失效（默认设备切换/被移除）后按新默认设备重建，保留播放位置继续出声；
    /// 重建失败（如蓝牙音响尚未就绪）不报错，下次 tick 继续重试，避免一次设备切换就卡在错误状态。
    /// 重建能力不依赖会话：即使当前无播放会话（如刚切歌间隙）也要把流恢复，否则标记无人消费。
    fn rebuild_output_if_needed(&mut self) {
        let Some(engine) = self.engine.as_deref() else {
            return;
        };
        if !engine.needs_output_rebuild() {
            return;
        }
        match engine.rebuild_output() {
            Ok(rate) => {
                self.rebuild_failures = 0;
                if let Some(session) = self.session.as_mut() {
                    session.sample_rate = rate.max(1);
                    self.emit_progress_now();
                }
            }
            Err(err) => {
                // 每 tick 都重试，但只在首次与每 50 次（约 5 秒）输出一条日志，避免刷屏。
                self.rebuild_failures += 1;
                if self.rebuild_failures == 1 || self.rebuild_failures % 50 == 0 {
                    eprintln!(
                        "[bili-music] 重建音频输出流失败（第 {} 次），稍后重试: {err}",
                        self.rebuild_failures
                    );
                }
            }
        }
    }

    fn plan_poll(&mut self) -> PollAction {
        let Some(session) = self.session.as_mut() else {
            return PollAction::None;
        };
        let Some(engine) = self.engine.as_deref() else {
            return PollAction::None;
        };
        let engine_state = engine.state();
        if session.generation.is_none() {
            let generation = engine.generation();
            if generation != session.prev_generation {
                session.generation = Some(generation);
                session.sample_rate = engine.sample_rate().max(1);
            } else if engine_state == PlaybackState::Error {
                return PollAction::Error(
                    engine
                        .last_error()
                        .unwrap_or(PlaybackError::Device("音频设备不可用".into())),
                );
            } else {
                return PollAction::None;
            }
        }
        if engine_state == PlaybackState::Error {
            return PollAction::Error(
                engine
                    .last_error()
                    .unwrap_or(PlaybackError::Decode("播放失败".into())),
            );
        }
        if engine_state == PlaybackState::Stopped && engine.completed() > 0 {
            return PollAction::Finished;
        }
        if session.want_paused {
            return match engine_state {
                PlaybackState::Playing => PollAction::PauseNow,
                PlaybackState::Paused => {
                    session.want_paused = false;
                    PollAction::None
                }
                _ => PollAction::None,
            };
        }
        PollAction::None
    }

    fn handle_track_finished(&mut self) {
        self.recovery_watch = None;
        if self.preview.is_some() {
            // 试听播完不切队列里的下一首，停留在试听歌曲的停止状态。
            self.stop_output();
            self.set_status(PlaybackStatus::Stopped);
            self.emit_queue();
            self.emit_progress_now();
            return;
        }
        if self.queue.next().is_some() {
            self.start_play(0, false);
            return;
        }
        self.stop_output();
        self.set_status(PlaybackStatus::Stopped);
        self.emit_progress_now();
    }

    /// 结束当前会话并停掉音频输出，不改变状态与队列。
    pub(super) fn stop_output(&mut self) {
        self.session = None;
        if let Some(engine) = self.engine.as_deref() {
            engine.stop();
        }
    }

    fn handle_error(&mut self, err: PlaybackError) {
        let device_failed = matches!(err, PlaybackError::Device(_))
            || self
                .engine
                .as_deref()
                .is_some_and(|engine| engine.device_failed());
        self.session = None;
        if device_failed {
            self.engine = None;
        } else if let Some(engine) = self.engine.as_deref() {
            engine.stop();
        }
        if self.retry_recovery_after_error(is_transient_recovery_error(&err)) {
            return;
        }
        self.set_status(PlaybackStatus::Error);
        self.emit(PlaybackEvent::Error {
            message: friendly_error(&err),
        });
    }

    fn maybe_emit_progress(&mut self) {
        if self.status != PlaybackStatus::Playing {
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        if session.generation.is_none() || self.last_progress.elapsed() < PROGRESS_INTERVAL {
            return;
        }
        self.emit_progress_now();
    }

    pub(super) fn emit_progress_now(&mut self) {
        self.last_progress = Instant::now();
        let duration_secs = self.duration_secs();
        let mut position_secs = self.current_position_secs();
        if duration_secs > 0.0 {
            position_secs = position_secs.clamp(0.0, duration_secs);
        }
        self.emit(PlaybackEvent::Progress {
            position_secs,
            duration_secs,
        });
    }

    fn current_position_secs(&self) -> f64 {
        let Some(session) = self.session.as_ref() else {
            return 0.0;
        };
        let rate = session.sample_rate.max(1) as f64;
        if session.generation.is_none() {
            return session.start_frame as f64 / rate;
        }
        let Some(engine) = self.engine.as_deref() else {
            return 0.0;
        };
        engine.position_frames() as f64 / rate
    }

    fn duration_secs(&self) -> f64 {
        self.active_item()
            .map(|item| item.duration.max(0) as f64)
            .unwrap_or(0.0)
    }

    pub(super) fn emit_queue(&mut self) {
        let snapshot = QueueSnapshot {
            items: self.queue.items().to_vec(),
            current_index: self.queue.current_index(),
            preview: self.preview.clone(),
            status: self.status,
            mode: self.mode,
            volume: self.volume,
        };
        self.emit(PlaybackEvent::Queue(snapshot));
    }

    pub(super) fn set_status(&mut self, status: PlaybackStatus) {
        if self.status != status {
            self.status = status;
            self.emit(PlaybackEvent::State(status));
        }
    }

    pub(super) fn emit(&self, event: PlaybackEvent) {
        (self.emit)(event);
    }
}
