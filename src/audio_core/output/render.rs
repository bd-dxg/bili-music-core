use crate::audio_core::buffer::PcmRing;
use crate::audio_core::shared::{EngineShared, PlaybackState, STATE_PLAYING};
use cpal::{FromSample, SizedSample};

/// 把整块回调缓冲填成静音（非播放状态时使用）。
pub(super) fn zero_fill<T: SizedSample + FromSample<f32>>(data: &mut [T]) {
    for sample in data.iter_mut() {
        *sample = T::from_sample(0.0f32);
    }
}

/// CPAL 实时回调核心：只做原子操作与有界环形缓冲读取，不分配内存、不做网络/磁盘/锁等待。
pub(super) fn render_frames<T>(
    data: &mut [T],
    channels: usize,
    ring: &PcmRing,
    shared: &EngineShared,
) where
    T: SizedSample + FromSample<f32>,
{
    let zero = T::from_sample(0.0f32);
    let volume = shared.volume();
    for frame in data.chunks_mut(channels) {
        let (l, r) = ring.pop_frame().unwrap_or((0.0, 0.0));
        match frame.len() {
            0 => {}
            1 => frame[0] = T::from_sample((l + r) * 0.5 * volume),
            2 => {
                frame[0] = T::from_sample(l * volume);
                frame[1] = T::from_sample(r * volume);
            }
            n => {
                frame[0] = T::from_sample(l * volume);
                frame[1] = T::from_sample(r * volume);
                for sample in frame.iter_mut().take(n).skip(2) {
                    *sample = zero;
                }
            }
        }
    }
    if ring.buffered_frames() == 0
        && ring.is_producer_finished()
        && shared.raw_state() == STATE_PLAYING
        && shared.compare_exchange_state(PlaybackState::Playing, PlaybackState::Stopped)
    {
        shared.increment_completed();
    }
}

/// 音频回调完成一次渲染后的检查：供单元测试验证自然结束路径。
#[cfg(test)]
pub(super) fn is_finished(
    ring: &std::sync::Arc<PcmRing>,
    shared: &std::sync::Arc<EngineShared>,
) -> bool {
    ring.buffered_frames() == 0
        && ring.is_producer_finished()
        && shared.state() == PlaybackState::Stopped
        && shared.completed() == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn fill(ring: &PcmRing, frames: usize) {
        for i in 0..frames {
            assert!(ring.push_frame(i as f32 / 100.0, -(i as f32) / 100.0));
        }
    }

    #[test]
    fn callback_outputs_silence_when_not_playing() {
        let ring = PcmRing::new(64);
        fill(&ring, 4);
        let mut data = vec![1.0f32; 8];
        zero_fill(&mut data);
        assert!(data.iter().all(|s| *s == 0.0));
        assert_eq!(ring.frames_read(), 0);
    }

    #[test]
    fn callback_renders_stereo_and_handles_extra_channels() {
        let shared = Arc::new(EngineShared::new());
        shared.set_state(PlaybackState::Playing);
        let ring = Arc::new(PcmRing::new(64));
        fill(&ring, 2);
        let mut data = vec![0.0f32; 2 * 4];
        render_frames(&mut data, 4, &ring, &shared);
        assert_eq!(data[0], 0.0);
        assert_eq!(data[1], 0.0);
        assert_eq!(data[2], 0.0);
        assert_eq!(data[3], 0.0);
        assert!((data[4] - 0.01).abs() < 1e-6);
        assert!((data[5] + 0.01).abs() < 1e-6);
        assert_eq!(data[6], 0.0);
        assert_eq!(data[7], 0.0);
    }

    #[test]
    fn callback_counts_underrun_and_completion_after_producer_done() {
        let shared = Arc::new(EngineShared::new());
        shared.set_state(PlaybackState::Playing);
        let ring = Arc::new(PcmRing::new(64));
        fill(&ring, 1);
        ring.mark_producer_finished();
        let mut data = vec![0.0f32; 4];
        render_frames(&mut data, 2, &ring, &shared);
        assert_eq!(ring.frames_read(), 1);
        assert_eq!(ring.underrun_frames(), 0);
        assert!(is_finished(&ring, &shared));
        assert_eq!(shared.state(), PlaybackState::Stopped);
        assert_eq!(shared.completed(), 1);
    }

    #[test]
    fn callback_applies_volume_and_ignores_invalid_values() {
        let shared = Arc::new(EngineShared::new());
        shared.set_state(PlaybackState::Playing);
        let ring = Arc::new(PcmRing::new(64));
        fill(&ring, 2);
        shared.set_volume(0.5);
        let mut data = vec![0.0f32; 4];
        render_frames(&mut data, 2, &ring, &shared);
        assert!((data[2] - 0.005).abs() < 1e-6);
        assert!((data[3] + 0.005).abs() < 1e-6);

        shared.set_volume(2.0);
        assert_eq!(shared.volume(), 1.0);
        shared.set_volume(f32::NAN);
        assert_eq!(shared.volume(), 1.0);
        shared.set_volume(-1.0);
        assert_eq!(shared.volume(), 0.0);
    }
}
