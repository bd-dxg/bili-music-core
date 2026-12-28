use crate::cache::metadata;
use crate::cache::runtime::CacheRuntime;
use crate::cache::types::{CacheEntryStatus, CacheError, CacheEvent, CacheSummary};
use crate::cache::{DEFAULT_LIMIT_BYTES, SETTING_CONSENT_SEEN, SETTING_ENABLED};
use crate::storage::now_unix_seconds;

impl CacheRuntime {
    pub fn is_enabled(&self) -> bool {
        self.with_conn(|conn| metadata::get_setting(conn, SETTING_ENABLED))
            .ok()
            .flatten()
            .is_some_and(|value| value == "1")
    }

    pub fn consent_seen(&self) -> bool {
        self.with_conn(|conn| metadata::get_setting(conn, SETTING_CONSENT_SEEN))
            .ok()
            .flatten()
            .is_some_and(|value| value == "1")
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), CacheError> {
        let now = now_unix_seconds();
        let value = if enabled { "1" } else { "0" };
        self.with_conn(|conn| metadata::set_setting(conn, SETTING_ENABLED, value, now))
    }

    pub fn set_consent_seen(&self) -> Result<(), CacheError> {
        let now = now_unix_seconds();
        self.with_conn(|conn| metadata::set_setting(conn, SETTING_CONSENT_SEEN, "1", now))
    }

    pub fn limit_bytes(&self) -> i64 {
        self.with_conn(|conn| metadata::get_setting(conn, "cache_limit_bytes"))
            .ok()
            .flatten()
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_LIMIT_BYTES)
    }

    pub fn summary(&self) -> CacheSummary {
        let enabled = self.is_enabled();
        let consent_seen = self.consent_seen();
        let limit_bytes = self.limit_bytes();
        let (used_bytes, ready_count, failed_count) = self
            .with_conn(|conn| {
                Ok((
                    metadata::total_size(conn)?,
                    metadata::count_status(conn, CacheEntryStatus::Ready)?,
                    metadata::count_status(conn, CacheEntryStatus::Failed)?,
                ))
            })
            .unwrap_or((0, 0, 0));
        CacheSummary {
            enabled,
            consent_seen,
            used_bytes,
            limit_bytes,
            ready_count,
            failed_count,
        }
    }

    pub fn emit_summary(&self) {
        self.emit(CacheEvent::Summary(self.summary()));
    }
}
