use rusqlite::Connection;

use crate::storage::{StorageError, now_unix_seconds};

#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i32,
    pub name: &'static str,
    pub sql: &'static str,
}

const INITIAL_SCHEMA_SQL: &str = r#"
CREATE TABLE songs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bvid TEXT NOT NULL CHECK (length(trim(bvid)) > 0),
    cid INTEGER NOT NULL CHECK (cid > 0),
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    artist TEXT NOT NULL DEFAULT '',
    cover TEXT NOT NULL DEFAULT '',
    duration INTEGER NOT NULL DEFAULT 0 CHECK (duration >= 0),
    extra_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (bvid, cid)
);

CREATE INDEX idx_songs_created_at ON songs(created_at);
CREATE INDEX idx_songs_title_nocase ON songs(title COLLATE NOCASE);

CREATE TABLE favorites (
    song_id INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_favorites_created_at ON favorites(created_at DESC);

CREATE TABLE playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    description TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX idx_playlists_updated_at ON playlists(updated_at DESC);

CREATE TABLE playlist_songs (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    added_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, song_id)
);

CREATE INDEX idx_playlist_songs_position ON playlist_songs(playlist_id, position);

CREATE VIRTUAL TABLE songs_fts USING fts5(
    title,
    artist,
    bvid,
    content='songs',
    content_rowid='id',
    tokenize='trigram'
);

CREATE TRIGGER songs_fts_insert AFTER INSERT ON songs BEGIN
    INSERT INTO songs_fts(rowid, title, artist, bvid)
    VALUES (new.id, new.title, new.artist, new.bvid);
END;

CREATE TRIGGER songs_fts_delete AFTER DELETE ON songs BEGIN
    INSERT INTO songs_fts(songs_fts, rowid, title, artist, bvid)
    VALUES ('delete', old.id, old.title, old.artist, old.bvid);
END;

CREATE TRIGGER songs_fts_update AFTER UPDATE OF title, artist, bvid ON songs BEGIN
    INSERT INTO songs_fts(songs_fts, rowid, title, artist, bvid)
    VALUES ('delete', old.id, old.title, old.artist, old.bvid);
    INSERT INTO songs_fts(rowid, title, artist, bvid)
    VALUES (new.id, new.title, new.artist, new.bvid);
END;
"#;

const AUDIO_CACHE_SQL: &str = r#"
CREATE TABLE audio_cache (
    bvid TEXT NOT NULL CHECK (length(trim(bvid)) > 0),
    cid INTEGER NOT NULL CHECK (cid > 0),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'caching', 'ready', 'failed')),
    size INTEGER NOT NULL DEFAULT 0 CHECK (size >= 0),
    error TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL,
    last_played_at INTEGER,
    PRIMARY KEY (bvid, cid)
);

CREATE INDEX idx_audio_cache_last_played ON audio_cache(last_played_at);
CREATE INDEX idx_audio_cache_status ON audio_cache(status);

CREATE TABLE settings (
    key TEXT PRIMARY KEY CHECK (length(trim(key)) > 0),
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

const PLAYBACK_HISTORY_SQL: &str = r#"
CREATE TABLE playback_history (
    song_id INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL,
    position_secs REAL NOT NULL DEFAULT 0 CHECK (position_secs >= 0)
);

CREATE INDEX idx_playback_history_played_at ON playback_history(played_at DESC);
"#;

const FAVORITES_PLAYLIST_SQL: &str = r#"
ALTER TABLE playlists ADD COLUMN is_favorites INTEGER NOT NULL DEFAULT 0 CHECK (is_favorites IN (0, 1));

CREATE UNIQUE INDEX idx_playlists_favorites ON playlists(is_favorites) WHERE is_favorites = 1;

INSERT INTO playlists (name, description, created_at, updated_at, is_favorites)
VALUES (
    '我喜欢的',
    '',
    CAST(strftime('%s', 'now') AS INTEGER),
    CAST(strftime('%s', 'now') AS INTEGER),
    1
);

INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
SELECT
    (SELECT id FROM playlists WHERE is_favorites = 1),
    song_id,
    position,
    created_at
FROM (
    SELECT
        f.song_id,
        f.created_at,
        ROW_NUMBER() OVER (ORDER BY f.created_at DESC, f.song_id DESC) - 1 AS position
    FROM favorites f
);

DROP TABLE favorites;
"#;

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_schema",
        sql: INITIAL_SCHEMA_SQL,
    },
    Migration {
        version: 2,
        name: "audio_cache_and_settings",
        sql: AUDIO_CACHE_SQL,
    },
    Migration {
        version: 3,
        name: "playback_history",
        sql: PLAYBACK_HISTORY_SQL,
    },
    Migration {
        version: 4,
        name: "favorites_playlist",
        sql: FAVORITES_PLAYLIST_SQL,
    },
];

pub fn latest_version() -> i32 {
    MIGRATIONS.iter().map(|m| m.version).max().unwrap_or(0)
}

/// 按版本顺序应用尚未执行的迁移；每个迁移在独立事务中执行，失败时回滚该迁移。
pub fn apply_migrations(conn: &mut Connection) -> Result<i32, StorageError> {
    apply_migrations_with(conn, MIGRATIONS)
}

pub fn apply_migrations_with(
    conn: &mut Connection,
    migrations: &[Migration],
) -> Result<i32, StorageError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let mut current: i32 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    let mut ordered: Vec<&Migration> = migrations.iter().collect();
    ordered.sort_by_key(|m| m.version);
    for migration in ordered {
        if migration.version <= current {
            continue;
        }
        if migration.version != current + 1 {
            return Err(StorageError::Migration {
                version: migration.version,
                message: format!(
                    "迁移版本不连续：当前 v{current}，下一迁移为 v{}",
                    migration.version
                ),
            });
        }

        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)
            .map_err(|e| StorageError::Migration {
                version: migration.version,
                message: e.to_string(),
            })?;
        tx.execute(
            "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![migration.version, now_unix_seconds()],
        )
        .map_err(|e| StorageError::Migration {
            version: migration.version,
            message: e.to_string(),
        })?;
        tx.commit().map_err(|e| StorageError::Migration {
            version: migration.version,
            message: e.to_string(),
        })?;
        current = migration.version;
    }

    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_is_idempotent_and_records_versions() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(apply_migrations(&mut conn).unwrap(), latest_version());
        assert_eq!(apply_migrations(&mut conn).unwrap(), latest_version());

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, i64::from(latest_version()));
    }

    #[test]
    fn failed_migration_rolls_back_and_reports_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply_migrations(&mut conn).unwrap();

        let next = latest_version() + 1;
        let broken = Migration {
            version: next,
            name: "broken",
            sql: "CREATE TABLE should_rollback(id INTEGER); INSERT INTO no_such_table VALUES (1);",
        };
        let err = apply_migrations_with(&mut conn, &[broken]).unwrap_err();
        match err {
            StorageError::Migration { version, .. } => assert_eq!(version, next),
            other => panic!("unexpected error: {other}"),
        }

        let table_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='should_rollback'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(table_exists, 0);
        let max_version: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(max_version, latest_version());
    }

    #[test]
    fn non_contiguous_migration_is_rejected() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply_migrations(&mut conn).unwrap();

        let gap = latest_version() + 2;
        let skipped = Migration {
            version: gap,
            name: "gap",
            sql: "SELECT 1;",
        };
        let err = apply_migrations_with(&mut conn, &[skipped]).unwrap_err();
        assert!(matches!(err, StorageError::Migration { version, .. } if version == gap));
    }

    #[test]
    fn favorites_migrate_into_system_playlist_in_time_desc_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply_migrations_with(&mut conn, &MIGRATIONS[..3]).unwrap();
        conn.execute_batch(
            "INSERT INTO songs (bvid, cid, title, created_at, updated_at) VALUES ('BVmig00001', 1, '一', 1, 1);
             INSERT INTO songs (bvid, cid, title, created_at, updated_at) VALUES ('BVmig00002', 2, '二', 1, 1);
             INSERT INTO songs (bvid, cid, title, created_at, updated_at) VALUES ('BVmig00003', 3, '三', 1, 1);
             INSERT INTO favorites (song_id, created_at) VALUES (1, 100);
             INSERT INTO favorites (song_id, created_at) VALUES (2, 300);
             INSERT INTO favorites (song_id, created_at) VALUES (3, 200);",
        )
        .unwrap();

        apply_migrations(&mut conn).unwrap();

        let (id, name): (i64, String) = conn
            .query_row(
                "SELECT id, name FROM playlists WHERE is_favorites = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(name, "我喜欢的");
        let mut stmt = conn
            .prepare(
                "SELECT song_id, position FROM playlist_songs
                 WHERE playlist_id = ?1 ORDER BY position ASC",
            )
            .unwrap();
        let rows: Vec<(i64, i64)> = stmt
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(rows, vec![(2, 0), (3, 1), (1, 2)]);
        let favorites_table_existed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='favorites'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(favorites_table_existed, 0);
    }
}
