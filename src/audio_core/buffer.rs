use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// 有界 SPSC PCM 环形缓冲，固定存储交错立体声 f32 帧。
///
/// 约定：同一时间只有一个生产者线程调用 `push_frame`，只有一个消费者线程
/// （CPAL 音频回调）调用 `pop_frame`。`reset` 只能在生产者和消费者都确认停止访问时调用。
pub struct PcmRing {
    data: UnsafeCell<Vec<f32>>,
    capacity_frames: usize,
    mask: usize,
    write: AtomicUsize,
    read: AtomicUsize,
    producer_finished: AtomicBool,
    started: AtomicBool,
    underrun_frames: AtomicU64,
    frames_written: AtomicU64,
    frames_read: AtomicU64,
}

// 安全性：数据槽位按原子索引划分读写区间，读写区间不重叠；单生产者/单消费者由调用约定保证。
unsafe impl Send for PcmRing {}
unsafe impl Sync for PcmRing {}

impl PcmRing {
    /// `capacity_frames` 会向上取整为 2 的幂；总内存 = capacity_frames * 2 * 4 字节。
    pub fn new(capacity_frames: usize) -> Self {
        let capacity_frames = capacity_frames.max(2).next_power_of_two();
        Self {
            data: UnsafeCell::new(vec![0.0; capacity_frames * 2]),
            capacity_frames,
            mask: capacity_frames - 1,
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            producer_finished: AtomicBool::new(false),
            started: AtomicBool::new(false),
            underrun_frames: AtomicU64::new(0),
            frames_written: AtomicU64::new(0),
            frames_read: AtomicU64::new(0),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    pub fn buffered_frames(&self) -> usize {
        let read = self.read.load(Ordering::Acquire);
        let write = self.write.load(Ordering::Acquire);
        write.wrapping_sub(read)
    }

    /// 生产者调用：写入一帧立体声样本，缓冲已满时返回 false。
    pub fn push_frame(&self, left: f32, right: f32) -> bool {
        let write = self.write.load(Ordering::Relaxed);
        let read = self.read.load(Ordering::Acquire);
        if write.wrapping_sub(read) >= self.capacity_frames {
            return false;
        }
        let base = (write & self.mask) * 2;
        // 安全性：写入位置位于 [write, read+capacity) 区间，消费者不会访问。
        unsafe {
            let data = &mut *self.data.get();
            data[base] = left;
            data[base + 1] = right;
        }
        self.write.store(write.wrapping_add(1), Ordering::Release);
        self.frames_written.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// 消费者调用（音频回调）：取出一帧立体声样本，无数据返回 None。
    pub fn pop_frame(&self) -> Option<(f32, f32)> {
        let read = self.read.load(Ordering::Relaxed);
        let write = self.write.load(Ordering::Acquire);
        if read == write {
            if self.started.load(Ordering::Relaxed)
                && !self.producer_finished.load(Ordering::Acquire)
            {
                self.underrun_frames.fetch_add(1, Ordering::Relaxed);
            }
            return None;
        }
        let base = (read & self.mask) * 2;
        // 安全性：读取位置位于 [read, write) 区间，生产者不会访问。
        let (left, right) = unsafe {
            let data = &*self.data.get();
            (data[base], data[base + 1])
        };
        self.read.store(read.wrapping_add(1), Ordering::Release);
        self.frames_read.fetch_add(1, Ordering::Relaxed);
        self.started.store(true, Ordering::Relaxed);
        Some((left, right))
    }

    pub fn mark_producer_finished(&self) {
        self.producer_finished.store(true, Ordering::Release);
    }

    pub fn is_producer_finished(&self) -> bool {
        self.producer_finished.load(Ordering::Acquire)
    }

    pub fn reset(&self) {
        self.write.store(0, Ordering::SeqCst);
        self.read.store(0, Ordering::SeqCst);
        self.producer_finished.store(false, Ordering::SeqCst);
        self.started.store(false, Ordering::SeqCst);
        self.underrun_frames.store(0, Ordering::SeqCst);
        self.frames_written.store(0, Ordering::SeqCst);
        self.frames_read.store(0, Ordering::SeqCst);
    }

    pub fn underrun_frames(&self) -> u64 {
        self.underrun_frames.load(Ordering::Relaxed)
    }

    pub fn frames_written(&self) -> u64 {
        self.frames_written.load(Ordering::Relaxed)
    }

    pub fn frames_read(&self) -> u64 {
        self.frames_read.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn fifo_and_capacity_are_bounded() {
        let ring = PcmRing::new(4);
        assert_eq!(ring.capacity_frames(), 4);
        assert_eq!(ring.pop_frame(), None);
        for i in 0..4 {
            assert!(ring.push_frame(i as f32, -(i as f32)));
        }
        assert!(!ring.push_frame(99.0, 99.0));
        assert_eq!(ring.buffered_frames(), 4);
        for i in 0..4 {
            assert_eq!(ring.pop_frame(), Some((i as f32, -(i as f32))));
        }
        assert_eq!(ring.pop_frame(), None);
        assert_eq!(ring.frames_written(), 4);
        assert_eq!(ring.frames_read(), 4);
    }

    #[test]
    fn underrun_only_counts_after_playback_started() {
        let ring = PcmRing::new(4);
        assert_eq!(ring.pop_frame(), None);
        assert_eq!(ring.underrun_frames(), 0);
        assert!(ring.push_frame(1.0, 1.0));
        assert_eq!(ring.pop_frame(), Some((1.0, 1.0)));
        assert_eq!(ring.pop_frame(), None);
        assert_eq!(ring.underrun_frames(), 1);
    }

    #[test]
    fn natural_end_padding_is_not_counted_as_underrun() {
        let ring = PcmRing::new(4);
        assert!(ring.push_frame(0.5, -0.5));
        ring.mark_producer_finished();
        assert_eq!(ring.pop_frame(), Some((0.5, -0.5)));
        assert_eq!(ring.pop_frame(), None);
        assert_eq!(ring.underrun_frames(), 0);
    }

    #[test]
    fn reset_clears_indices_and_metrics() {
        let ring = PcmRing::new(4);
        assert!(ring.push_frame(1.0, 2.0));
        ring.mark_producer_finished();
        ring.reset();
        assert_eq!(ring.buffered_frames(), 0);
        assert!(!ring.is_producer_finished());
        assert_eq!(ring.frames_written(), 0);
        assert_eq!(ring.frames_read(), 0);
        assert_eq!(ring.pop_frame(), None);
    }

    #[test]
    fn single_producer_single_consumer_stress_preserves_order() {
        let ring = Arc::new(PcmRing::new(64));
        let producer_ring = ring.clone();
        let total = 200_000usize;
        let producer = std::thread::spawn(move || {
            for i in 0..total {
                let v = i as f32;
                while !producer_ring.push_frame(v, v + 0.5) {
                    std::thread::yield_now();
                }
            }
            producer_ring.mark_producer_finished();
        });
        let mut received = 0usize;
        let mut last = -1.0f32;
        loop {
            match ring.pop_frame() {
                Some((l, r)) => {
                    assert!(l > last, "帧顺序错乱: {l} <= {last}");
                    assert_eq!(r, l + 0.5);
                    last = l;
                    received += 1;
                }
                None => {
                    if ring.is_producer_finished() && ring.buffered_frames() == 0 {
                        break;
                    }
                    std::thread::yield_now();
                }
            }
        }
        producer.join().unwrap();
        assert_eq!(received, total);
    }
}
