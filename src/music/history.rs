use std::sync::Arc;

use crate::music::models::{Page, PageRequest};
use crate::music::service::{MusicError, validate_page};
use crate::storage::repositories::SongRepository;
use crate::storage::repositories::history::{self, PlaybackHistoryEntry};
use crate::storage::{Database, StorageError, now_unix_seconds};

/// 播放历史最多保留的条数：超出后自动删除最旧记录。
pub const HISTORY_MAX_ENTRIES: usize = 200;

pub struct PlaybackHistoryService {
    db: Arc<Database>,
}

impl PlaybackHistoryService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    /// 记录歌曲开始播放：重复播放更新时间，并把历史裁剪到上限。
    pub fn record(&self, song_id: i64, position_secs: f64) -> Result<(), MusicError> {
        let now = now_unix_seconds();
        self.db.transaction(|tx| -> Result<(), MusicError> {
            if SongRepository::get(tx, song_id)?.is_none() {
                return Err(MusicError::SongNotFound(song_id));
            }
            history::record(tx, song_id, now, position_secs).map_err(|e| {
                MusicError::from(StorageError::from(e))
            })?;
            history::prune(tx, HISTORY_MAX_ENTRIES).map_err(|e| {
                MusicError::from(StorageError::from(e))
            })?;
            Ok(())
        })
    }

    pub fn list(&self, page: PageRequest) -> Result<Page<PlaybackHistoryEntry>, MusicError> {
        validate_page(page)?;
        let (items, total) = self.db.with_conn(|conn| -> Result<_, MusicError> {
            let items = history::list(conn, page.limit, page.offset)
                .map_err(|e| MusicError::from(StorageError::from(e)))?;
            let total = history::count(conn).map_err(|e| MusicError::from(StorageError::from(e)))?;
            Ok((items, total))
        })?;
        Ok(Page {
            items,
            total,
            limit: page.limit,
            offset: page.offset,
        })
    }

    /// 读取全部历史（最多 200 条），供界面搜索过滤使用。
    pub fn list_all(&self) -> Result<Vec<PlaybackHistoryEntry>, MusicError> {
        let mut result = Vec::new();
        let mut offset = 0u32;
        loop {
            let page = self.list(PageRequest::new(200, offset))?;
            let got = page.items.len() as u32;
            let total = page.total;
            result.extend(page.items);
            offset = offset.saturating_add(got);
            if got == 0 || u64::from(offset) >= total {
                break;
            }
        }
        Ok(result)
    }

    pub fn clear(&self) -> Result<usize, MusicError> {
        self.db.with_conn(|conn| -> Result<usize, MusicError> {
            history::clear(conn).map_err(|e| MusicError::from(StorageError::from(e)))
        })
    }

    pub fn count(&self) -> Result<u64, MusicError> {
        self.db.with_conn(|conn| -> Result<u64, MusicError> {
            history::count(conn).map_err(|e| MusicError::from(StorageError::from(e)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::MusicService;
    use crate::music::models::NewSong;

    fn service_with_songs(count: usize) -> (MusicService, Vec<i64>) {
        let service = MusicService::in_memory().unwrap();
        let mut ids = Vec::with_capacity(count);
        for i in 0..count {
            let song = service
                .library()
                .add_song(NewSong::new(
                    format!("BVhist{i:05}"),
                    1,
                    format!("歌曲{i}"),
                ))
                .unwrap();
            ids.push(song.id);
        }
        (service, ids)
    }

    #[test]
    fn record_dedupes_and_updates_position() {
        let (service, ids) = service_with_songs(3);
        let history = service.history();
        history.record(ids[0], 5.0).unwrap();
        history.record(ids[1], 0.0).unwrap();
        history.record(ids[0], 12.0).unwrap();
        let entries = history.list_all().unwrap();
        assert_eq!(entries.len(), 2);
        let first = entries.iter().find(|e| e.song.id == ids[0]).unwrap();
        assert!((first.position_secs - 12.0).abs() < 0.001);
        assert!(entries.iter().any(|e| e.song.id == ids[1]));
        assert_eq!(history.count().unwrap(), 2);
    }

    #[test]
    fn record_prunes_to_max_entries() {
        let (service, ids) = service_with_songs(HISTORY_MAX_ENTRIES + 5);
        let history = service.history();
        for id in &ids {
            history.record(*id, 0.0).unwrap();
        }
        assert_eq!(history.count().unwrap() as usize, HISTORY_MAX_ENTRIES);
        let entries = history.list_all().unwrap();
        assert_eq!(entries.len(), HISTORY_MAX_ENTRIES);
        assert!(entries.iter().all(|entry| entry.song.id != ids[0]));
        assert!(entries.iter().any(|entry| entry.song.id == *ids.last().unwrap()));
    }

    #[test]
    fn deleting_song_cascades_history_and_clear_empties() {
        let (service, ids) = service_with_songs(2);
        let history = service.history();
        history.record(ids[0], 0.0).unwrap();
        history.record(ids[1], 0.0).unwrap();
        service.library().delete_song(ids[0]).unwrap();
        assert_eq!(history.count().unwrap(), 1);
        assert_eq!(history.clear().unwrap(), 1);
        assert_eq!(history.count().unwrap(), 0);
    }

    #[test]
    fn recording_missing_song_is_rejected() {
        let (service, _) = service_with_songs(1);
        assert!(matches!(
            service.history().record(999, 0.0),
            Err(MusicError::SongNotFound(999))
        ));
    }
}
