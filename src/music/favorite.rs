use std::sync::Arc;

use crate::music::models::{Page, PageRequest, Song};
use crate::music::service::{MusicError, validate_page};
use crate::storage::repositories::{PlaylistRepository, SongRepository};
use crate::storage::{Database, now_unix_seconds};

/// 收藏 ＝ 「我喜欢的」系统歌单的成员关系，底层复用歌单存储。
#[derive(Clone)]
pub struct FavoriteService {
    db: Arc<Database>,
}

impl FavoriteService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    /// 收藏歌曲（加入系统歌单）；已收藏时幂等返回 false，新收藏返回 true。
    pub fn add(&self, song_id: i64) -> Result<bool, MusicError> {
        let now = now_unix_seconds();
        let added = self.db.transaction(|tx| -> Result<bool, MusicError> {
            ensure_song_exists(tx, song_id)?;
            let playlist_id = PlaylistRepository::favorites_id(tx)?;
            if PlaylistRepository::contains_song(tx, playlist_id, song_id)? {
                return Ok(false);
            }
            PlaylistRepository::add_song(tx, playlist_id, song_id, now)?;
            Ok(true)
        })?;
        Ok(added)
    }

    /// 取消收藏（从系统歌单移除）；返回是否确实移除了收藏。
    pub fn remove(&self, song_id: i64) -> Result<bool, MusicError> {
        let now = now_unix_seconds();
        let removed = self.db.transaction(|tx| -> Result<bool, MusicError> {
            ensure_song_exists(tx, song_id)?;
            let playlist_id = PlaylistRepository::favorites_id(tx)?;
            Ok(PlaylistRepository::remove_song(tx, playlist_id, song_id, now)?)
        })?;
        Ok(removed)
    }

    pub fn is_favorite(&self, song_id: i64) -> Result<bool, MusicError> {
        let favorite = self.db.with_conn(|conn| -> Result<bool, MusicError> {
            ensure_song_exists(conn, song_id)?;
            let playlist_id = PlaylistRepository::favorites_id(conn)?;
            Ok(PlaylistRepository::contains_song(conn, playlist_id, song_id)?)
        })?;
        Ok(favorite)
    }

    /// 按系统歌单中的位置顺序分页读取收藏歌曲。
    pub fn list(&self, page: PageRequest) -> Result<Page<Song>, MusicError> {
        validate_page(page)?;
        let (items, total) = self.db.with_conn(|conn| -> Result<(Vec<Song>, u64), MusicError> {
            let playlist_id = PlaylistRepository::favorites_id(conn)?;
            let total = PlaylistRepository::count_songs(conn, playlist_id)?;
            let all = PlaylistRepository::list_songs(conn, playlist_id)?;
            let start = usize::try_from(page.offset).unwrap_or(usize::MAX);
            let items = all
                .into_iter()
                .skip(start)
                .take(page.limit as usize)
                .map(|item| item.song)
                .collect();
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
        self.db.with_conn(|conn| -> Result<u64, MusicError> {
            let playlist_id = PlaylistRepository::favorites_id(conn)?;
            Ok(PlaylistRepository::count_songs(conn, playlist_id)?)
        })
    }
}

fn ensure_song_exists(conn: &rusqlite::Connection, song_id: i64) -> Result<(), MusicError> {
    if SongRepository::get(conn, song_id)?.is_none() {
        return Err(MusicError::SongNotFound(song_id));
    }
    Ok(())
}
