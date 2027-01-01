use rusqlite::{Connection, params};

use super::exported_setting_keys;
use super::schema::{
    BACKUP_FORMAT, BACKUP_VERSION, BackupData, BackupHistoryEntry, BackupPlaylist,
    BackupPlaylistSong, BackupSetting, BackupSong,
};
use crate::storage::{Database, StorageError, now_unix_seconds};

/// 读取用户数据组装备份结构（仅查询，不改变数据库）。
pub(super) fn build_backup(db: &Database) -> Result<BackupData, StorageError> {
    db.with_conn(|conn| build_backup_conn(conn).map_err(StorageError::from))
}

fn build_backup_conn(conn: &Connection) -> rusqlite::Result<BackupData> {
    let songs = {
        let mut stmt = conn.prepare(
            "SELECT id, bvid, cid, title, artist, cover, duration, extra_json, created_at, updated_at
             FROM songs ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BackupSong {
                id: r.get(0)?,
                bvid: r.get(1)?,
                cid: r.get(2)?,
                title: r.get(3)?,
                artist: r.get(4)?,
                cover: r.get(5)?,
                duration: r.get(6)?,
                extra_json: r.get(7)?,
                created_at: r.get(8)?,
                updated_at: r.get(9)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let playlists = {
        let mut stmt = conn.prepare(
            "SELECT id, name, description, created_at, updated_at, is_favorites
             FROM playlists ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            let is_favorites: i64 = r.get(5)?;
            Ok(BackupPlaylist {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
                is_favorites: is_favorites != 0,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let playlist_songs = {
        let mut stmt = conn.prepare(
            "SELECT playlist_id, song_id, position, added_at
             FROM playlist_songs ORDER BY playlist_id, position, song_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BackupPlaylistSong {
                playlist_id: r.get(0)?,
                song_id: r.get(1)?,
                position: r.get(2)?,
                added_at: r.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let playback_history = {
        let mut stmt = conn.prepare(
            "SELECT song_id, played_at, position_secs
             FROM playback_history ORDER BY played_at DESC, song_id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BackupHistoryEntry {
                song_id: r.get(0)?,
                played_at: r.get(1)?,
                position_secs: r.get(2)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let keys = exported_setting_keys();
    let settings = {
        let mut stmt = conn.prepare(
            "SELECT key, value, updated_at FROM settings
             WHERE key IN (?1, ?2, ?3, ?4, ?5, ?6) ORDER BY key",
        )?;
        let rows = stmt.query_map(
            params![keys[0], keys[1], keys[2], keys[3], keys[4], keys[5]],
            |r| {
                Ok(BackupSetting {
                    key: r.get(0)?,
                    value: r.get(1)?,
                    updated_at: r.get(2)?,
                })
            },
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    Ok(BackupData {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_VERSION,
        exported_at: now_unix_seconds(),
        songs,
        playlists,
        playlist_songs,
        playback_history,
        settings,
    })
}
