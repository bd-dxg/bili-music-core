mod phase2_common;

use bili_music_core::music::MusicService;
use bili_music_core::music::models::NewSong;
use bili_music_core::storage::database::expected_schema_version;
use bili_music_core::storage::migrations::{Migration, apply_migrations_with};
use bili_music_core::storage::repositories::SongRepository;
use bili_music_core::storage::{Database, StorageError};
use phase2_common::TempDir;
use rusqlite::Connection;

#[test]
fn open_creates_parent_migrates_and_is_idempotent() {
    let temp = TempDir::new("open");
    let db_path = temp.path().join("nested").join("library.db");

    let db = Database::open(&db_path).unwrap();
    assert!(db_path.exists());
    assert_eq!(db.schema_version(), expected_schema_version());
    assert_eq!(db.path(), Some(db_path.as_path()));

    let (foreign_keys, journal_mode, fts5): (i64, String, i64) = db
        .with_conn(|conn| -> Result<(i64, String, i64), StorageError> {
            let fk = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
            let jm = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
            let fts = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'songs_fts')",
                [],
                |r| r.get(0),
            )?;
            Ok((fk, jm, fts))
        })
        .unwrap();
    assert_eq!(foreign_keys, 1);
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    assert_eq!(fts5, 1);

    let service = MusicService::open(&db_path).unwrap();
    let song = service
        .library()
        .add_song(NewSong::new("BV1open000001", 1, "持久化歌曲"))
        .unwrap();
    assert!(song.id > 0);

    drop(service);
    drop(db);

    // 重复初始化：已有数据库不被覆盖，数据仍在。
    let reopened = MusicService::open(&db_path).unwrap();
    assert_eq!(reopened.db().schema_version(), expected_schema_version());
    assert_eq!(reopened.library().song_count().unwrap(), 1);
    let loaded = reopened.library().get_song(song.id).unwrap();
    assert_eq!(loaded.title, "持久化歌曲");

    drop(reopened);
    let db_again = Database::open(&db_path).unwrap();
    assert_eq!(db_again.schema_version(), expected_schema_version());
    let count = db_again.with_conn(SongRepository::count).unwrap();
    assert_eq!(count, 1);
}

#[test]
fn migration_upgrade_from_old_version_preserves_data() {
    let temp = TempDir::new("upgrade");
    let db_path = temp.path().join("library.db");

    {
        let service = MusicService::open(&db_path).unwrap();
        service
            .library()
            .add_song(NewSong::new("BV1upgrade001", 1, "旧版本歌曲"))
            .unwrap();
    }

    let mut conn = Connection::open(&db_path).unwrap();
    let next_version = expected_schema_version() + 1;
    let next = Migration {
        version: next_version,
        name: "add_song_rating",
        sql: "ALTER TABLE songs ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;
              CREATE INDEX idx_songs_rating ON songs(rating);",
    };
    let version = apply_migrations_with(&mut conn, &[next]).unwrap();
    assert_eq!(version, next_version);

    let title: String = conn
        .query_row(
            "SELECT title FROM songs WHERE bvid = 'BV1upgrade001'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(title, "旧版本歌曲");
    let rating: i64 = conn
        .query_row(
            "SELECT rating FROM songs WHERE bvid = 'BV1upgrade001'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rating, 0);
    let applied: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version <= ?1",
            [next_version],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(applied, i64::from(next_version));
}

#[test]
fn failed_migration_in_file_database_rolls_back() {
    let temp = TempDir::new("rollback");
    let db_path = temp.path().join("library.db");
    {
        let _service = MusicService::open(&db_path).unwrap();
    }

    let mut conn = Connection::open(&db_path).unwrap();
    let next_version = expected_schema_version() + 1;
    let broken = Migration {
        version: next_version,
        name: "broken",
        sql: "CREATE TABLE half_done(id INTEGER PRIMARY KEY);
              INSERT INTO table_that_does_not_exist VALUES (1);",
    };
    let err = apply_migrations_with(&mut conn, &[broken]).unwrap_err();
    assert!(matches!(err, StorageError::Migration { version, .. } if version == next_version));

    let half_done: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'half_done'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(half_done, 0);
    let max_version: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(max_version, i64::from(expected_schema_version()));
}

#[test]
fn database_transaction_rolls_back_on_error() {
    let db = Database::open_in_memory().unwrap();
    let result: Result<(), StorageError> = db.transaction(|tx| {
        let new = NewSong::new("BV1rollback01", 1, "将被回滚");
        SongRepository::insert(tx, &new, 1)?;
        Err(StorageError::InvalidInput("强制失败".to_string()))
    });
    assert!(result.is_err());
    let count = db.with_conn(SongRepository::count).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn rejects_database_from_newer_app_version() {
    let temp = TempDir::new("future");
    let db_path = temp.path().join("library.db");
    {
        let _db = Database::open(&db_path).unwrap();
    }
    let mut conn = Connection::open(&db_path).unwrap();
    let future = Migration {
        version: expected_schema_version() + 1,
        name: "future_schema",
        sql: "CREATE TABLE future_table(id INTEGER);",
    };
    apply_migrations_with(&mut conn, &[future]).unwrap();
    drop(conn);

    match Database::open(&db_path) {
        Ok(_) => panic!("应拒绝高于当前程序支持版本的数据库"),
        Err(err) => assert!(matches!(err, StorageError::InvalidInput(_))),
    }
}

#[test]
fn foreign_keys_are_enforced() {
    let db = Database::open_in_memory().unwrap();
    let err = db
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute(
                "INSERT INTO favorites (song_id, created_at) VALUES (9999, 1)",
                [],
            )?;
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(err, StorageError::Sqlite(_)));

    let err = db
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute(
                "INSERT INTO playlist_songs (playlist_id, song_id, position, added_at)
                 VALUES (9999, 9999, 0, 1)",
                [],
            )?;
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(err, StorageError::Sqlite(_)));
}
