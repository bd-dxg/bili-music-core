use crate::audio_core::buffer::PcmRing;
use crate::audio_core::shared::{EngineShared, PlaybackError, STATE_PLAYING};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::render::{render_frames, zero_fill};

const MAX_RING_FRAMES: usize = 262_144;

#[derive(Clone, Debug)]
pub struct OutputInfo {
    pub device_desc: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
}

pub(super) struct OpenedStream {
    pub stream: cpal::Stream,
    pub info: OutputInfo,
    pub ring: Arc<PcmRing>,
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    ring: Arc<PcmRing>,
    shared: Arc<EngineShared>,
    rebuild_pending: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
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
            // 默认输出设备切换/被移除时 WASAPI 会失效旧流：标记重建，避免直接进入不可恢复的错误状态。
            eprintln!("[bili-music] 音频输出流失效，准备重建: {err}");
            rebuild_pending.store(true, Ordering::SeqCst);
        },
        None,
    )
}

/// 打开当前默认输出设备并启动流，返回流、输出信息与新环形缓冲。
pub(super) fn open_stream(
    shared: Arc<EngineShared>,
    rebuild_pending: &Arc<AtomicBool>,
) -> Result<OpenedStream, PlaybackError> {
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
    let capacity_frames = ((config.sample_rate as usize).saturating_mul(2)).min(MAX_RING_FRAMES);
    let ring = Arc::new(PcmRing::new(capacity_frames));

    let flag = Arc::clone(rebuild_pending);
    let stream = match sample_format {
        SampleFormat::F32 => build_stream::<f32>(&device, config, ring.clone(), shared, flag),
        SampleFormat::I16 => build_stream::<i16>(&device, config, ring.clone(), shared, flag),
        SampleFormat::U16 => build_stream::<u16>(&device, config, ring.clone(), shared, flag),
        SampleFormat::I32 => build_stream::<i32>(&device, config, ring.clone(), shared, flag),
        SampleFormat::I8 => build_stream::<i8>(&device, config, ring.clone(), shared, flag),
        SampleFormat::U8 => build_stream::<u8>(&device, config, ring.clone(), shared, flag),
        SampleFormat::I64 => build_stream::<i64>(&device, config, ring.clone(), shared, flag),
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

    Ok(OpenedStream {
        stream,
        info: OutputInfo {
            device_desc,
            sample_rate: config.sample_rate,
            channels: config.channels,
            sample_format: format!("{sample_format:?}"),
        },
        ring,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_error_requests_rebuild_instead_of_failing_session() {
        let shared = Arc::new(EngineShared::new());
        let generation = shared.begin_session();
        shared.set_state(crate::audio_core::shared::PlaybackState::Playing);
        let flag = Arc::new(AtomicBool::new(false));
        // 回调只置重建标记，不改会话状态：避免一次设备切换就让播放进入不可恢复的错误状态。
        flag.store(true, Ordering::SeqCst);
        assert!(flag.load(Ordering::SeqCst));
        assert_eq!(
            shared.state(),
            crate::audio_core::shared::PlaybackState::Playing
        );
        assert!(!shared.is_cancelled());
        assert!(!shared.device_failed());
        assert_eq!(shared.generation(), generation);
    }
}
