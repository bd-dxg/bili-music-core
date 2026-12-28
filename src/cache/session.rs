use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::cache::metadata;
use crate::cache::runtime::CacheRuntime;
use crate::cache::types::{CacheEntryStatus, CacheEvent, CacheKey};
use crate::storage::now_unix_seconds;

/// 一次缓存写入会话：持有 `.part` 文件与写入锁，负责原子提交或保留 partial 续传。
pub struct CacheWriteSession {
    runtime: Arc<CacheRuntime>,
    key: CacheKey,
    file: Mutex<Option<File>>,
    written: AtomicU64,
    finished: AtomicBool,
}

impl CacheWriteSession {
    pub(crate) fn new(runtime: Arc<CacheRuntime>, key: CacheKey, file: File, size: u64) -> Self {
        Self {
            runtime,
            key,
            file: Mutex::new(Some(file)),
            written: AtomicU64::new(size),
            finished: AtomicBool::new(false),
        }
    }

    pub fn key(&self) -> &CacheKey {
        &self.key
    }

    pub fn bytes_written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }

    pub fn write(&self, data: &[u8]) -> std::io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let mut guard = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("缓存写入锁状态异常"))?;
        let Some(file) = guard.as_mut() else {
            return Ok(());
        };
        file.write_all(data)?;
        self.written.fetch_add(data.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    pub fn reset(&self) -> std::io::Result<()> {
        let mut guard = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("缓存写入锁状态异常"))?;
        let Some(file) = guard.as_mut() else {
            return Ok(());
        };
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        self.written.store(0, Ordering::Relaxed);
        Ok(())
    }

    fn flush_and_take(&self) {
        if let Ok(mut guard) = self.file.lock()
            && let Some(mut file) = guard.take()
        {
            let _ = file.flush();
            let _ = file.sync_all();
        }
    }

    /// 流完整结束：重命名 `.part` 为正式文件、标记 ready 并执行 LRU 清理。
    pub fn finish_success(&self) {
        if self.finished.swap(true, Ordering::SeqCst) {
            return;
        }
        self.flush_and_take();
        let size = self.written.load(Ordering::Relaxed) as i64;
        match self.runtime.store().commit_part(&self.key) {
            Ok(actual) => {
                self.runtime
                    .mark_ready_and_enforce(&self.key, actual as i64);
                self.runtime.release_active(&self.key);
            }
            Err(err) => {
                self.runtime
                    .mark_failed(&self.key, size, &format!("提交缓存文件失败: {err}"));
                self.runtime.release_active(&self.key);
            }
        }
    }

    /// 流被取消/失败：保留已写入的 `.part`；无错误时请求后台续传。
    pub fn abort(&self, error: Option<String>) {
        if self.finished.swap(true, Ordering::SeqCst) {
            return;
        }
        self.flush_and_take();
        let size = self.written.load(Ordering::Relaxed) as i64;
        match error {
            Some(message) => {
                self.runtime.mark_failed(&self.key, size, &message);
                self.runtime.release_active(&self.key);
            }
            None => {
                let now = now_unix_seconds();
                let _ = self.runtime.with_conn(|conn| {
                    metadata::set_status(
                        conn,
                        &self.key,
                        CacheEntryStatus::Caching,
                        Some(size),
                        "",
                        now,
                    )
                });
                self.runtime.emit(CacheEvent::EntryChanged {
                    key: self.key.clone(),
                    status: CacheEntryStatus::Caching,
                    size,
                    error: String::new(),
                });
                self.runtime.emit_summary();
                self.runtime.release_active(&self.key);
                if self.runtime.is_enabled() {
                    self.runtime.request_enqueue(self.key.clone());
                }
            }
        }
    }
}

impl Drop for CacheWriteSession {
    fn drop(&mut self) {
        if !self.finished.load(Ordering::SeqCst) {
            self.abort(None);
        }
    }
}
