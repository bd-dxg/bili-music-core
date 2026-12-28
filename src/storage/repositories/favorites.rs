use rusqlite::{Connection, params};

use crate::music::models::Song;
use crate::storage::StorageError;
use crate::storage::repositories::{SONG_COLUMNS, SongRepository, row_to_song};

pub struct FavoriteRepository;

impl FavoriteRepository {
    /// 添加收藏；已收藏时幂等返回 false，新收藏返回 true。
    pub fn add(conn: &Connection, song_id: i64, now: i64) -> Result<bool, StorageError> {
        if SongRepository::get(conn, song_id)?.is_none() {
            return Err(StorageError::NotFound(format!("song {song_id}")));
        }
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO favorites (song_id, created_at) VALUES (?1, ?2)",
            params![song_id, now],
        )?;
        Ok(inserted > 0)
    }

    pub fn remove(conn: &Connection, song_id: i64) -> Result<bool, StorageError> {
        let removed = conn.execute(
            "DELETE FROM favorites WHERE song_id = ?1",
            params![song_id],
        )?;
        Ok(removed > 0)
    }

    pub fn is_favorite(conn: &Connection, song_id: i64) -> Result<bool, StorageError> {
        let exists: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM favorites WHERE song_id = ?1)",
            params![song_id],
            |row| row.get(0),
        )?;
        Ok(exists != 0)
    }

    /// 按收藏时间倒序（同一秒内按 song_id 倒序稳定排序）。
    pub fn list(conn: &Connection, limit: u32, offset: u32) -> Result<Vec<Song>, StorageError> {
        let sql = format!(
            "SELECT {SONG_COLUMNS}
             FROM favorites f
             JOIN songs s ON s.id = f.song_id
             ORDER BY f.created_at DESC, f.song_id DESC
             LIMIT ?1 OFFSET ?2"
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params![limit, offset], row_to_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn count(conn: &Connection) -> Result<u64, StorageError> {
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM favorites", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }
}
