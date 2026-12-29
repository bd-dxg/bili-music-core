use crate::playback::types::{PlaybackItem, PlaybackStatus};
use crate::queue::PlaybackQueue;

use super::PlaybackWorker;

impl PlaybackWorker {
    /// 从队列开头开始播放；空队列时停止并广播空队列。
    pub(super) fn play_queue(&mut self, items: Vec<PlaybackItem>, start_index: usize) {
        self.play_queue_at(items, start_index, 0.0);
    }

    /// 从指定位置（秒）开始播放队列：用于恢复上次播放会话。
    pub(super) fn play_queue_at(
        &mut self,
        items: Vec<PlaybackItem>,
        start_index: usize,
        position_secs: f64,
    ) {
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
        if !self.ensure_engine() {
            return;
        }
        let rate = self
            .engine
            .as_deref()
            .map(|engine| engine.sample_rate())
            .filter(|rate| *rate > 0)
            .unwrap_or(48_000);
        let duration = self
            .queue
            .current()
            .map(|item| item.duration.max(0) as f64)
            .unwrap_or(0.0);
        let target = if position_secs.is_finite() {
            position_secs.max(0.0)
        } else {
            0.0
        };
        let target = if duration > 0.0 {
            target.min(duration)
        } else {
            target
        };
        let frame = (target * rate as f64).round().max(0.0) as u64;
        self.start_play(frame, false);
    }
}
