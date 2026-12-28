use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::audio_core::StreamSink;
use crate::cache::session::CacheWriteSession;

/// 播放字节流旁路写缓存：仅在整首流完整结束时提交，取消/失败保留 partial 供续传。
pub struct CacheSink {
    session: Mutex<Option<std::sync::Arc<CacheWriteSession>>>,
    failed: AtomicBool,
}

impl CacheSink {
    pub fn new(session: std::sync::Arc<CacheWriteSession>) -> Self {
        Self {
            session: Mutex::new(Some(session)),
            failed: AtomicBool::new(false),
        }
    }

    fn take_session(&self) -> Option<std::sync::Arc<CacheWriteSession>> {
        self.session.lock().ok().and_then(|mut guard| guard.take())
    }
}

impl StreamSink for CacheSink {
    fn write(&self, data: &[u8]) {
        if self.failed.load(Ordering::Relaxed) {
            return;
        }
        let result = {
            let guard = match self.session.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            guard
                .as_ref()
                .map(|session| session.write(data))
                .unwrap_or(Ok(()))
        };
        if let Err(err) = result {
            self.failed.store(true, Ordering::Relaxed);
            if let Some(session) = self.take_session() {
                session.abort(Some(format!("写入缓存失败: {err}")));
            }
        }
    }

    fn complete(&self) {
        if self.failed.load(Ordering::Relaxed) {
            return;
        }
        if let Some(session) = self.take_session() {
            session.finish_success();
        }
    }

    fn abort(&self) {
        if let Some(session) = self.take_session() {
            if self.failed.load(Ordering::Relaxed) {
                // 写入失败时已标记错误并结束会话。
            } else {
                session.abort(None);
            }
        }
    }
}
