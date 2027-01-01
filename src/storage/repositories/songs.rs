use std::collections::HashSet;

use rusqlite::{Connection, params};

use crate::music::models::{NewSong, Song, SongSort, SongUpdate};
use crate::storage::StorageError;
use crate::storage::repositories::{SONG_COLUMNS, row_to_song};

pub struct SongRepository;

impl SongRepository {
    pub fn insert(conn: &Connection, new: &NewSong, now: i64) -> Result<Song, StorageError> {
        if Self::find_by_bvid_cid(conn, &new.bvid, new.cid)?.is_some() {
            return Err(StorageError::DuplicateSong {
                bvid: new.bvid.clone(),
                cid: new.cid,
            });
        }
        let extra_json = new.extra_json.as_deref().unwrap_or("{}");
        conn.execute(
            "INSERT INTO songs (bvid, cid, title, artist, cover, duration, extra_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                new.bvid,
                new.cid,
                new.title,
                new.artist,
                new.cover,
                new.duration,
                extra_json,
                now
            ],
        )?;
        let id = conn.last_insert_rowid();
        Self::get(conn, id)?.ok_or_else(|| StorageError::NotFound(format!("song {id}")))
    }

    pub fn get(conn: &Connection, id: i64) -> Result<Option<Song>, StorageError> {
        let sql = format!("SELECT {SONG_COLUMNS} FROM songs s WHERE s.id = ?1");
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(params![id], row_to_song)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn find_by_bvid_cid(
        conn: &Connection,
        bvid: &str,
        cid: i64,
    ) -> Result<Option<Song>, StorageError> {
        let sql = format!("SELECT {SONG_COLUMNS} FROM songs s WHERE s.bvid = ?1 AND s.cid = ?2");
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(params![bvid, cid], row_to_song)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// 批量查询给定 bvid 下已存在的 (bvid, cid) 对。
    /// 用于搜索结果入库校验：一个合集可能有几百个分 P，逐条查询会变成 N 次。
    ///
    /// bvid 数量多于单条 SQL 的参数上限时分批查询合并结果，
    /// 避免超长 `IN (?, ?, ...)` 触发 SQLite 变量个数限制。
    pub fn existing_bvid_cid_for_bvids(
        conn: &Connection,
        bvids: &[String],
    ) -> Result<HashSet<(String, i64)>, StorageError> {
        // 保守取 900，低于 SQLite 老版本的 999 变量上限。
        const MAX_PARAMS_PER_QUERY: usize = 900;
        let mut found = HashSet::new();
        for chunk in bvids.chunks(MAX_PARAMS_PER_QUERY) {
            Self::existing_in_chunk(conn, chunk, &mut found)?;
        }
        Ok(found)
    }

    fn existing_in_chunk(
        conn: &Connection,
        bvids: &[String],
        found: &mut HashSet<(String, i64)>,
    ) -> Result<(), StorageError> {
        let placeholders = std::iter::repeat_n("?", bvids.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT bvid, cid FROM songs WHERE bvid IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::ToSql> =
            bvids.iter().map(|b| b as &dyn rusqlite::ToSql).collect();
        let mut rows = stmt.query(params.as_slice())?;
        while let Some(row) = rows.next()? {
            let bvid: String = row.get(0)?;
            let cid: i64 = row.get(1)?;
            found.insert((bvid, cid));
        }
        Ok(())
    }

    /// 返回 (当前页歌曲, 命中总数)。keyword 为空或仅空白时不过滤。
    /// 关键词长度 >= 3 个字符走 FTS5 trigram 索引，短关键词退回 LIKE。
    pub fn list(
        conn: &Connection,
        keyword: Option<&str>,
        sort: SongSort,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<Song>, u64), StorageError> {
        let order_by = match sort {
            SongSort::CreatedAtDesc => "s.created_at DESC, s.id DESC",
            SongSort::CreatedAtAsc => "s.created_at ASC, s.id ASC",
            SongSort::TitleAsc => "s.title COLLATE NOCASE ASC, s.id ASC",
            SongSort::TitleDesc => "s.title COLLATE NOCASE DESC, s.id DESC",
        };
        let keyword = keyword.map(str::trim).filter(|k| !k.is_empty());

        if let Some(keyword) = keyword {
            if keyword.chars().count() >= 3 {
                return Self::list_with_fts(conn, keyword, order_by, limit, offset);
            }
            return Self::list_with_like(conn, keyword, order_by, limit, offset);
        }

        let total: i64 = conn.query_row("SELECT COUNT(*) FROM songs", [], |row| row.get(0))?;
        let sql = format!(
            "SELECT {SONG_COLUMNS} FROM songs s ORDER BY {order_by} LIMIT ?1 OFFSET ?2"
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params![limit, offset], row_to_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((items, total.max(0) as u64))
    }

    fn list_with_fts(
        conn: &Connection,
        keyword: &str,
        order_by: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<Song>, u64), StorageError> {
        let match_expr = format!("\"{}\"", keyword.replace('"', "\"\""));
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM songs_fts JOIN songs s ON s.id = songs_fts.rowid
             WHERE songs_fts MATCH ?1",
            params![match_expr],
            |row| row.get(0),
        )?;
        let sql = format!(
            "SELECT {SONG_COLUMNS} FROM songs_fts JOIN songs s ON s.id = songs_fts.rowid
             WHERE songs_fts MATCH ?1 ORDER BY {order_by} LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params![match_expr, limit, offset], row_to_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((items, total.max(0) as u64))
    }

    fn list_with_like(
        conn: &Connection,
        keyword: &str,
        order_by: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<Song>, u64), StorageError> {
        let pattern = format!("%{}%", escape_like(keyword));
        let where_sql = "WHERE s.title LIKE ?1 ESCAPE '\\' OR s.artist LIKE ?1 ESCAPE '\\' OR s.bvid LIKE ?1 ESCAPE '\\'";
        let count_sql = format!("SELECT COUNT(*) FROM songs s {where_sql}");
        let total: i64 = conn.query_row(&count_sql, params![pattern], |row| row.get(0))?;
        let sql = format!(
            "SELECT {SONG_COLUMNS} FROM songs s {where_sql} ORDER BY {order_by} LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params![pattern, limit, offset], row_to_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((items, total.max(0) as u64))
    }

    pub fn update(
        conn: &Connection,
        id: i64,
        update: &SongUpdate,
        now: i64,
    ) -> Result<Option<Song>, StorageError> {
        let changed = conn.execute(
            "UPDATE songs
             SET title = COALESCE(?2, title),
                 artist = COALESCE(?3, artist),
                 cover = COALESCE(?4, cover),
                 duration = COALESCE(?5, duration),
                 extra_json = COALESCE(?6, extra_json),
                 updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                update.title,
                update.artist,
                update.cover,
                update.duration,
                update.extra_json,
                now
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        Self::get(conn, id)
    }

    pub fn delete(conn: &Connection, id: i64) -> Result<bool, StorageError> {
        let changed = conn.execute("DELETE FROM songs WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn count(conn: &Connection) -> Result<u64, StorageError> {
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM songs", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::escape_like;

    #[test]
    fn escape_like_escapes_wildcards() {
        assert_eq!(escape_like("100%_a\\b"), "100\\%\\_a\\\\b");
    }
}
