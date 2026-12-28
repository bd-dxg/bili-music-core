use std::future::Future;
use std::pin::Pin;

/// 已解析的音频流地址及请求头。不包含任何 Cookie（解析阶段已在 API 客户端处理）。
#[derive(Clone, Debug, Default)]
pub struct ResolvedAudio {
    pub urls: Vec<String>,
    pub headers: Vec<(String, String)>,
}

impl ResolvedAudio {
    pub fn new(urls: Vec<String>) -> Self {
        Self {
            urls,
            headers: Vec::new(),
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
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
