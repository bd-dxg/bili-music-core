use std::path::{Path, PathBuf};

use super::*;
use crate::storage::Database;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "bili-music-core-backup-test-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建测试目录");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn seed(db: &Database) {
    db.with_conn(|conn| -> Result<(), StorageError> {
        conn.execute(
            "INSERT INTO songs (id, bvid, cid, title, artist, cover, duration, extra_json, created_at, updated_at)
             VALUES (1, 'BVseed000001', 101, '歌一', '作者甲', '', 100, '{\"page\":1}', 10, 10),
                    (2, 'BVseed000002', 202, '歌二', '作者乙', '', 200, '{}', 11, 11)",
            [],
        )?;
        conn.execute(
            "INSERT INTO playlists (id, name, description, created_at, updated_at, is_favorites)
             VALUES (2, '睡前', '说明', 11, 11, 0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
             VALUES (1, 2, 0, 20), (2, 1, 0, 21), (2, 2, 1, 22)",
            [],
        )?;
        conn.execute(
            "INSERT INTO playback_history (song_id, played_at, position_secs) VALUES (2, 30, 12.5)",
            [],
        )?;
        conn.execute(
            "INSERT INTO settings (key, value, updated_at)
             VALUES ('volume', '0.3500', 10), ('play_mode', 'shuffle', 10),
                    ('cache_enabled', '1', 10), ('playback_queue_ids', '[1,2]', 10),
                    ('playback_current_index', '0', 10), ('playback_position_secs', '5.0', 10)",
            [],
        )?;
        conn.execute(
            "INSERT INTO audio_cache (bvid, cid, status, size, error, updated_at)
             VALUES ('BVseed000001', 101, 'ready', 100, '', 10)",
            [],
        )?;
        Ok(())
    })
    .unwrap();
}

fn count(db: &Database, sql: &str) -> i64 {
    db.with_conn(|conn| -> Result<i64, StorageError> { Ok(conn.query_row(sql, [], |r| r.get(0))?) })
        .unwrap()
}

fn setting(db: &Database, key: &str) -> Option<String> {
    db.with_conn(|conn| -> Result<Option<String>, StorageError> {
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(rusqlite::params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    })
    .unwrap()
}

#[test]
fn export_excludes_cache_and_session_settings() {
    let dir = TempDir::new("export-scope");
    let db = Database::open(dir.path("library.db")).unwrap();
    seed(&db);
    let export = dir.path("backup.json");
    let summary = export_to_file(&db, &export).unwrap();
    assert_eq!(
        summary,
        ExportSummary {
            songs: 2,
            playlists: 2,
            history: 1
        }
    );
    let json = std::fs::read_to_string(&export).unwrap();
    assert!(!json.contains("cache_enabled"));
    assert!(!json.contains("playback_queue_ids"));
    assert!(!json.contains("audio_cache"));
    let data = parse_backup(&json).unwrap();
    assert_eq!(data.settings.len(), 2);
    assert_eq!(data.playlist_songs.len(), 3);
    assert_eq!(data.songs[0].extra_json, "{\"page\":1}");
}

#[test]
fn import_restores_user_data_clears_cache_and_writes_pre_import_backup() {
    let dir = TempDir::new("roundtrip");
    let db = Database::open(dir.path("library.db")).unwrap();
    seed(&db);
    let export = dir.path("backup.json");
    export_to_file(&db, &export).unwrap();

    // 改坏当前数据，模拟用户误操作后的覆盖导入。
    db.with_conn(|conn| -> Result<(), StorageError> {
        conn.execute("DELETE FROM songs", [])?;
        conn.execute(
            "INSERT INTO songs (id, bvid, cid, title, created_at, updated_at)
             VALUES (99, 'BVold0000099', 999, '旧数据', 1, 1)",
            [],
        )?;
        conn.execute("UPDATE settings SET value = '0.9000' WHERE key = 'volume'", [])?;
        conn.execute(
            "INSERT INTO audio_cache (bvid, cid, status, size, error, updated_at)
             VALUES ('BVold0000099', 999, 'ready', 1, '', 1)",
            [],
        )?;
        Ok(())
    })
    .unwrap();

    // 手工向备份里塞旧会话键：导入时不应被写回。
    let mut crafted = parse_backup(&std::fs::read_to_string(&export).unwrap()).unwrap();
    crafted.settings.push(BackupSetting {
        key: "playback_queue_ids".to_string(),
        value: "[1,2]".to_string(),
        updated_at: 1,
    });
    std::fs::write(&export, serde_json::to_string(&crafted).unwrap()).unwrap();

    let summary = import_from_file(&db, &export).unwrap();
    assert_eq!(summary.songs, 2);
    assert_eq!(summary.playlists, 2);
    assert_eq!(summary.history, 1);
    let backup_path = summary.backup_path.expect("应生成导入前备份");
    let backup_json = std::fs::read_to_string(&backup_path).unwrap();
    let backup = parse_backup(&backup_json).unwrap();
    assert_eq!(backup.songs.len(), 1);
    assert_eq!(backup.songs[0].title, "旧数据");

    assert_eq!(count(&db, "SELECT COUNT(*) FROM songs"), 2);
    assert_eq!(setting(&db, "volume").as_deref(), Some("0.3500"));
    assert_eq!(setting(&db, "play_mode").as_deref(), Some("shuffle"));
    assert_eq!(setting(&db, "cache_enabled").as_deref(), Some("1"));
    assert_eq!(setting(&db, "playback_queue_ids"), None);
    assert_eq!(setting(&db, "playback_current_index"), None);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM audio_cache"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM playlist_songs"), 3);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM playback_history"), 1);
}

#[test]
fn parse_backup_rejects_wrong_format_version_and_missing_favorites() {
    let dir = TempDir::new("parse");
    let db = Database::open(dir.path("library.db")).unwrap();
    seed(&db);
    let export = dir.path("backup.json");
    export_to_file(&db, &export).unwrap();
    let json = std::fs::read_to_string(&export).unwrap();

    let mut wrong_version: serde_json::Value = serde_json::from_str(&json).unwrap();
    wrong_version["version"] = serde_json::json!(99);
    let err = parse_backup(&wrong_version.to_string()).unwrap_err();
    assert!(err.to_string().contains("不支持的备份文件版本"));

    let mut wrong_format: serde_json::Value = serde_json::from_str(&json).unwrap();
    wrong_format["format"] = serde_json::json!("other-app");
    let err = parse_backup(&wrong_format.to_string()).unwrap_err();
    assert!(err.to_string().contains("不是 bili-music-core 导出的数据文件"));

    let mut no_favorites = parse_backup(&json).unwrap();
    no_favorites.playlists.retain(|p| !p.is_favorites);
    let err = parse_backup(&serde_json::to_string(&no_favorites).unwrap()).unwrap_err();
    assert!(err.to_string().contains("缺少系统歌单"));

    let err = parse_backup("{not json").unwrap_err();
    assert!(err.to_string().contains("格式不正确"));
}

#[test]
fn failed_import_rolls_back_original_data() {
    let dir = TempDir::new("rollback");
    let db = Database::open(dir.path("library.db")).unwrap();
    seed(&db);
    let export = dir.path("backup.json");
    export_to_file(&db, &export).unwrap();
    let json = std::fs::read_to_string(&export).unwrap();
    let mut broken = parse_backup(&json).unwrap();
    broken.playlist_songs.push(BackupPlaylistSong {
        playlist_id: 1,
        song_id: 9999,
        position: 9,
        added_at: 1,
    });
    let broken_path = dir.path("broken.json");
    std::fs::write(&broken_path, serde_json::to_string(&broken).unwrap()).unwrap();

    let err = import_from_file(&db, &broken_path).unwrap_err();
    assert!(err.to_string().contains("备份文件内容无效"));
    assert_eq!(count(&db, "SELECT COUNT(*) FROM songs"), 2);
    assert_eq!(setting(&db, "volume").as_deref(), Some("0.3500"));
    assert_eq!(count(&db, "SELECT COUNT(*) FROM playlist_songs"), 3);
    let _ = Path::new(&broken_path);
}
