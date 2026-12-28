use crate::audio_core::source::ResolveFuture;
use crate::audio_core::{AudioEngine, PlaybackError, PlaybackState, TrackSource};
use crate::bilibili::{BilibiliClient, BilibiliTrack};
use std::sync::Arc;

use super::types::PlaybackItem;

/// PlaybackController 使用的音频后端抽象：真实实现包装 AudioEngine，测试可注入内存假实现。
pub(crate) trait AudioSink: Send {
    fn play(&self, source: Arc<dyn TrackSource>, start_frame: u64);
    fn pause(&self);
    fn resume(&self);
    fn stop(&self);
    fn set_volume(&self, volume: f32);
    fn state(&self) -> PlaybackState;
    fn last_error(&self) -> Option<PlaybackError>;
    fn position_frames(&self) -> u64;
    fn sample_rate(&self) -> u32;
    fn completed(&self) -> u64;
    fn generation(&self) -> u64;
    fn device_failed(&self) -> bool;
}

pub(crate) type AudioFactory = Box<dyn FnMut() -> Result<Box<dyn AudioSink>, PlaybackError> + Send>;

pub(crate) struct RealAudioSink {
    engine: AudioEngine,
}

impl RealAudioSink {
    fn new() -> Result<Self, PlaybackError> {
        AudioEngine::new().map(|engine| Self { engine })
    }
}

impl AudioSink for RealAudioSink {
    fn play(&self, source: Arc<dyn TrackSource>, start_frame: u64) {
        self.engine.play_from(source, start_frame);
    }

    fn pause(&self) {
        self.engine.pause();
    }

    fn resume(&self) {
        self.engine.resume();
    }

    fn stop(&self) {
        self.engine.stop();
    }

    fn set_volume(&self, volume: f32) {
        self.engine.set_volume(volume);
    }

    fn state(&self) -> PlaybackState {
        self.engine.state()
    }

    fn last_error(&self) -> Option<PlaybackError> {
        self.engine.last_error()
    }

    fn position_frames(&self) -> u64 {
        self.engine.stats().position_frames
    }

    fn sample_rate(&self) -> u32 {
        self.engine.output_info().sample_rate
    }

    fn completed(&self) -> u64 {
        self.engine.stats().completed
    }

    fn generation(&self) -> u64 {
        self.engine.stats().generation
    }

    fn device_failed(&self) -> bool {
        self.engine.device_failed()
    }
}

pub(crate) fn default_audio_factory() -> AudioFactory {
    Box::new(|| RealAudioSink::new().map(|sink| Box::new(sink) as Box<dyn AudioSink>))
}

/// 音源提供器：按歌曲 BVID/CID 构造可刷新的 TrackSource；播放时才解析有效 URL。
pub trait SourceProvider: Send + Sync {
    fn source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource>;
}

struct FailingSource(String);

impl TrackSource for FailingSource {
    fn resolve(&self) -> ResolveFuture<'_> {
        let message = self.0.clone();
        Box::pin(async move { Err(message) })
    }
}

/// 默认 B 站音源提供器：共享一个 HTTP 客户端，每次播放/刷新由 BilibiliTrack 请求有效 URL。
pub struct BilibiliProvider {
    client: Option<Arc<BilibiliClient>>,
    init_error: Option<String>,
}

impl BilibiliProvider {
    pub fn new() -> Self {
        match BilibiliClient::new(None) {
            Ok(client) => Self {
                client: Some(Arc::new(client)),
                init_error: None,
            },
            Err(err) => Self {
                client: None,
                init_error: Some(format!("初始化 B 站客户端失败: {err}")),
            },
        }
    }
}

impl Default for BilibiliProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceProvider for BilibiliProvider {
    fn source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        match &self.client {
            Some(client) => Arc::new(BilibiliTrack::new(
                Arc::clone(client),
                item.bvid.clone(),
                Some(item.cid),
            )),
            None => Arc::new(FailingSource(
                self.init_error
                    .clone()
                    .unwrap_or_else(|| "B 站客户端不可用".to_string()),
            )),
        }
    }
}
