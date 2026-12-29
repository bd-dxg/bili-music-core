use std::sync::Arc;
use std::sync::OnceLock;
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

/// 懒初始化的 B 站解析器：首次下载时才创建 HTTP 客户端（本地缓存默认关闭）。
#[derive(Default)]
struct LazyBilibiliProvider {
    client: OnceLock<Result<Arc<BilibiliClient>, String>>,
}

impl AudioUrlProvider for LazyBilibiliProvider {
    fn resolve(&self, bvid: String, cid: i64) -> ResolveFuture<'static> {
        let client = self
            .client
            .get_or_init(|| {
                BilibiliClient::new(None)
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            })
            .clone();
        Box::pin(async move {
            let client = client?;
            client
                .resolve_audio(&bvid, Some(cid))
                .await
                .map_err(|e| e.to_string())
        })
    }
}

/// 后台缓存 worker：持有下载队列、限并发任务与命令通道。
pub struct CacheWorker {
    sender: Option<Sender<CacheCommand>>,
    join: Option<JoinHandle<()>>,
}

impl CacheWorker {
    pub fn spawn(runtime: Arc<CacheRuntime>) -> Self {
        Self::spawn_with(runtime, Arc::new(LazyBilibiliProvider::default()))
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
    let mut state = WorkerState::new(runtime, resolver, enqueue_sender);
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
        // 无排队/下载任务时阻塞等待命令，避免空闲时 100ms 定时轮询。
        let command = if state.has_pending_work() {
            match receiver.recv_timeout(TICK) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match receiver.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        match command {
            Some(CacheCommand::Shutdown) => break,
            Some(command) => {
                state.reap();
                handle_command(&mut state, command);
            }
            None => state.reap(),
        }
        state.start_jobs();
    }
    state.cancel_all();
    state.wait_all_jobs();
    state.runtime.set_enqueue_sender(None);
}
