use crate::playback::types::PlaybackStatus;

use super::PlaybackWorker;

impl PlaybackWorker {
    /// 幂等播放：播放中忽略，暂停时恢复，停止/错误时从当前队列项重新开始。
    pub(super) fn play(&mut self) {
        if self.status != PlaybackStatus::Playing {
            self.toggle_play();
        }
    }

    /// 幂等暂停：仅在播放中暂停，其他状态忽略。
    pub(super) fn pause(&mut self) {
        if self.status == PlaybackStatus::Playing {
            self.toggle_play();
        }
    }

    pub(super) fn toggle_play(&mut self) {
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
                if self.engine.is_none() || self.session.is_none() {
                    if self.pending_recovery.is_some() {
                        self.attempt_recovery();
                    } else if !self.retry_failed_recovery() {
                        self.start_play(0, false);
                    }
                    return;
                }
                if let Some(session) = self.session.as_mut() {
                    session.want_paused = false;
                }
                if let Some(engine) = self.engine.as_deref() {
                    engine.resume();
                }
                self.set_status(PlaybackStatus::Playing);
            }
            PlaybackStatus::Stopped | PlaybackStatus::Error => {
                let queue_without_current = !self.queue.is_empty() && self.queue.current().is_none();
                if self.preview.is_none() && queue_without_current {
                    self.queue.set_current(0);
                }
                if self.active_item().is_some() && !self.retry_failed_recovery() {
                    self.start_play(0, false);
                }
            }
        }
    }

    pub(super) fn stop(&mut self) {
        self.session = None;
        if let Some(engine) = self.engine.as_deref() {
            engine.stop();
        }
        self.set_status(PlaybackStatus::Stopped);
        self.emit_progress_now();
    }

    pub(super) fn seek(&mut self, secs: f64) {
        if !secs.is_finite() || !self.status.is_active() {
            return;
        }
        let Some(item) = self.active_item().cloned() else {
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
