use rusqlite::params;

use super::schema::BackupData;
use super::{BackupError, ImportSummary, cleared_setting_keys, exported_setting_keys};
use crate::storage::Database;

fn invalid(err: rusqlite::Error) -> BackupError {
    BackupError::Invalid(format!("备份文件内容无效：{err}"))
}

/// 在单个事务中清空并写入备份数据；任何一条校验失败都会回滚，原有数据保持不变。
pub(super) fn import_backup(
    db: &Database,
    data: &BackupData,
) -> Result<ImportSummary, BackupError> {
    db.transaction(|tx| -> Result<ImportSummary, BackupError> {
        // 删除歌曲会级联清空歌单歌曲与播放历史，并触发全文索引同步删除。
        tx.execute("DELETE FROM songs", []).map_err(invalid)?;
        tx.execute("DELETE FROM playlists", []).map_err(invalid)?;
        tx.execute("DELETE FROM audio_cache", []).map_err(invalid)?;
        clear_settings(tx)?;
        tx.execute(
            "DELETE FROM sqlite_sequence WHERE name IN ('songs', 'playlists')",
            [],
        )
        .map_err(invalid)?;

        insert_songs(tx, data)?;
        insert_playlists(tx, data)?;
        insert_playlist_songs(tx, data)?;
        insert_history(tx, data)?;
        insert_settings(tx, data)?;
        Ok(ImportSummary {
            songs: data.songs.len(),
            playlists: data.playlists.len(),
            history: data.playback_history.len(),
            backup_path: None,
        })
    })
}

fn clear_settings(tx: &rusqlite::Transaction<'_>) -> Result<(), BackupError> {
    let keys = cleared_setting_keys();
    tx.execute(
        "DELETE FROM settings WHERE key IN (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            keys[0], keys[1], keys[2], keys[3], keys[4], keys[5], keys[6], keys[7], keys[8],
        ],
    )
    .map_err(invalid)?;
    Ok(())
}

fn insert_songs(tx: &rusqlite::Transaction<'_>, data: &BackupData) -> Result<(), BackupError> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO songs
             (id, bvid, cid, title, artist, cover, duration, extra_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .map_err(invalid)?;
    for song in &data.songs {
        stmt.execute(params![
            song.id,
            song.bvid,
            song.cid,
            song.title,
            song.artist,
            song.cover,
            song.duration,
            song.extra_json,
            song.created_at,
            song.updated_at,
        ])
        .map_err(invalid)?;
    }
    Ok(())
}

fn insert_playlists(tx: &rusqlite::Transaction<'_>, data: &BackupData) -> Result<(), BackupError> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO playlists (id, name, description, created_at, updated_at, is_favorites)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .map_err(invalid)?;
    for playlist in &data.playlists {
        stmt.execute(params![
            playlist.id,
            playlist.name,
            playlist.description,
            playlist.created_at,
            playlist.updated_at,
            i64::from(playlist.is_favorites),
        ])
        .map_err(invalid)?;
    }
    Ok(())
}

fn insert_playlist_songs(
    tx: &rusqlite::Transaction<'_>,
    data: &BackupData,
) -> Result<(), BackupError> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(invalid)?;
    for item in &data.playlist_songs {
        stmt.execute(params![
            item.playlist_id,
            item.song_id,
            item.position,
            item.added_at,
        ])
        .map_err(invalid)?;
    }
    Ok(())
}

fn insert_history(tx: &rusqlite::Transaction<'_>, data: &BackupData) -> Result<(), BackupError> {
    let mut stmt = tx
        .prepare("INSERT INTO playback_history (song_id, played_at, position_secs) VALUES (?1, ?2, ?3)")
        .map_err(invalid)?;
    for entry in &data.playback_history {
        stmt.execute(params![entry.song_id, entry.played_at, entry.position_secs])
            .map_err(invalid)?;
    }
    Ok(())
}

fn insert_settings(tx: &rusqlite::Transaction<'_>, data: &BackupData) -> Result<(), BackupError> {
    // 只接受导出白名单内的设置键，避免旧会话键或缓存键通过备份文件写回。
    let allowed = exported_setting_keys();
    let mut stmt = tx
        .prepare("INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)")
        .map_err(invalid)?;
    for setting in &data.settings {
        if !allowed.contains(&setting.key.as_str()) {
            continue;
        }
        stmt.execute(params![setting.key, setting.value, setting.updated_at])
            .map_err(invalid)?;
    }
    Ok(())
}
