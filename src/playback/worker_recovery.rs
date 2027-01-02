use std::time::{Duration, Instant};

use super::PlaybackWorker;
use crate::playback::friendly_error;
use crate::playback::types::{PlaybackCommand, PlaybackEvent, PlaybackStatus};

const RECOVERY_INTERVAL: Duration = Duration::from_millis(500);
// 生产等待 20 秒（覆盖睡眠唤醒后音频端点与网卡/网络恢复）；测试环境缩短以覆盖超时路径。
#[cfg(not(test))]
const RECOVERY_TIMEOUT: Duration = Duration::from_secs(20);
#[cfg(test)]
const RECOVERY_TIMEOUT: Duration = Duration::from_millis(2000);

/// 休眠恢复中等待音频设备就绪的状态：保留目标位置并定时重试。
pub(super) struct PendingRecovery {
    position_secs: f64,
    deadline: Instant,
    next_attempt: Instant,
    /// 已失败的引擎重建次数，仅用于日志诊断。
    attempts: u32,
}

/// 已发起恢复播放、等待数据真正开始的监测窗口：此期间失败（如网卡未就绪）继续按位置重试。
pub(super) struct RecoveryWatch {
    position_secs: f64,
    deadline: Instant,
    start_frame: u64,
}

fn clamp_position_secs(position_secs: f64, duration: i64) -> f64 {
    let duration = duration.max(0) as f64;
    if position_secs.is_finite() && duration > 0.0 {
        position_secs.clamp(0.0, duration)
    } else {
        0.0
    }
}

impl PlaybackWorker {
    /// 根据命令类型维护休眠恢复状态：用户显式操作会取消等待/清除保存的位置。
    pub(super) fn prepare_command(&mut self, command: &PlaybackCommand) {
        // 换歌、切歌、清空队列与停止会结束试听；队列编辑、音量、模式、暂停/继续与进度拖动不影响。
        if matches!(
            command,
            PlaybackCommand::PlayQueue { .. }
                | PlaybackCommand::PlayQueueAt { .. }
                | PlaybackCommand::PlayIndex(_)
                | PlaybackCommand::Next
                | PlaybackCommand::Previous
                | PlaybackCommand::QueueClear
                | PlaybackCommand::Stop
        ) {
            self.preview = None;
        }
        match command {
            PlaybackCommand::SetVolume(_) | PlaybackCommand::SetMode(_) => {}
            PlaybackCommand::RecoverAfterSuspend { .. } => self.recovery_watch = None,
            PlaybackCommand::Pause => {
                self.cancel_pending_recovery(true);
                self.recovery_watch = None;
            }
            PlaybackCommand::Play | PlaybackCommand::TogglePlay => self.recovery_watch = None,
            _ => {
                self.cancel_pending_recovery(false);
                self.recovery_position = None;
                self.recovery_watch = None;
            }
        }
    }

    /// 系统休眠恢复：丢弃可能失效的旧引擎，等待设备可用后重建并按原位置续播。
    pub(super) fn recover_after_suspend(&mut self, position_secs: f64) {
        let Some(item) = self.active_item().cloned() else {
            self.pending_recovery = None;
            return;
        };
        self.session = None;
        self.recovery_watch = None;
        if let Some(engine) = self.engine.take() {
            engine.stop();
        }
        let now = Instant::now();
        self.recovery_position = None;
        self.pending_recovery = Some(PendingRecovery {
            position_secs: clamp_position_secs(position_secs, item.duration),
            deadline: now + RECOVERY_TIMEOUT,
            next_attempt: now + RECOVERY_INTERVAL,
            attempts: 0,
        });
        self.attempt_recovery();
    }

    /// 检查恢复播放是否已真正开始（音频回调已消费数据），成功后结束监测窗口。
    pub(super) fn check_recovery_watch(&mut self) {
        let Some(watch) = self.recovery_watch.as_ref() else {
            return;
        };
        let progressed = self
            .session
            .as_ref()
            .is_some_and(|session| session.generation.is_some())
            && self.engine.as_deref().is_some_and(|engine| {
                engine.state() == crate::audio_core::PlaybackState::Playing
                    && engine.position_frames() > watch.start_frame
            });
        if progressed {
            self.recovery_watch = None;
        }
    }

    /// 恢复播放启动阶段的失败（如唤醒后网卡尚未就绪）按原位置重试；超过期限或不可重试则交回错误处理。
    pub(super) fn retry_recovery_after_error(&mut self, retryable: bool) -> bool {
        let Some(watch) = self.recovery_watch.take() else {
            return false;
        };
        if !retryable {
            return false;
        }
        let now = Instant::now();
        if now >= watch.deadline {
            self.recovery_position = Some(watch.position_secs);
            return false;
        }
        self.pending_recovery = Some(PendingRecovery {
            position_secs: watch.position_secs,
            deadline: watch.deadline,
            next_attempt: now + RECOVERY_INTERVAL,
            attempts: 0,
        });
        self.set_status(PlaybackStatus::Paused);
        self.emit_queue();
        true
    }

    /// 在播放线程每次 tick 检查是否到达下一次恢复重试时间。
    pub(super) fn maybe_retry_recovery(&mut self) {
        let Some(pending) = self.pending_recovery.as_ref() else {
            return;
        };
        if Instant::now() < pending.next_attempt {
            return;
        }
        self.attempt_recovery();
    }

    /// 取消等待中的恢复；`keep_position` 为真时保留位置供用户稍后播放使用。
    pub(super) fn cancel_pending_recovery(&mut self, keep_position: bool) {
        if let Some(pending) = self.pending_recovery.take()
            && keep_position
        {
            self.recovery_position = Some(pending.position_secs);
        }
    }

    /// 恢复超时后用户再次播放：从保存的休眠位置重试，返回是否已处理本次播放请求。
    pub(super) fn retry_failed_recovery(&mut self) -> bool {
        let Some(position) = self.recovery_position.take() else {
            return false;
        };
        let Some(item) = self.active_item().cloned() else {
            return false;
        };
        if !self.ensure_engine() {
            self.recovery_position = Some(position);
            return true;
        }
        let target = clamp_position_secs(position, item.duration);
        let frame = self.frame_for_secs(target);
        // 已超时的恢复再次手动播放：若仍失败则保留位置供下次重试，不自动循环重试。
        self.recovery_watch = Some(RecoveryWatch {
            position_secs: target,
            deadline: Instant::now(),
            start_frame: frame,
        });
        self.start_play(frame, false);
        true
    }

    /// 尝试用当前等待位置重建引擎并恢复播放；设备尚未就绪时保留状态稍后重试。
    pub(super) fn attempt_recovery(&mut self) {
        let Some(pending) = self.pending_recovery.as_ref() else {
            return;
        };
        let position = pending.position_secs;
        let deadline = pending.deadline;
        let attempts = pending.attempts;
        let Some(item) = self.active_item().cloned() else {
            self.pending_recovery = None;
            return;
        };
        if self.engine.is_none() {
            match self.open_engine() {
                Ok(engine) => self.engine = Some(engine),
                Err(err) => {
                    if Instant::now() >= deadline {
                        self.pending_recovery = None;
                        self.recovery_position = Some(position);
                        self.session = None;
                        self.set_status(PlaybackStatus::Error);
                        self.emit_queue();
                        self.emit(PlaybackEvent::Error {
                            message: friendly_error(&err),
                        });
                    } else {
                        let next = Instant::now() + RECOVERY_INTERVAL;
                        let attempts = attempts + 1;
                        if let Some(pending) = self.pending_recovery.as_mut() {
                            pending.next_attempt = next;
                            pending.attempts = attempts;
                        }
                        eprintln!(
                            "[bili-music] 重建音频引擎失败（第 {attempts} 次），{}ms 后重试: {err}",
                            RECOVERY_INTERVAL.as_millis()
                        );
                    }
                    return;
                }
            }
        }
        let target = clamp_position_secs(position, item.duration);
        let frame = self.frame_for_secs(target);
        self.pending_recovery = None;
        self.recovery_position = None;
        self.recovery_watch = Some(RecoveryWatch {
            position_secs: target,
            deadline,
            start_frame: frame,
        });
        self.start_play(frame, false);
    }

    fn frame_for_secs(&self, secs: f64) -> u64 {
        let rate = self
            .engine
            .as_deref()
            .map(|engine| engine.sample_rate())
            .filter(|rate| *rate > 0)
            .unwrap_or(48_000);
        (secs * rate as f64).round().max(0.0) as u64
    }
}
