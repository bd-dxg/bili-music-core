use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::cache::types::{CacheEntry, CacheEntryStatus, CacheKey};

const CACHE_COLUMNS: &str = "bvid, cid, status, size, error, updated_at, last_played_at";

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<CacheEntry> {
    let status_text: String = row.get(2)?;
    let status = CacheEntryStatus::parse(&status_text).unwrap_or(CacheEntryStatus::Failed);
    Ok(CacheEntry {
        key: CacheKey::new(row.get::<_, String>(0)?, row.get(1)?),
        status,
        size: row.get(3)?,
        error: row.get(4)?,
        updated_at: row.get(5)?,
        last_played_at: row.get(6)?,
    })
}

pub fn get_entry(conn: &Connection, key: &CacheKey) -> rusqlite::Result<Option<CacheEntry>> {
    conn.query_row(
        &format!("SELECT {CACHE_COLUMNS} FROM audio_cache WHERE bvid = ?1 AND cid = ?2"),
        params![key.bvid, key.cid],
        row_to_entry,
    )
    .optional()
}

pub fn list_entries(conn: &Connection) -> rusqlite::Result<Vec<CacheEntry>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CACHE_COLUMNS} FROM audio_cache ORDER BY updated_at DESC"
    ))?;
    let rows = stmt.query_map([], row_to_entry)?;
    rows.collect()
}

/// 写入/更新缓存状态；`size` 为 `None` 时保留原大小。
pub fn set_status(
    conn: &Connection,
    key: &CacheKey,
    status: CacheEntryStatus,
    size: Option<i64>,
    error: &str,
    now: i64,
) -> rusqlite::Result<()> {
    let size = size.map(|v| v.max(0));
    conn.execute(
        "INSERT INTO audio_cache (bvid, cid, status, size, error, updated_at, last_played_at)
         VALUES (?1, ?2, ?3, COALESCE(?4, 0), ?5, ?6, NULL)
         ON CONFLICT(bvid, cid) DO UPDATE SET
            status = excluded.status,
            size = COALESCE(?4, audio_cache.size),
            error = excluded.error,
            updated_at = excluded.updated_at",
        params![key.bvid, key.cid, status.as_str(), size, error, now],
    )?;
    Ok(())
}

pub fn touch_played(conn: &Connection, key: &CacheKey, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE audio_cache SET last_played_at = ?3 WHERE bvid = ?1 AND cid = ?2",
        params![key.bvid, key.cid, now],
    )?;
    Ok(())
}

pub fn delete_entry(conn: &Connection, key: &CacheKey) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM audio_cache WHERE bvid = ?1 AND cid = ?2",
        params![key.bvid, key.cid],
    )?;
    Ok(())
}

pub fn clear_entries(conn: &Connection) -> rusqlite::Result<Vec<CacheKey>> {
    let keys: Vec<CacheKey> = {
        let mut stmt = conn.prepare("SELECT bvid, cid FROM audio_cache")?;
        let rows = stmt.query_map([], |row| {
            Ok(CacheKey::new(row.get::<_, String>(0)?, row.get(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    conn.execute("DELETE FROM audio_cache", [])?;
    Ok(keys)
}

/// 全部缓存条目占用字节数（含进行中的 partial 大小）。
pub fn total_size(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COALESCE(SUM(size), 0) FROM audio_cache",
        [],
        |row| row.get(0),
    )
}

pub fn count_status(conn: &Connection, status: CacheEntryStatus) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM audio_cache WHERE status = ?1",
        params![status.as_str()],
        |row| row.get(0),
    )
}

pub fn failed_keys(conn: &Connection) -> rusqlite::Result<Vec<CacheKey>> {
    let mut stmt = conn.prepare(
        "SELECT bvid, cid FROM audio_cache WHERE status = 'failed' ORDER BY updated_at ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CacheKey::new(row.get::<_, String>(0)?, row.get(1)?))
    })?;
    rows.collect()
}

/// LRU 清理候选：已缓存条目按最久未播放优先（从未播放排最前）。
pub fn eviction_candidates(
    conn: &Connection,
    exclude: &CacheKey,
) -> rusqlite::Result<Vec<(CacheKey, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT bvid, cid, size FROM audio_cache
         WHERE status = 'ready' AND NOT (bvid = ?1 AND cid = ?2)
         ORDER BY COALESCE(last_played_at, 0) ASC, updated_at ASC",
    )?;
    let rows = stmt.query_map(params![exclude.bvid, exclude.cid], |row| {
        Ok((
            CacheKey::new(row.get::<_, String>(0)?, row.get(1)?),
            row.get(2)?,
        ))
    })?;
    rows.collect()
}

pub fn song_key(conn: &Connection, song_id: i64) -> rusqlite::Result<Option<CacheKey>> {
    conn.query_row(
        "SELECT bvid, cid FROM songs WHERE id = ?1",
        params![song_id],
        |row| Ok(CacheKey::new(row.get::<_, String>(0)?, row.get(1)?)),
    )
    .optional()
}

/// 音乐库中尚未成功缓存（无记录或非 ready）的歌曲键，用于启动/启用时补缓存。
/// 时长超过上限（60 分钟）的超长视频不参与缓存。
pub fn library_keys_needing_cache(conn: &Connection) -> rusqlite::Result<Vec<CacheKey>> {
    let mut stmt = conn.prepare(
        "SELECT s.bvid, s.cid FROM songs s
         LEFT JOIN audio_cache c ON c.bvid = s.bvid AND c.cid = s.cid
         WHERE (c.status IS NULL OR c.status != 'ready')
           AND s.duration <= ?1
         ORDER BY s.id ASC",
    )?;
    let rows = stmt.query_map([crate::cache::MAX_CACHE_DURATION_SECS], |row| {
        Ok(CacheKey::new(row.get::<_, String>(0)?, row.get(1)?))
    })?;
    rows.collect()
}

/// 按歌曲时长过滤待缓存键：超过缓存时长上限的不缓存；
/// 库中查不到对应歌曲的键保持原样（兼容已有行为）。
pub fn filter_cacheable_keys(
    conn: &Connection,
    keys: &[CacheKey],
) -> rusqlite::Result<Vec<CacheKey>> {
    let mut stmt = conn.prepare("SELECT duration FROM songs WHERE bvid = ?1 AND cid = ?2")?;
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let duration: Option<i64> = stmt
            .query_row((&key.bvid, key.cid), |row| row.get(0))
            .optional()?;
        let too_long = duration.is_some_and(|d| d > crate::cache::MAX_CACHE_DURATION_SECS);
        if !too_long {
            out.push(key.clone());
        }
    }
    Ok(out)
}

/// 删除音乐库中已不存在的歌曲缓存记录，返回被删键以便清理文件。
pub fn prune_orphan_entries(conn: &Connection) -> rusqlite::Result<Vec<CacheKey>> {
    let keys: Vec<CacheKey> = {
        let mut stmt = conn.prepare(
            "SELECT c.bvid, c.cid FROM audio_cache c
             WHERE NOT EXISTS (SELECT 1 FROM songs s WHERE s.bvid = c.bvid AND s.cid = c.cid)",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(CacheKey::new(row.get::<_, String>(0)?, row.get(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for key in &keys {
        delete_entry(conn, key)?;
    }
    Ok(keys)
}

pub fn statuses_for(
    conn: &Connection,
    keys: &[CacheKey],
) -> rusqlite::Result<HashMap<CacheKey, CacheEntryStatus>> {
    let mut map = HashMap::new();
    for key in keys {
        if let Some(entry) = get_entry(conn, key)? {
            // 记录标记 ready 但文件已被外部删除时按未缓存处理。
            map.insert(key.clone(), entry.status);
        }
    }
    Ok(map)
}

pub fn get_setting(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    crate::storage::repositories::settings::get(conn, key)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str, now: i64) -> rusqlite::Result<()> {
    crate::storage::repositories::settings::set(conn, key, value, now)
}
