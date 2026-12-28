use std::fmt;

use crate::storage::StorageError;

/// 缓存条目唯一键：沿用歌曲的 (bvid, cid)。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub bvid: String,
    pub cid: i64,
}

impl CacheKey {
    pub fn new(bvid: impl Into<String>, cid: i64) -> Self {
        Self {
            bvid: bvid.into(),
            cid,
        }
    }
}

/// 数据库中的缓存状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheEntryStatus {
    Pending,
    Caching,
    Ready,
    Failed,
}

impl CacheEntryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Caching => "caching",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "caching" => Some(Self::Caching),
            "ready" => Some(Self::Ready),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    pub key: CacheKey,
    pub status: CacheEntryStatus,
    pub size: i64,
    pub error: String,
    pub updated_at: i64,
    pub last_played_at: Option<i64>,
}

/// 界面展示用缓存概况。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CacheSummary {
    pub enabled: bool,
    pub consent_seen: bool,
    pub used_bytes: i64,
    pub limit_bytes: i64,
    pub ready_count: i64,
    pub failed_count: i64,
}

/// 缓存后台任务与 UI 之间的状态事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheEvent {
    Summary(CacheSummary),
    EntryChanged {
        key: CacheKey,
        status: CacheEntryStatus,
        size: i64,
        error: String,
    },
    EntryRemoved {
        key: CacheKey,
    },
    Cleared,
}

/// 发往缓存后台 worker 的命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheCommand {
    /// 用户确认启用个人本地缓存。
    Enable,
    /// 用户拒绝启用（记录已询问，保持关闭）。
    DeclineConsent,
    /// 关闭缓存（保留已缓存文件，停止新增缓存与后台下载）。
    Disable,
    EnqueueKeys(Vec<CacheKey>),
    EnqueueSongIds(Vec<i64>),
    RetryFailed,
    Clear,
    RemoveKeys(Vec<CacheKey>),
    Shutdown,
}

#[derive(Debug)]
pub enum CacheError {
    Storage(StorageError),
    Io(String),
    InvalidKey(String),
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(e) => write!(f, "{e}"),
            Self::Io(msg) => write!(f, "缓存文件操作失败: {msg}"),
            Self::InvalidKey(msg) => write!(f, "无效的缓存标识: {msg}"),
        }
    }
}

impl std::error::Error for CacheError {}

impl From<StorageError> for CacheError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}

impl From<std::io::Error> for CacheError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}
