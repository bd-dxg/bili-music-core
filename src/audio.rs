use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// Phase 0 最小音频引擎：解码本地 WAV 到输出设备采样率，并通过 CPAL 循环播放。
/// 不依赖 UI，窗口隐藏时由主线程持有，因此音频流持续运行。
pub struct AudioEngine {
    _stream: cpal::Stream,
    playing: Arc<AtomicBool>,
    cursor: Arc<AtomicUsize>,
    pub device_desc: String,
}

impl AudioEngine {
    pub fn new(wav_path: &str, volume: f32) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "没有可用的音频输出设备".to_string())?;
        let device_desc = device
            .id()
            .map(|id| id.to_string())
            .unwrap_or_else(|_| "未知设备".to_string());

        let supported = device
            .default_output_config()
            .map_err(|e| format!("获取默认输出配置失败: {e}"))?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let out_rate = config.sample_rate;
        let out_channels = config.channels as usize;

        let (file_samples, file_rate, file_channels, duration_ms) = load_wav(wav_path)?;
        let samples = prepare_samples(
            &file_samples,
            file_rate,
            file_channels,
            out_rate,
            out_channels,
            volume,
        );
        if samples.len() / out_channels == 0 {
            return Err("测试音频为空".to_string());
        }
        let samples = Arc::new(samples);
        let playing = Arc::new(AtomicBool::new(false));
        let cursor = Arc::new(AtomicUsize::new(0));

        println!(
            "设备: {device_desc} | 输出: {} Hz, {} 声道, {:?} | 输入: {file_rate} Hz, {file_channels} 声道, {} ms",
            out_rate, out_channels, sample_format, duration_ms
        );

        let stream = match sample_format {
            SampleFormat::F32 => build_stream::<f32>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::I16 => build_stream::<i16>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::U16 => build_stream::<u16>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::I32 => build_stream::<i32>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::I8 => build_stream::<i8>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::U8 => build_stream::<u8>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            SampleFormat::I64 => build_stream::<i64>(
                &device,
                config,
                samples,
                playing.clone(),
                cursor.clone(),
            ),
            other => return Err(format!("暂不支持的输出采样格式: {other:?}")),
        }
        .map_err(|e| format!("创建音频流失败: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("启动音频流失败: {e}"))?;

        Ok(Self {
            _stream: stream,
            playing,
            cursor,
            device_desc,
        })
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn play(&self) {
        self.playing.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.playing.store(false, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.playing.store(false, Ordering::Relaxed);
        self.cursor.store(0, Ordering::Relaxed);
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    samples: Arc<Vec<f32>>,
    playing: Arc<AtomicBool>,
    cursor: Arc<AtomicUsize>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let frames = samples.len() / channels;
    let err_fn = |err: cpal::Error| eprintln!("音频流错误: {err}");

    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            if !playing.load(Ordering::Relaxed) || frames == 0 {
                for sample in data.iter_mut() {
                    *sample = T::from_sample(0.0f32);
                }
                return;
            }
            for frame in data.chunks_mut(channels) {
                let pos = cursor.fetch_add(1, Ordering::Relaxed) % frames;
                let base = pos * channels;
                for (ch, out) in frame.iter_mut().enumerate() {
                    *out = T::from_sample(samples[base + ch]);
                }
            }
        },
        err_fn,
        None,
    )
}

/// 读取 16-bit PCM WAV，返回交错 f32 样本、采样率、声道数、时长(ms)。
fn load_wav(path: &str) -> Result<(Vec<f32>, u32, usize, u32), String> {
    let mut reader =
        hound::WavReader::open(path).map_err(|e| format!("打开测试音频 {path} 失败: {e}"))?;
    let spec = reader.spec();
    if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
        return Err(format!(
            "测试音频需为 16-bit PCM，实际 {} bit {:?}",
            spec.bits_per_sample, spec.sample_format
        ));
    }
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.map(|v| v as f32 / 32768.0))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("解码测试音频失败: {e}"))?;
    let duration_ms =
        (samples.len() as u64 * 1000 / (spec.sample_rate as u64 * spec.channels as u64)) as u32;
    Ok((
        samples,
        spec.sample_rate,
        spec.channels as usize,
        duration_ms,
    ))
}

/// 将输入样本重采样并映射到输出声道布局（离线线性插值，测试用）。
fn prepare_samples(
    input: &[f32],
    in_rate: u32,
    in_channels: usize,
    out_rate: u32,
    out_channels: usize,
    volume: f32,
) -> Vec<f32> {
    let in_frames = input.len() / in_channels;
    if in_frames == 0 {
        return Vec::new();
    }
    let ratio = in_rate as f64 / out_rate as f64;
    let out_frames = ((in_frames as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_frames * out_channels);
    for i in 0..out_frames {
        let src = i as f64 * ratio;
        let i0 = (src.floor() as usize).min(in_frames - 1);
        let i1 = (i0 + 1).min(in_frames - 1);
        let t = (src - i0 as f64) as f32;
        for ch in 0..out_channels {
            let src_ch = ch.min(in_channels - 1);
            let s0 = input[i0 * in_channels + src_ch];
            let s1 = input[i1 * in_channels + src_ch];
            out.push((s0 + (s1 - s0) * t) * volume);
        }
    }
    out
}
