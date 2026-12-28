use crate::audio_core::buffer::PcmRing;
use crate::audio_core::resampler::StereoResampler;
use crate::audio_core::shared::{EngineShared, PlaybackError};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use tokio::sync::mpsc;

/// 可取消的非 seekable 字节流：由网络任务通过有界 mpsc channel 提供数据。
struct StreamSource {
    rx: mpsc::Receiver<Vec<u8>>,
    current: Vec<u8>,
    pos: usize,
}

impl StreamSource {
    fn new(rx: mpsc::Receiver<Vec<u8>>) -> Self {
        Self {
            rx,
            current: Vec::new(),
            pos: 0,
        }
    }
}

impl Read for StreamSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.pos < self.current.len() {
                let available = self.current.len() - self.pos;
                let n = available.min(buf.len());
                buf[..n].copy_from_slice(&self.current[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            match self.rx.blocking_recv() {
                Some(chunk) => {
                    self.current = chunk;
                    self.pos = 0;
                }
                None => return Ok(0),
            }
        }
    }
}

impl Seek for StreamSource {
    fn seek(&mut self, _pos: SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "stream is not seekable",
        ))
    }
}

impl MediaSource for StreamSource {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

const MIN_SAMPLE_RATE: u32 = 8_000;
const MAX_SAMPLE_RATE: u32 = 384_000;

fn valid_sample_rate(rate: u32) -> bool {
    (MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&rate)
}

/// 解码线程入口：顺序解复用 fMP4/m4s，解码并转换为输出采样率立体声，写入有界 PCM 环形缓冲。
/// 线程内部可以阻塞等待网络字节或缓冲空间，但绝不运行在 CPAL 音频回调中。
pub fn run_decoder(
    rx: mpsc::Receiver<Vec<u8>>,
    ring: Arc<PcmRing>,
    shared: Arc<EngineShared>,
    generation: u64,
    out_rate: u32,
    start_frame: u64,
) {
    let cancelled =
        |shared: &EngineShared| shared.is_cancelled() || shared.generation() != generation;
    if cancelled(&shared) {
        return;
    }

    let source = StreamSource::new(rx);
    let mss = MediaSourceStream::new(Box::new(source), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("m4s");
    let mut format = match symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    ) {
        Ok(format) => format,
        Err(err) => {
            if !cancelled(&shared) {
                shared.fail(
                    generation,
                    PlaybackError::Unsupported(format!("容器探测失败: {err}")),
                );
            }
            return;
        }
    };

    let Some(track) = format.default_track(TrackType::Audio).cloned() else {
        shared.fail(generation, PlaybackError::Unsupported("没有音频轨".into()));
        return;
    };
    let Some(codec_params) = track.codec_params.as_ref().and_then(|p| p.audio()) else {
        shared.fail(
            generation,
            PlaybackError::Unsupported("音频轨缺少解码参数".into()),
        );
        return;
    };
    let mut decoder = match symphonia::default::get_codecs()
        .make_audio_decoder(codec_params, &AudioDecoderOptions::default())
    {
        Ok(decoder) => decoder,
        Err(err) => {
            if !cancelled(&shared) {
                shared.fail(generation, PlaybackError::Unsupported(err.to_string()));
            }
            return;
        }
    };

    let mut resampler: Option<StereoResampler> = None;
    let track_id = track.id;
    let mut packet_samples: Vec<f32> = Vec::new();
    let mut stereo_out: Vec<f32> = Vec::new();
    let mut consecutive_decode_errors: u32 = 0;
    let mut skip_remaining = start_frame;

    loop {
        if cancelled(&shared) {
            return;
        }
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::ResetRequired) => {
                // 对非 seekable 流无法重置解码器，视为结束。
                break;
            }
            Err(err) => {
                if cancelled(&shared) || shared.has_error_for(generation) {
                    return;
                }
                shared.fail(
                    generation,
                    PlaybackError::Decode(format!("读取音频包失败: {err}")),
                );
                return;
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        shared.packets_decoded.fetch_add(1, Ordering::Relaxed);
        let audio_buf = match decoder.decode(&packet) {
            Ok(buf) => {
                consecutive_decode_errors = 0;
                buf
            }
            Err(SymphoniaError::DecodeError(_)) => {
                shared.decode_errors.fetch_add(1, Ordering::Relaxed);
                consecutive_decode_errors += 1;
                if consecutive_decode_errors >= 64 {
                    shared.fail(
                        generation,
                        PlaybackError::Decode("连续大量音频包解码失败".into()),
                    );
                    return;
                }
                continue;
            }
            Err(err) => {
                if cancelled(&shared) {
                    return;
                }
                shared.fail(generation, PlaybackError::Decode(err.to_string()));
                return;
            }
        };

        let frames = audio_buf.frames();
        let channels = audio_buf.spec().channels().count();
        let rate = audio_buf.spec().rate();
        if channels == 0 || frames == 0 {
            continue;
        }
        if !valid_sample_rate(rate) || !valid_sample_rate(out_rate) {
            if !cancelled(&shared) {
                shared.fail(
                    generation,
                    PlaybackError::Unsupported(format!(
                        "异常采样率: source={rate}, output={out_rate}"
                    )),
                );
            }
            return;
        }
        let resampler = resampler.get_or_insert_with(|| StereoResampler::new(rate, out_rate));
        let total_samples = audio_buf.samples_interleaved();
        if packet_samples.len() < total_samples {
            packet_samples.resize(total_samples, 0.0);
        }
        audio_buf.copy_to_slice_interleaved(&mut packet_samples[..total_samples]);
        shared
            .frames_decoded
            .fetch_add(frames as u64, Ordering::Relaxed);
        stereo_out.clear();
        resampler.process(&packet_samples[..total_samples], channels, &mut stereo_out);

        let mut out_frame = 0usize;
        let out_frames = stereo_out.len() / 2;
        while out_frame < out_frames {
            if cancelled(&shared) {
                return;
            }
            if consume_skip_frame(&mut skip_remaining) {
                out_frame += 1;
                continue;
            }
            let l = stereo_out[out_frame * 2];
            let r = stereo_out[out_frame * 2 + 1];
            if ring.push_frame(l, r) {
                out_frame += 1;
                shared.frames_emitted.fetch_add(1, Ordering::Relaxed);
            } else {
                // 缓冲已满（下游暂停或网络过快），等待消费者释放空间。
                std::thread::sleep(Duration::from_millis(8));
            }
        }
    }

    if cancelled(&shared) || shared.has_error_for(generation) {
        return;
    }
    ring.mark_producer_finished();
}

/// Seek 定位用：起始帧尚未跳过时消费一帧并返回 true（不写入环形缓冲）。
fn consume_skip_frame(skip_remaining: &mut u64) -> bool {
    if *skip_remaining > 0 {
        *skip_remaining -= 1;
        true
    } else {
        false
    }
}

#[cfg(test)]
#[path = "decoder_tests.rs"]
mod tests;
