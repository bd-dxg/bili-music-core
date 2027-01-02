use crate::audio_core::source::ResolveFuture;
use crate::audio_core::{
    AudioEngine, PlaybackError, PlaybackState, ResolvedAudio, StaticSource, StreamSink, TrackSource,
};
use crate::bilibili::{BilibiliClient, BilibiliTrack};
use crate::cache::{CacheKey, CacheRuntime, CacheSink};
use std::sync::{Arc, Mutex};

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
    /// 输出流是否已失效、需要按当前默认设备重建（仅真实后端可能为真）。
    fn needs_output_rebuild(&self) -> bool {
        false
    }
    /// 重建输出流并返回新的输出采样率；失败时不影响当前会话状态。
    fn rebuild_output(&self) -> Result<u32, PlaybackError> {
        Err(PlaybackError::Unsupported(
            "当前后端不支持重建输出流".into(),
        ))
    }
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

    fn needs_output_rebuild(&self) -> bool {
        self.engine.needs_output_rebuild()
    }

    fn rebuild_output(&self) -> Result<u32, PlaybackError> {
        self.engine.rebuild_output()
    }
}

pub(crate) fn default_audio_factory() -> AudioFactory {
    Box::new(|| RealAudioSink::new().map(|sink| Box::new(sink) as Box<dyn AudioSink>))
}

/// 音源提供器：按歌曲 BVID/CID 构造可刷新的 TrackSource；播放时才解析有效 URL。
pub trait SourceProvider: Send + Sync {
    fn source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource>;

    /// 试听用音源：默认与正式播放相同；带缓存的实现应跳过缓存读写，避免留下痕迹。
    fn preview_source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        self.source_for(item)
    }
}

struct FailingSource(String);

impl TrackSource for FailingSource {
    fn resolve(&self) -> ResolveFuture<'_> {
        let message = self.0.clone();
        Box::pin(async move { Err(message) })
    }
}

/// 默认 B 站音源提供器：共享一个 HTTP 客户端，每次播放/刷新由 BilibiliTrack 请求有效 URL。
/// 配置缓存运行时后：已缓存优先本地文件离线播放，未缓存时边下边播并写入本地缓存。
pub struct BilibiliProvider {
    client: Option<Arc<BilibiliClient>>,
    init_error: Option<String>,
    cache: Option<Arc<CacheRuntime>>,
}

impl BilibiliProvider {
    pub fn new() -> Self {
        Self::build(None)
    }

    pub fn with_cache(cache: Arc<CacheRuntime>) -> Self {
        Self::build(Some(cache))
    }

    fn build(cache: Option<Arc<CacheRuntime>>) -> Self {
        match BilibiliClient::new(None) {
            Ok(client) => Self {
                client: Some(Arc::new(client)),
                init_error: None,
                cache,
            },
            Err(err) => Self {
                client: None,
                init_error: Some(format!("初始化 B 站客户端失败: {err}")),
                cache,
            },
        }
    }
}

impl Default for BilibiliProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// 包装 B 站音源：解析时优先选本地缓存；未缓存时附带流式写缓存 sink。
struct CachingTrack {
    inner: Arc<dyn TrackSource>,
    runtime: Arc<CacheRuntime>,
    key: CacheKey,
    sink: Arc<Mutex<Option<Arc<CacheSink>>>>,
}

impl TrackSource for CachingTrack {
    fn resolve(&self) -> ResolveFuture<'_> {
        let inner = Arc::clone(&self.inner);
        let runtime = Arc::clone(&self.runtime);
        let key = self.key.clone();
        let sink_slot = Arc::clone(&self.sink);
        Box::pin(async move {
            if !runtime.is_enabled() {
                return inner.resolve().await;
            }
            if let Some(path) = runtime.ready_path(&key) {
                return Ok(ResolvedAudio::local(path));
            }
            let audio = inner.resolve().await?;
            if let Some(path) = runtime.ready_path(&key) {
                return Ok(ResolvedAudio::local(path));
            }
            let sink = {
                let mut slot = sink_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if slot.is_none() {
                    *slot = runtime.playback_sink(&key);
                }
                slot.clone()
            };
            let sink = sink.map(|sink| sink as Arc<dyn StreamSink>);
            Ok(audio.with_sink(sink))
        })
    }
}

impl SourceProvider for BilibiliProvider {
    /// 试听不碰缓存：不更新播放记录、不写缓存文件，也不从本地缓存读取。
    fn preview_source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        match &self.client {
            Some(client) => streaming_source(client, item),
            None => self.failing_source(),
        }
    }

    fn source_for(&self, item: &PlaybackItem) -> Arc<dyn TrackSource> {
        let key = CacheKey::new(item.bvid.clone(), item.cid);
        if let Some(runtime) = &self.cache {
            runtime.touch_played(&key);
            if runtime.is_enabled() {
                if let Some(path) = runtime.ready_path(&key) {
                    return Arc::new(StaticSource::new(ResolvedAudio::local(path)));
                }
                if let Some(client) = &self.client {
                    let inner = streaming_source(client, item);
                    return Arc::new(CachingTrack {
                        inner,
                        runtime: Arc::clone(runtime),
                        key,
                        sink: Arc::new(Mutex::new(None)),
                    });
                }
            }
        }
        match &self.client {
            Some(client) => streaming_source(client, item),
            None => self.failing_source(),
        }
    }
}

impl BilibiliProvider {
    fn failing_source(&self) -> Arc<dyn TrackSource> {
        Arc::new(FailingSource(
            self.init_error
                .clone()
                .unwrap_or_else(|| "B 站客户端不可用".to_string()),
        ))
    }
}

/// 不读也不写缓存的纯流式音源。
fn streaming_source(client: &Arc<BilibiliClient>, item: &PlaybackItem) -> Arc<dyn TrackSource> {
    Arc::new(BilibiliTrack::new(
        Arc::clone(client),
        item.bvid.clone(),
        Some(item.cid),
    ))
}

#[cfg(test)]
#[path = "backend_tests.rs"]
mod tests;
