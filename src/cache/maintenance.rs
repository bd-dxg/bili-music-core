use crate::cache::metadata;
use crate::cache::runtime::CacheRuntime;
use crate::cache::types::{CacheError, CacheEvent, CacheKey};

impl CacheRuntime {
    pub(crate) fn enforce_limit(&self, keep: &CacheKey) {
        let limit = self.limit_bytes();
        let Ok(total) = self.with_conn(metadata::total_size) else {
            return;
        };
        if total <= limit {
            return;
        }
        let Ok(candidates) = self.with_conn(|conn| metadata::eviction_candidates(conn, keep))
        else {
            return;
        };
        let mut remaining = total;
        for (key, size) in candidates {
            if remaining <= limit {
                break;
            }
            self.store().remove_entry(&key);
            let _ = self.with_conn(|conn| metadata::delete_entry(conn, &key));
            self.emit(CacheEvent::EntryRemoved { key });
            remaining -= size.max(0);
        }
    }

    pub fn clear(&self) -> Result<(), CacheError> {
        let keys = self.with_conn(metadata::clear_entries)?;
        let _ = self.store().clear();
        for key in keys {
            self.emit(CacheEvent::EntryRemoved { key });
        }
        self.emit(CacheEvent::Cleared);
        self.emit_summary();
        Ok(())
    }

    pub fn remove_key(&self, key: &CacheKey) {
        let _ = self.with_conn(|conn| metadata::delete_entry(conn, key));
        self.store().remove_entry(key);
        self.emit(CacheEvent::EntryRemoved { key: key.clone() });
        self.emit_summary();
    }

    pub fn prune_orphans(&self) {
        let removed = self
            .with_conn(metadata::prune_orphan_entries)
            .unwrap_or_default();
        for key in removed {
            self.store().remove_entry(&key);
        }
    }
}
