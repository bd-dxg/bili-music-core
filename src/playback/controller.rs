use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use super::backend::{AudioFactory, BilibiliProvider, SourceProvider, default_audio_factory};
use super::types::{PlaybackCommand, PlaybackEvent};
use super::worker::PlaybackWorker;

use crate::cache::CacheRuntime;

/// 播放控制器对外句柄：UI 只通过命令通道操作，事件由后台控制线程回调回传。
pub struct PlaybackController {
    cmd_tx: Option<Sender<PlaybackCommand>>,
    handle: Option<JoinHandle<()>>,
}

impl PlaybackController {
    /// 使用默认 B 站音源与真实 AudioEngine 创建控制器（音频设备在首次播放时懒初始化）。
    pub fn spawn(on_event: impl Fn(PlaybackEvent) + Send + 'static) -> Self {
        let provider: Arc<dyn SourceProvider> = Arc::new(BilibiliProvider::new());
        Self::spawn_with(provider, default_audio_factory(), Box::new(on_event))
    }

    /// 带本地缓存运行时：已缓存优先本地离线播放，未缓存边下边播并写缓存。
    pub fn spawn_with_cache(
        on_event: impl Fn(PlaybackEvent) + Send + 'static,
        cache: Arc<CacheRuntime>,
    ) -> Self {
        let provider: Arc<dyn SourceProvider> = Arc::new(BilibiliProvider::with_cache(cache));
        Self::spawn_with(provider, default_audio_factory(), Box::new(on_event))
    }

    pub(crate) fn spawn_with(
        provider: Arc<dyn SourceProvider>,
        factory: AudioFactory,
        on_event: Box<dyn Fn(PlaybackEvent) + Send + 'static>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let worker = PlaybackWorker::new(provider, factory, on_event);
        let handle = std::thread::Builder::new()
            .name("playback-control".to_string())
            .spawn(move || worker.run(cmd_rx))
            .ok();
        if handle.is_none() {
            eprintln!("[bili-music] 无法创建播放控制线程");
            return Self {
                cmd_tx: None,
                handle: None,
            };
        }
        Self {
            cmd_tx: Some(cmd_tx),
            handle,
        }
    }

    pub fn send(&self, command: PlaybackCommand) {
        if let Some(sender) = &self.cmd_tx {
            let _ = sender.send(command);
        }
    }

    /// 返回命令发送器副本，供平台事件跨线程发送播放命令。
    pub fn command_sender(&self) -> Option<Sender<PlaybackCommand>> {
        self.cmd_tx.clone()
    }
}

impl Drop for PlaybackController {
    fn drop(&mut self) {
        if let Some(sender) = self.cmd_tx.take() {
            let _ = sender.send(PlaybackCommand::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
