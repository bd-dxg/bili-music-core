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
pub const SETTING_ENABLED: &str = "cache_enabled";
pub const SETTING_CONSENT_SEEN: &str = "cache_consent_seen";

#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod worker_tests;
