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

    /// 追加曲目到队列末尾（不自动播放）。
    pub(super) fn enqueue(&mut self, items: Vec<PlaybackItem>) {
        if items.is_empty() {
            return;
        }
        for item in items {
            self.queue.add(item);
        }
        self.emit_queue();
    }

    /// 插入曲目到当前曲目之后，保持传入顺序。
    pub(super) fn insert_next(&mut self, items: Vec<PlaybackItem>) {
        if items.is_empty() {
            return;
        }
        for item in items.into_iter().rev() {
            self.queue.insert_next(item);
        }
        self.emit_queue();
    }

    /// 移除指定下标的队列项；若移除的是当前曲目则切换到新的当前项，队列为空时停止。
    pub(super) fn remove_queue_item(&mut self, index: usize) {
        if index >= self.queue.len() {
            return;
        }
        let was_current = self.queue.current_index() == Some(index);
        if self.queue.remove(index).is_none() {
            return;
        }
        if was_current {
            if self.preview.is_some() {
                // 试听中移除队列当前曲：不动正在出声的试听，只刷新队列。
                self.emit_queue();
                return;
            }
            if self.queue.current().is_none() {
                self.session = None;
                if let Some(engine) = self.engine.as_deref() {
                    engine.stop();
                }
                self.set_status(PlaybackStatus::Stopped);
                self.emit_queue();
                self.emit_progress_now();
                return;
            }
            match self.status {
                PlaybackStatus::Playing => self.start_play(0, false),
                PlaybackStatus::Paused => self.start_play(0, true),
                _ => {
                    self.emit_queue();
                    self.emit_progress_now();
                }
            }
            return;
        }
        self.emit_queue();
    }

    pub(super) fn move_queue_item(&mut self, from: usize, to: usize) {
        if self.queue.move_item(from, to) {
            self.emit_queue();
        }
    }

    pub(super) fn clear_queue(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.queue.clear();
        self.session = None;
        if let Some(engine) = self.engine.as_deref() {
            engine.stop();
        }
        self.set_status(PlaybackStatus::Stopped);
        self.emit_queue();
        self.emit_progress_now();
    }
}
