mod phase2_common;

use std::time::Instant;

use bili_music_core::music::models::{NewSong, PageRequest, SongSort};
use bili_music_core::music::MusicService;
use bili_music_core::storage::repositories::SongRepository;
use bili_music_core::storage::{Database, StorageError};
use phase2_common::TempDir;
use rusqlite::params;

fn query_plan(
    db: &Database,
    sql: &str,
    param: Option<&str>,
) -> Vec<String> {
    db.with_conn(|conn| -> Result<Vec<String>, StorageError> {
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
        if let Some(param) = param {
            let rows = stmt
                .query_map(params![param], |row| row.get::<_, String>(3))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        } else {
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(3))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        }
    })
    .unwrap()
}

#[test]
fn bulk_insert_search_and_sort_performance() {
    const TOTAL: i64 = 5000;
    let temp = TempDir::new("perf");
    let db_path = temp.path().join("performance.db");

    let insert_started = Instant::now();
    {
        let db = Database::open(&db_path).unwrap();
        db.transaction(|tx| -> Result<(), StorageError> {
            for i in 0..TOTAL {
                let bvid = format!("BV1perf{i:06}");
                let mut new = NewSong::new(&bvid, i + 1, format!("歌曲 {i:05}"));
                new.artist = format!("UP 主 {}", i % 100);
                new.duration = 180 + (i % 120);
                SongRepository::insert(tx, &new, 1_700_000_000 + i)?;
            }
            Ok(())
        })
        .unwrap();
        let count = db.with_conn(SongRepository::count).unwrap();
        assert_eq!(count, TOTAL as u64);
    }
    let insert_ms = insert_started.elapsed().as_millis();
    eprintln!("[perf] 5000 songs bulk insert in one transaction: {insert_ms} ms");

    let service = MusicService::open(&db_path).unwrap();
    let lib = service.library();

    let started = Instant::now();
    let newest = lib
        .list_songs(None, SongSort::CreatedAtDesc, PageRequest::new(50, 100))
        .unwrap();
    let newest_ms = started.elapsed().as_millis();
    assert_eq!(newest.total, TOTAL as u64);
    assert_eq!(newest.items.len(), 50);
    assert_eq!(newest.items[0].title, "歌曲 04899");

    let started = Instant::now();
    let by_title = lib
        .list_songs(None, SongSort::TitleAsc, PageRequest::new(50, 0))
        .unwrap();
    let title_ms = started.elapsed().as_millis();
    assert_eq!(by_title.total, TOTAL as u64);
    assert_eq!(by_title.items.len(), 50);

    let started = Instant::now();
    let fts = lib
        .list_songs(
            Some("歌曲 0499"),
            SongSort::CreatedAtDesc,
            PageRequest::new(50, 0),
        )
        .unwrap();
    let fts_ms = started.elapsed().as_millis();
    assert_eq!(fts.total, 10);

    let started = Instant::now();
    let short = lib
        .list_songs(Some("歌曲"), SongSort::CreatedAtDesc, PageRequest::new(50, 0))
        .unwrap();
    let like_ms = started.elapsed().as_millis();
    assert_eq!(short.total, TOTAL as u64);

    eprintln!(
        "[perf] list_created_desc={newest_ms} ms, list_title_asc={title_ms} ms, \
         fts_search={fts_ms} ms, short_like_search={like_ms} ms"
    );

    let plan_created = query_plan(
        service.db(),
        "SELECT * FROM songs s ORDER BY s.created_at DESC, s.id DESC LIMIT 50 OFFSET 100",
        None,
    );
    let plan_title = query_plan(
        service.db(),
        "SELECT * FROM songs s ORDER BY s.title COLLATE NOCASE ASC, s.id ASC LIMIT 50 OFFSET 0",
        None,
    );
    let plan_fts = query_plan(
        service.db(),
        "SELECT s.* FROM songs_fts JOIN songs s ON s.id = songs_fts.rowid
         WHERE songs_fts MATCH ?1 ORDER BY s.created_at DESC, s.id DESC LIMIT 50 OFFSET 0",
        Some("\"歌曲 0499\""),
    );
    let plan_like = query_plan(
        service.db(),
        "SELECT s.* FROM songs s WHERE s.title LIKE ?1 ESCAPE '\\'
         OR s.artist LIKE ?1 ESCAPE '\\' OR s.bvid LIKE ?1 ESCAPE '\\'
         ORDER BY s.created_at DESC, s.id DESC LIMIT 50 OFFSET 0",
        Some("%歌曲%"),
    );
    eprintln!("[perf] plan_created_desc={plan_created:?}");
    eprintln!("[perf] plan_title_asc={plan_title:?}");
    eprintln!("[perf] plan_fts={plan_fts:?}");
    eprintln!("[perf] plan_short_like={plan_like:?}");

    assert!(
        plan_created
            .iter()
            .any(|line| line.contains("idx_songs_created_at")),
        "created_at 排序应使用索引: {plan_created:?}"
    );
    assert!(
        plan_title
            .iter()
            .any(|line| line.contains("idx_songs_title_nocase")),
        "title 排序应使用索引: {plan_title:?}"
    );
    assert!(
        plan_fts.iter().any(|line| line.contains("songs_fts")),
        "长关键词应使用 FTS5 索引: {plan_fts:?}"
    );

    service
        .db()
        .with_conn(|conn| -> Result<(), StorageError> {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            Ok(())
        })
        .unwrap();
    let db_size = std::fs::metadata(&db_path).unwrap().len();
    eprintln!("[perf] database file size after 5000 songs: {db_size} bytes");

    // 宽松门槛用于捕捉性能退化，不依赖具体机器绝对速度。
    assert!(insert_ms < 30_000, "批量插入过慢: {insert_ms} ms");
    assert!(newest_ms < 5_000, "列表分页过慢: {newest_ms} ms");
    assert!(title_ms < 5_000, "标题排序过慢: {title_ms} ms");
    assert!(fts_ms < 5_000, "FTS 搜索过慢: {fts_ms} ms");
    assert!(like_ms < 5_000, "短关键词搜索过慢: {like_ms} ms");
}
