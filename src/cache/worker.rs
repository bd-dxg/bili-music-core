use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::audio_core::source::ResolveFuture;
use crate::bilibili::BilibiliClient;
use crate::cache::metadata;
use crate::cache::runtime::CacheRuntime;
use crate::cache::types::CacheCommand;
use crate::cache::worker_state::{WorkerState, handle_command};
use crate::storage::StorageError;

const TICK: Duration = Duration::from_millis(100);

/// 解析 B 站音频地址的抽象，测试可注入静态地址。
pub trait AudioUrlProvider: Send + Sync {
    fn resolve(&self, bvid: String, cid: i64) -> ResolveFuture<'static>;
}

pub struct BilibiliAudioProvider {
    client: Arc<BilibiliClient>,
}

impl AudioUrlProvider for BilibiliAudioProvider {
    fn resolve(&self, bvid: String, cid: i64) -> ResolveFuture<'static> {
        let client = Arc::clone(&self.client);
        Box::pin(async move {
            client
                .resolve_audio(&bvid, Some(cid))
                .await
                .map_err(|e| e.to_string())
        })
    }
}

struct FailingProvider(String);

impl AudioUrlProvider for FailingProvider {
    fn resolve(&self, _bvid: String, _cid: i64) -> ResolveFuture<'static> {
        let message = self.0.clone();
        Box::pin(async move { Err(message) })
    }
}

/// 后台缓存 worker：持有下载队列、限并发任务与命令通道。
pub struct CacheWorker {
    sender: Option<Sender<CacheCommand>>,
    join: Option<JoinHandle<()>>,
}

impl CacheWorker {
    pub fn spawn(runtime: Arc<CacheRuntime>) -> Self {
        let provider: Arc<dyn AudioUrlProvider> = match BilibiliClient::new(None) {
            Ok(client) => Arc::new(BilibiliAudioProvider {
                client: Arc::new(client),
            }),
            Err(err) => Arc::new(FailingProvider(format!("初始化 B 站客户端失败: {err}"))),
        };
        Self::spawn_with(runtime, provider)
    }

    pub fn spawn_with(runtime: Arc<CacheRuntime>, resolver: Arc<dyn AudioUrlProvider>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let enqueue_sender = sender.clone();
        let join = thread::Builder::new()
            .name("bili-music-cache".to_string())
            .spawn(move || run_worker(runtime, resolver, receiver, enqueue_sender))
            .ok();
        Self {
            sender: Some(sender),
            join,
        }
    }

    pub fn send(&self, command: CacheCommand) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(command);
        }
    }

    pub fn command_sender(&self) -> Sender<CacheCommand> {
        self.sender
            .clone()
            .expect("cache worker command sender unavailable")
    }

    pub fn is_alive(&self) -> bool {
        self.join.is_some()
    }
}

impl Drop for CacheWorker {
    fn drop(&mut self) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(CacheCommand::Shutdown);
        }
        self.sender = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run_worker(
    runtime: Arc<CacheRuntime>,
    resolver: Arc<dyn AudioUrlProvider>,
    receiver: Receiver<CacheCommand>,
    enqueue_sender: Sender<CacheCommand>,
) {
    runtime.set_enqueue_sender(Some(enqueue_sender.clone()));
    runtime.prune_orphans();
    runtime.emit_summary();
    let client = match reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            eprintln!(
                "[bili-music] 初始化缓存下载客户端失败: {}",
                err.without_url()
            );
            runtime.set_enqueue_sender(None);
            return;
        }
    };
    let mut state = WorkerState::new(runtime, resolver, client, enqueue_sender);
    if state.runtime.is_enabled() {
        let keys = state
            .runtime
            .db()
            .with_conn(|conn| {
                metadata::library_keys_needing_cache(conn).map_err(StorageError::from)
            })
            .unwrap_or_default();
        state.enqueue(keys);
    }
    loop {
        match receiver.recv_timeout(TICK) {
            Ok(CacheCommand::Shutdown) => break,
            Ok(command) => {
                state.reap();
                handle_command(&mut state, command);
            }
            Err(RecvTimeoutError::Timeout) => {
                state.reap();
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        state.start_jobs();
    }
    state.cancel_all();
    state.wait_all_jobs();
    state.runtime.set_enqueue_sender(None);
}
