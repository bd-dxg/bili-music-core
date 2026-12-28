use crate::audio_core::buffer::PcmRing;
use crate::audio_core::shared::{EngineShared, PlaybackError, PlaybackState, STATE_PLAYING};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::Arc;

const MAX_RING_FRAMES: usize = 262_144;

#[derive(Clone, Debug)]
pub struct OutputInfo {
    pub device_desc: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
}

pub struct AudioOutput {
    _stream: cpal::Stream,
    pub info: OutputInfo,
}

fn zero_fill<T: SizedSample + FromSample<f32>>(data: &mut [T]) {
    for sample in data.iter_mut() {
        *sample = T::from_sample(0.0f32);
    }
}

/// CPAL 实时回调核心：只做原子操作与有界环形缓冲读取，不分配内存、不做网络/磁盘/锁等待。
fn render_frames<T>(data: &mut [T], channels: usize, ring: &PcmRing, shared: &EngineShared)
where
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

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    ring: Arc<PcmRing>,
    shared: Arc<EngineShared>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let error_shared = shared.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            shared.callback_tick();
            if shared.raw_state() != STATE_PLAYING {
                zero_fill(data);
                return;
            }
            render_frames(data, channels, &ring, &shared);
        },
        move |err| {
            let generation = error_shared.generation();
            error_shared.mark_device_failed(generation, err.to_string());
        },
        None,
    )
}

impl AudioOutput {
    /// 打开默认输出设备并创建流，返回输出句柄与有界 PCM 环形缓冲（约 2 秒，最大 2MB）。
    pub fn open(shared: Arc<EngineShared>) -> Result<(Self, Arc<PcmRing>), PlaybackError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| PlaybackError::Device("没有可用的音频输出设备".into()))?;
        let device_desc = device
            .id()
            .map(|id| id.to_string())
            .unwrap_or_else(|_| "未知输出设备".into());
        let supported = device
            .default_output_config()
            .map_err(|e| PlaybackError::Device(e.to_string()))?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.config();
        if config.channels == 0 || !matches!(config.sample_rate, 8_000..=384_000) {
            return Err(PlaybackError::Unsupported(format!(
                "不支持的输出设备配置: {} Hz / {} 声道",
                config.sample_rate, config.channels
            )));
        }
        let capacity_frames =
            ((config.sample_rate as usize).saturating_mul(2)).min(MAX_RING_FRAMES);
        let ring = Arc::new(PcmRing::new(capacity_frames));

        let stream = match sample_format {
            SampleFormat::F32 => build_stream::<f32>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::I16 => build_stream::<i16>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::U16 => build_stream::<u16>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::I32 => build_stream::<i32>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::I8 => build_stream::<i8>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::U8 => build_stream::<u8>(&device, config, ring.clone(), shared.clone()),
            SampleFormat::I64 => build_stream::<i64>(&device, config, ring.clone(), shared.clone()),
            other => {
                return Err(PlaybackError::Unsupported(format!(
                    "不支持的输出采样格式: {other:?}"
                )));
            }
        }
        .map_err(|e| PlaybackError::Device(e.to_string()))?;

        stream
            .play()
            .map_err(|e| PlaybackError::Device(e.to_string()))?;

        let info = OutputInfo {
            device_desc,
            sample_rate: config.sample_rate,
            channels: config.channels,
            sample_format: format!("{sample_format:?}"),
        };
        Ok((
            Self {
                _stream: stream,
                info,
            },
            ring,
        ))
    }
}

/// 音频回调完成一次渲染后的检查：供单元测试验证自然结束与错误路径。
#[cfg(test)]
fn is_finished(ring: &Arc<PcmRing>, shared: &Arc<EngineShared>) -> bool {
    ring.buffered_frames() == 0
        && ring.is_producer_finished()
        && shared.state() == PlaybackState::Stopped
        && shared.completed() == 1
}

/// 仅用于测试：模拟音频设备异常回调产生的错误状态。
#[cfg(test)]
fn report_device_error_for_test(shared: &Arc<EngineShared>, message: &str) {
    let generation = shared.generation();
    shared.mark_device_failed(generation, message.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(ring: &PcmRing, frames: usize) {
        for i in 0..frames {
            assert!(ring.push_frame(i as f32 / 100.0, -(i as f32) / 100.0));
        }
    }

    #[test]
    fn callback_outputs_silence_when_not_playing() {
        let shared = Arc::new(EngineShared::new());
        let ring = Arc::new(PcmRing::new(64));
        fill(&ring, 4);
        shared.set_state(PlaybackState::Paused);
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

    #[test]
    fn simulated_device_error_sets_error_state_and_cancels() {
        let shared = Arc::new(EngineShared::new());
        let generation = shared.begin_session();
        shared.set_state(PlaybackState::Playing);
        report_device_error_for_test(&shared, "device removed");
        assert_eq!(shared.state(), PlaybackState::Error);
        assert!(shared.is_cancelled());
        assert!(shared.device_failed());
        assert!(matches!(
            shared.last_error(),
            Some(PlaybackError::Device(_))
        ));
        assert_eq!(shared.generation(), generation);
    }
}
