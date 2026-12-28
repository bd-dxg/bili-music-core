use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

/// 播放字节流旁路写入（用于边下边播时同时写入本地缓存）。
/// 实现必须快速返回且不得 panic；写入失败不应中断播放。
pub trait StreamSink: Send + Sync {
    fn write(&self, data: &[u8]);
    /// 网络流完整结束：原子提交缓存。
    fn complete(&self);
    /// 流被取消或失败：保留已下载前缀供后续续传。
    fn abort(&self);
}

/// 已解析的音频流地址及请求头。不包含任何 Cookie（解析阶段已在 API 客户端处理）。
/// 若 `local_file` 存在则优先从本地文件读取，不再访问网络。
#[derive(Clone, Default)]
pub struct ResolvedAudio {
    pub urls: Vec<String>,
    pub headers: Vec<(String, String)>,
    pub local_file: Option<PathBuf>,
    pub sink: Option<Arc<dyn StreamSink>>,
}

impl std::fmt::Debug for ResolvedAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedAudio")
            .field("urls", &self.urls.len())
            .field("headers", &self.headers.len())
            .field("local_file", &self.local_file)
            .field("has_sink", &self.sink.is_some())
            .finish()
    }
}

impl ResolvedAudio {
    pub fn new(urls: Vec<String>) -> Self {
        Self {
            urls,
            ..Self::default()
        }
    }

    pub fn local(path: PathBuf) -> Self {
        Self {
            local_file: Some(path),
            ..Self::default()
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn with_sink(mut self, sink: Option<Arc<dyn StreamSink>>) -> Self {
        self.sink = sink;
        self
    }
}

pub type ResolveFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ResolvedAudio, String>> + Send + 'a>>;

/// 音源解析抽象：B 站播放前重新获取带签名的播放地址；测试可注入本地地址或过期模拟。
pub trait TrackSource: Send + Sync {
    fn resolve(&self) -> ResolveFuture<'_>;
}

/// 静态地址源，适用于测试或已解析好的音轨。
#[derive(Clone, Debug)]
pub struct StaticSource {
    audio: ResolvedAudio,
}

impl StaticSource {
    pub fn new(audio: ResolvedAudio) -> Self {
        Self { audio }
    }

    pub fn from_urls(urls: Vec<String>) -> Self {
        Self::new(ResolvedAudio::new(urls))
    }
}

impl TrackSource for StaticSource {
    fn resolve(&self) -> ResolveFuture<'_> {
        let audio = self.audio.clone();
        Box::pin(async move { Ok(audio) })
    }
}

/// 闭包解析器，便于测试 URL 过期刷新等场景。
pub struct FnSource<F> {
    func: F,
}

impl<F> FnSource<F>
where
    F: Fn() -> ResolveFuture<'static> + Send + Sync,
{
    pub fn new(func: F) -> Self {
        Self { func }
    }
}

impl<F> TrackSource for FnSource<F>
where
    F: Fn() -> ResolveFuture<'static> + Send + Sync,
{
    fn resolve(&self) -> ResolveFuture<'_> {
        (self.func)()
    }
}
