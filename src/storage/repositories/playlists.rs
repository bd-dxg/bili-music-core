use std::collections::HashSet;

use rusqlite::{Connection, params};

use crate::music::models::{Playlist, PlaylistSong};
use crate::storage::StorageError;
use crate::storage::repositories::{SONG_COLUMNS, SongRepository, row_to_song};

pub struct PlaylistRepository;

impl PlaylistRepository {
    pub fn create(
        conn: &Connection,
        name: &str,
        description: &str,
        now: i64,
    ) -> Result<Playlist, StorageError> {
        conn.execute(
            "INSERT INTO playlists (name, description, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
            params![name, description, now],
        )?;
        let id = conn.last_insert_rowid();
        Self::get(conn, id)?.ok_or_else(|| StorageError::NotFound(format!("playlist {id}")))
    }

    pub fn get(conn: &Connection, id: i64) -> Result<Option<Playlist>, StorageError> {
        let mut stmt = conn.prepare(
            "SELECT id, name, description, created_at, updated_at, is_favorites
             FROM playlists WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(Playlist {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
                is_favorites: row.get(5)?,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// 系统「我喜欢的」歌单 id（迁移后固定存在）。
    pub fn favorites_id(conn: &Connection) -> Result<i64, StorageError> {
        conn.query_row(
            "SELECT id FROM playlists WHERE is_favorites = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => {
                StorageError::NotFound("favorites playlist".to_string())
            }
            other => StorageError::Sqlite(other),
        })
    }

    pub fn list(conn: &Connection) -> Result<Vec<Playlist>, StorageError> {
        let mut stmt = conn.prepare(
            "SELECT id, name, description, created_at, updated_at, is_favorites
             FROM playlists ORDER BY is_favorites DESC, updated_at DESC, id DESC",
        )?;
        let items = stmt
            .query_map([], |row| {
                Ok(Playlist {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                    is_favorites: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn count_songs(conn: &Connection, playlist_id: i64) -> Result<u64, StorageError> {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM playlist_songs WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as u64)
    }

    pub fn update(
        conn: &Connection,
        id: i64,
        name: Option<&str>,
        description: Option<&str>,
        now: i64,
    ) -> Result<Option<Playlist>, StorageError> {
        let changed = conn.execute(
            "UPDATE playlists
             SET name = COALESCE(?2, name),
                 description = COALESCE(?3, description),
                 updated_at = ?4
             WHERE id = ?1",
            params![id, name, description, now],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        Self::get(conn, id)
    }

    pub fn delete(conn: &Connection, id: i64) -> Result<bool, StorageError> {
        let changed = conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn add_song(
        conn: &Connection,
        playlist_id: i64,
        song_id: i64,
        now: i64,
    ) -> Result<(), StorageError> {
        Self::ensure_playlist_exists(conn, playlist_id)?;
        if SongRepository::get(conn, song_id)?.is_none() {
            return Err(StorageError::NotFound(format!("song {song_id}")));
        }
        if Self::contains_song(conn, playlist_id, song_id)? {
            return Err(StorageError::DuplicatePlaylistSong {
                playlist_id,
                song_id,
            });
        }
        let next_position: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_songs WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;
        conn.execute(
            "INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, song_id, next_position, now],
        )?;
        Self::touch(conn, playlist_id, now)?;
        Ok(())
    }

    /// 批量添加：调用方应在事务中调用，任一歌曲不存在或重复时整个批次回滚。
    pub fn add_songs(
        conn: &Connection,
        playlist_id: i64,
        song_ids: &[i64],
        now: i64,
    ) -> Result<usize, StorageError> {
        Self::ensure_playlist_exists(conn, playlist_id)?;
        let mut seen = HashSet::new();
        let base_position: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_songs WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;
        for (offset, &song_id) in song_ids.iter().enumerate() {
            if SongRepository::get(conn, song_id)?.is_none() {
                return Err(StorageError::NotFound(format!("song {song_id}")));
            }
            if !seen.insert(song_id) || Self::contains_song(conn, playlist_id, song_id)? {
                return Err(StorageError::DuplicatePlaylistSong {
                    playlist_id,
                    song_id,
                });
            }
            conn.execute(
                "INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, song_id, base_position + offset as i64, now],
            )?;
        }
        if !song_ids.is_empty() {
            Self::touch(conn, playlist_id, now)?;
        }
        Ok(song_ids.len())
    }

    pub fn remove_song(
        conn: &Connection,
        playlist_id: i64,
        song_id: i64,
        now: i64,
    ) -> Result<bool, StorageError> {
        Self::ensure_playlist_exists(conn, playlist_id)?;
        let removed = conn.execute(
            "DELETE FROM playlist_songs WHERE playlist_id = ?1 AND song_id = ?2",
            params![playlist_id, song_id],
        )?;
        if removed > 0 {
            Self::renumber_positions(conn, playlist_id)?;
            Self::touch(conn, playlist_id, now)?;
        }
        Ok(removed > 0)
    }

    /// 按给定顺序重排歌单；songs 必须与当前成员集合完全一致且无重复。
    pub fn reorder_songs(
        conn: &Connection,
        playlist_id: i64,
        ordered_song_ids: &[i64],
        now: i64,
    ) -> Result<(), StorageError> {
        Self::ensure_playlist_exists(conn, playlist_id)?;
        let current_ids = Self::song_ids(conn, playlist_id)?;
        let current_set: HashSet<i64> = current_ids.iter().copied().collect();
        let mut new_set = HashSet::new();
        for &song_id in ordered_song_ids {
            if !new_set.insert(song_id) {
                return Err(StorageError::InvalidInput(format!(
                    "排序列表包含重复歌曲 {song_id}"
                )));
            }
        }
        if current_set != new_set {
            return Err(StorageError::InvalidInput(
                "排序列表必须包含歌单当前全部歌曲且不能包含其他歌曲".to_string(),
            ));
        }
        for (position, &song_id) in ordered_song_ids.iter().enumerate() {
            conn.execute(
                "UPDATE playlist_songs SET position = ?3
                 WHERE playlist_id = ?1 AND song_id = ?2",
                params![playlist_id, song_id, position as i64],
            )?;
        }
        Self::touch(conn, playlist_id, now)?;
        Ok(())
    }

    pub fn list_songs(
        conn: &Connection,
        playlist_id: i64,
    ) -> Result<Vec<PlaylistSong>, StorageError> {
        let sql = format!(
            "SELECT {SONG_COLUMNS}, ps.position, ps.added_at
             FROM playlist_songs ps
             JOIN songs s ON s.id = ps.song_id
             WHERE ps.playlist_id = ?1
             ORDER BY ps.position ASC, ps.song_id ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params![playlist_id], |row| {
                Ok(PlaylistSong {
                    song: row_to_song(row)?,
                    position: row.get(10)?,
                    added_at: row.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn renumber_positions(conn: &Connection, playlist_id: i64) -> Result<(), StorageError> {
        let ids = Self::song_ids(conn, playlist_id)?;
        for (position, song_id) in ids.into_iter().enumerate() {
            conn.execute(
                "UPDATE playlist_songs SET position = ?3
                 WHERE playlist_id = ?1 AND song_id = ?2",
                params![playlist_id, song_id, position as i64],
            )?;
        }
        Ok(())
    }

    pub fn playlist_ids_for_song(conn: &Connection, song_id: i64) -> Result<Vec<i64>, StorageError> {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT playlist_id FROM playlist_songs
             WHERE song_id = ?1 ORDER BY playlist_id ASC",
        )?;
        let ids = stmt
            .query_map(params![song_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    }

    pub fn touch(conn: &Connection, playlist_id: i64, now: i64) -> Result<(), StorageError> {
        conn.execute(
            "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now],
        )?;
        Ok(())
    }

    fn ensure_playlist_exists(conn: &Connection, playlist_id: i64) -> Result<(), StorageError> {
        if Self::get(conn, playlist_id)?.is_none() {
            return Err(StorageError::NotFound(format!("playlist {playlist_id}")));
        }
        Ok(())
    }

    pub fn contains_song(
        conn: &Connection,
        playlist_id: i64,
        song_id: i64,
    ) -> Result<bool, StorageError> {
        let exists: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM playlist_songs WHERE playlist_id = ?1 AND song_id = ?2)",
            params![playlist_id, song_id],
            |row| row.get(0),
        )?;
        Ok(exists != 0)
    }

    fn song_ids(conn: &Connection, playlist_id: i64) -> Result<Vec<i64>, StorageError> {
        let mut stmt = conn.prepare(
            "SELECT song_id FROM playlist_songs
             WHERE playlist_id = ?1 ORDER BY position ASC, song_id ASC",
        )?;
        let ids = stmt
            .query_map(params![playlist_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    }
}
