use std::sync::Arc;

use crate::music::models::{Page, PageRequest, Song};
use crate::music::service::{MusicError, validate_page};
use crate::storage::repositories::{FavoriteRepository, SongRepository};
use crate::storage::{Database, now_unix_seconds};

#[derive(Clone)]
pub struct FavoriteService {
    db: Arc<Database>,
}

impl FavoriteService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    /// 收藏歌曲；已收藏时幂等返回 false，新收藏返回 true。
    pub fn add(&self, song_id: i64) -> Result<bool, MusicError> {
        let now = now_unix_seconds();
        let added = self.db.with_conn(|conn| -> Result<bool, MusicError> {
            ensure_song_exists(conn, song_id)?;
            Ok(FavoriteRepository::add(conn, song_id, now)?)
        })?;
        Ok(added)
    }

    /// 取消收藏；返回是否确实移除了收藏。
    pub fn remove(&self, song_id: i64) -> Result<bool, MusicError> {
        let removed = self.db.with_conn(|conn| -> Result<bool, MusicError> {
            ensure_song_exists(conn, song_id)?;
            Ok(FavoriteRepository::remove(conn, song_id)?)
        })?;
        Ok(removed)
    }

    pub fn is_favorite(&self, song_id: i64) -> Result<bool, MusicError> {
        let favorite = self.db.with_conn(|conn| -> Result<bool, MusicError> {
            ensure_song_exists(conn, song_id)?;
            Ok(FavoriteRepository::is_favorite(conn, song_id)?)
        })?;
        Ok(favorite)
    }

    pub fn list(&self, page: PageRequest) -> Result<Page<Song>, MusicError> {
        validate_page(page)?;
        let (items, total) = self.db.with_conn(|conn| -> Result<(Vec<Song>, u64), MusicError> {
            let total = FavoriteRepository::count(conn)?;
            let items = FavoriteRepository::list(conn, page.limit, page.offset)?;
            Ok((items, total))
        })?;
        Ok(Page {
            items,
            total,
            limit: page.limit,
            offset: page.offset,
        })
    }

    pub fn count(&self) -> Result<u64, MusicError> {
        Ok(self.db.with_conn(FavoriteRepository::count)?)
    }
}

fn ensure_song_exists(conn: &rusqlite::Connection, song_id: i64) -> Result<(), MusicError> {
    if SongRepository::get(conn, song_id)?.is_none() {
        return Err(MusicError::SongNotFound(song_id));
    }
    Ok(())
}
