use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::cache::download::run_job;
use crate::cache::metadata;
use crate::cache::runtime::CacheRuntime;
use crate::cache::types::{CacheCommand, CacheKey};
use crate::cache::worker::AudioUrlProvider;
use crate::storage::StorageError;

const MAX_CONCURRENT: usize = 2;

struct Job {
    key: CacheKey,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

pub(super) struct WorkerState {
    pub(super) runtime: Arc<CacheRuntime>,
    resolver: Arc<dyn AudioUrlProvider>,
    client: Option<reqwest::Client>,
    pub(super) enqueue_sender: Sender<CacheCommand>,
    queue: VecDeque<CacheKey>,
    queued: HashSet<CacheKey>,
    jobs: Vec<Job>,
}

impl WorkerState {
    pub(super) fn new(
        runtime: Arc<CacheRuntime>,
        resolver: Arc<dyn AudioUrlProvider>,
        enqueue_sender: Sender<CacheCommand>,
    ) -> Self {
        Self {
            runtime,
            resolver,
            client: None,
            enqueue_sender,
            queue: VecDeque::new(),
            queued: HashSet::new(),
            jobs: Vec::new(),
        }
    }

    /// 是否有排队或进行中的下载任务；没有时可以阻塞等待命令。
    pub(super) fn has_pending_work(&self) -> bool {
        !self.queue.is_empty() || !self.jobs.is_empty()
    }

    pub(super) fn enqueue(&mut self, keys: Vec<CacheKey>) {
        if !self.runtime.is_enabled() {
            return;
        }
        // 超过 60 分钟的超长视频不缓存（自动入队与手动入队统一过滤）。
        let keys = self
            .runtime
            .db()
            .with_conn(|conn| {
                metadata::filter_cacheable_keys(conn, &keys).map_err(StorageError::from)
            })
            .unwrap_or(keys);
        for key in keys {
            if self.queued.contains(&key)
                || self.jobs.iter().any(|job| job.key == key)
                || self.runtime.is_active(&key)
                || self.runtime.ready_path(&key).is_some()
            {
                continue;
            }
            self.queued.insert(key.clone());
            self.queue.push_back(key);
        }
    }

    pub(super) fn cancel_all(&mut self) {
        for job in &self.jobs {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.queue.clear();
        self.queued.clear();
    }

    pub(super) fn reap(&mut self) {
        let mut still_running = Vec::new();
        for job in self.jobs.drain(..) {
            if job.handle.is_finished() {
                let _ = job.handle.join();
            } else {
                still_running.push(job);
            }
        }
        self.jobs = still_running;
    }

    pub(super) fn wait_all_jobs(&mut self) {
        for job in self.jobs.drain(..) {
            let _ = job.handle.join();
        }
    }

    pub(super) fn start_jobs(&mut self) {
        if self.queue.is_empty() || !self.runtime.is_enabled() {
            return;
        }
        if self.client.is_none() {
            match reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .read_timeout(Duration::from_secs(20))
                .build()
            {
                Ok(client) => self.client = Some(client),
                Err(err) => {
                    eprintln!(
                        "[bili-music] 初始化缓存下载客户端失败: {}",
                        err.without_url()
                    );
                    self.queue.clear();
                    self.queued.clear();
                    return;
                }
            }
        }
        while self.jobs.len() < MAX_CONCURRENT && self.runtime.is_enabled() {
            let Some(key) = self.queue.pop_front() else {
                break;
            };
            self.queued.remove(&key);
            if self.runtime.ready_path(&key).is_some() || self.runtime.is_active(&key) {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let runtime = Arc::clone(&self.runtime);
            let resolver = Arc::clone(&self.resolver);
            let client = self
                .client
                .as_ref()
                .expect("缓存下载客户端应在启动任务前创建")
                .clone();
            let job_key = key.clone();
            let job_cancel = Arc::clone(&cancel);
            let handle = thread::Builder::new()
                .name("cache-download".to_string())
                .spawn(move || {
                    run_job(runtime, resolver, client, job_key, job_cancel);
                })
                .ok();
            if let Some(handle) = handle {
                self.jobs.push(Job {
                    key,
                    cancel,
                    handle,
                });
            }
        }
    }
}

pub(super) fn handle_command(state: &mut WorkerState, command: CacheCommand) {
    match command {
        CacheCommand::Enable => {
            let _ = state.runtime.set_enabled(true);
            let _ = state.runtime.set_consent_seen();
            let keys = state
                .runtime
                .db()
                .with_conn(|conn| {
                    metadata::library_keys_needing_cache(conn).map_err(StorageError::from)
                })
                .unwrap_or_default();
            state.enqueue(keys);
            state.runtime.emit_summary();
        }
        CacheCommand::DeclineConsent => {
            let _ = state.runtime.set_consent_seen();
            state.runtime.emit_summary();
        }
        CacheCommand::Disable => {
            let _ = state.runtime.set_enabled(false);
            state.cancel_all();
            state.runtime.emit_summary();
        }
        CacheCommand::EnqueueKeys(keys) => state.enqueue(keys),
        CacheCommand::EnqueueSongIds(song_ids) => {
            let keys: Vec<CacheKey> = state
                .runtime
                .db()
                .with_conn(|conn| -> Result<Vec<CacheKey>, StorageError> {
                    let mut keys = Vec::new();
                    for id in song_ids {
                        if let Some(key) =
                            metadata::song_key(conn, id).map_err(StorageError::from)?
                        {
                            keys.push(key);
                        }
                    }
                    Ok(keys)
                })
                .unwrap_or_default();
            state.enqueue(keys);
        }
        CacheCommand::RetryFailed => {
            let keys = state
                .runtime
                .db()
                .with_conn(|conn| metadata::failed_keys(conn).map_err(StorageError::from))
                .unwrap_or_default();
            state.enqueue(keys);
        }
        CacheCommand::Clear => {
            state.runtime.set_enqueue_sender(None);
            state.cancel_all();
            state.wait_all_jobs();
            if let Err(err) = state.runtime.clear() {
                eprintln!("[bili-music] 清空缓存失败: {err}");
            }
            state
                .runtime
                .set_enqueue_sender(Some(state.enqueue_sender.clone()));
        }
        CacheCommand::RemoveKeys(keys) => {
            for key in keys {
                state.runtime.remove_key(&key);
            }
        }
        CacheCommand::Shutdown => {}
    }
}
