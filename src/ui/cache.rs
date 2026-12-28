use bili_music_core::cache::{CacheCommand, CacheEntryStatus, CacheEvent, CacheKey};

use crate::ui::model::{ConfirmAction, ConfirmDialogState};
use crate::ui::state::AppState;
use std::collections::HashMap;

use bili_music_core::cache::metadata;
use bili_music_core::music::MusicService;
use bili_music_core::music::models::Song;
use bili_music_core::storage::StorageError;

impl AppState {
    pub(crate) fn handle_cache_event(&mut self, event: CacheEvent) {
        match event {
            CacheEvent::Summary(summary) => {
                self.cache_enabled = summary.enabled;
                self.cache_used_bytes = summary.used_bytes;
                self.cache_limit_bytes = summary.limit_bytes;
                self.cache_ready_count = summary.ready_count;
                self.cache_failed_count = summary.failed_count;
                self.cache_consent_prompt = !summary.consent_seen;
            }
            CacheEvent::EntryChanged { key, status, .. } => {
                self.cache_status_map.insert(key.clone(), status);
                self.apply_cache_status_to_songs(&key, Some(status));
            }
            CacheEvent::EntryRemoved { key } => {
                self.cache_status_map.remove(&key);
                self.apply_cache_status_to_songs(&key, None);
            }
            CacheEvent::Cleared => {
                self.cache_status_map.clear();
                for song in &mut self.songs {
                    song.cache_status = None;
                }
                if let Some(current) = &mut self.current_song {
                    current.cache_status = None;
                }
            }
        }
    }

    fn apply_cache_status_to_songs(&mut self, key: &CacheKey, status: Option<CacheEntryStatus>) {
        for song in &mut self.songs {
            if song.bvid == key.bvid && song.cid == key.cid {
                song.cache_status = status;
            }
        }
        if let Some(current) = &mut self.current_song
            && current.bvid == key.bvid
            && current.cid == key.cid
        {
            current.cache_status = status;
        }
    }

    pub(crate) fn cache_status_for(&self, bvid: &str, cid: i64) -> Option<CacheEntryStatus> {
        let key = CacheKey::new(bvid.to_string(), cid);
        if let Some(status) = self.cache_status_map.get(&key) {
            return Some(*status);
        }
        self.songs
            .iter()
            .find(|song| song.bvid == bvid && song.cid == cid)
            .and_then(|song| song.cache_status)
    }

    pub(crate) fn open_cache_dialog(&mut self) {
        self.cache_dialog_open = true;
    }

    pub(crate) fn close_cache_dialog(&mut self) {
        self.cache_dialog_open = false;
    }

    pub(crate) fn accept_cache_consent(&mut self) -> Option<CacheCommand> {
        self.cache_consent_prompt = false;
        self.cache_enabled = true;
        Some(CacheCommand::Enable)
    }

    pub(crate) fn decline_cache_consent(&mut self) -> Option<CacheCommand> {
        self.cache_consent_prompt = false;
        Some(CacheCommand::DeclineConsent)
    }

    pub(crate) fn toggle_cache_command(&mut self) -> Option<CacheCommand> {
        if self.cache_enabled {
            Some(CacheCommand::Disable)
        } else {
            Some(CacheCommand::Enable)
        }
    }

    pub(crate) fn retry_failed_cache_command(&mut self) -> Option<CacheCommand> {
        if self.cache_failed_count > 0 {
            Some(CacheCommand::RetryFailed)
        } else {
            None
        }
    }

    pub(crate) fn request_clear_cache(&mut self) {
        self.cache_dialog_open = false;
        self.confirm_dialog = Some(ConfirmDialogState {
            action: ConfirmAction::ClearCache,
            title: "清空缓存".to_string(),
            message: "确定要清空全部本地音频缓存吗？已缓存的歌曲之后需要重新联网缓存。".to_string(),
            confirm_label: "清空缓存".to_string(),
        });
    }
}

pub(crate) fn cache_statuses(
    service: &MusicService,
    songs: &[Song],
) -> HashMap<(String, i64), CacheEntryStatus> {
    if songs.is_empty() {
        return HashMap::new();
    }
    let keys: Vec<CacheKey> = songs
        .iter()
        .map(|song| CacheKey::new(song.bvid.clone(), song.cid))
        .collect();
    service
        .db()
        .with_conn(|conn| metadata::statuses_for(conn, &keys).map_err(StorageError::from))
        .unwrap_or_default()
        .into_iter()
        .map(|(key, status)| ((key.bvid, key.cid), status))
        .collect()
}

pub(crate) fn format_bytes(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * KB;
    const GB: f64 = 1024.0 * MB;
    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{} B", bytes as i64)
    }
}

pub(crate) fn cache_display(status: Option<CacheEntryStatus>) -> (&'static str, i32) {
    match status {
        Some(CacheEntryStatus::Pending) => ("排队", 1),
        Some(CacheEntryStatus::Caching) => ("缓存中", 2),
        Some(CacheEntryStatus::Ready) => ("已缓存", 3),
        Some(CacheEntryStatus::Failed) => ("缓存失败", 4),
        None => ("", 0),
    }
}
