mod download;
mod maintenance;
pub mod metadata;
pub mod runtime;
pub mod session;
mod settings;
pub mod sink;
pub mod store;
pub mod types;
pub mod worker;
mod worker_state;

pub use runtime::CacheRuntime;
pub use session::CacheWriteSession;
pub use sink::CacheSink;
pub use store::CacheStore;
pub use types::{
    CacheCommand, CacheEntry, CacheEntryStatus, CacheError, CacheEvent, CacheKey, CacheSummary,
};
pub use worker::{AudioUrlProvider, CacheWorker};

/// 默认缓存容量上限：5GB。
pub const DEFAULT_LIMIT_BYTES: i64 = 5 * 1024 * 1024 * 1024;

/// 单个视频允许缓存的时长上限（秒）：超过 60 分钟的视频一律不缓存。
/// 超长视频（如数小时合集）整段音频可达数 GB，会击穿缓存上限并挤掉其他缓存。
pub const MAX_CACHE_DURATION_SECS: i64 = 60 * 60;
pub const SETTING_ENABLED: &str = "cache_enabled";
pub const SETTING_CONSENT_SEEN: &str = "cache_consent_seen";

#[cfg(test)]
mod sink_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod worker_tests;
