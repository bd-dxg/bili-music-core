use crate::cache::metadata;
use crate::cache::types::CacheKey;
use crate::storage::{Database, StorageError, now_unix_seconds};

use super::tests::{TempCacheDir, key};

#[test]
fn migration_v2_creates_cache_and_settings_tables() {
    let db = Database::open_in_memory().unwrap();
    assert_eq!(db.schema_version(), crate::storage::migrations::latest_version());
    for table in ["audio_cache", "settings"] {
        let exists: i64 = db
            .with_conn(|conn| -> Result<i64, StorageError> {
                Ok(conn.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(exists, 1, "缺少表 {table}");
    }
    let now = now_unix_seconds();
    db.with_conn(|conn| -> Result<(), StorageError> {
        metadata::set_setting(conn, "cache_enabled", "1", now).map_err(StorageError::from)
    })
    .unwrap();
    let value = db
        .with_conn(|conn| -> Result<Option<String>, StorageError> {
            metadata::get_setting(conn, "cache_enabled").map_err(StorageError::from)
        })
        .unwrap();
    assert_eq!(value.as_deref(), Some("1"));
}

#[test]
fn store_rejects_unsafe_keys_and_uses_opaque_file_names() {
    let dir = TempCacheDir::new("store");
    let store = dir.store();
    assert!(store.final_path(&CacheKey::new("../evil", 1)).is_err());
    assert!(store.final_path(&CacheKey::new("BVok", 0)).is_err());
    let valid = key("Store00001");
    let final_path = store.final_path(&valid).unwrap();
    let part_path = store.part_path(&valid).unwrap();
    let name = final_path.file_name().unwrap().to_str().unwrap();
    assert!(name.ends_with(".m4s"));
    let stem = name.trim_end_matches(".m4s");
    assert_eq!(stem.len(), 32);
    assert!(stem.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!name.contains("Store"));
    assert!(part_path.ends_with(format!("{}.part", &name[..32])));

    std::fs::write(&final_path, b"data").unwrap();
    std::fs::write(dir.path().join("keep.txt"), b"keep").unwrap();
    store.clear().unwrap();
    assert!(!final_path.exists());
    assert!(dir.path().join("keep.txt").exists());
}
