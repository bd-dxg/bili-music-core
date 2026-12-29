use rusqlite::{Connection, params};

use crate::music::models::Song;
use crate::storage::repositories::{SONG_COLUMNS, row_to_song};

/// 播放历史条目：歌曲元数据 + 最近播放时间与暂停/播放位置。
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackHistoryEntry {
    pub song: Song,
    pub played_at: i64,
    pub position_secs: f64,
}

/// 记录一次播放：同一首歌重复播放时更新 played_at 与 position_secs。
pub fn record(
    conn: &Connection,
    song_id: i64,
    now: i64,
    position_secs: f64,
) -> rusqlite::Result<()> {
    let position = if position_secs.is_finite() {
        position_secs.max(0.0)
    } else {
        0.0
    };
    conn.execute(
        "INSERT INTO playback_history (song_id, played_at, position_secs)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(song_id) DO UPDATE SET
            played_at = excluded.played_at,
            position_secs = excluded.position_secs",
        params![song_id, now, position],
    )?;
    Ok(())
}

/// 只保留最近 `max_entries` 条历史，返回被裁剪的行数。
pub fn prune(conn: &Connection, max_entries: usize) -> rusqlite::Result<usize> {
    let max = i64::try_from(max_entries).unwrap_or(i64::MAX);
    conn.execute(
        "DELETE FROM playback_history WHERE song_id NOT IN (
            SELECT song_id FROM playback_history
            ORDER BY played_at DESC, song_id DESC
            LIMIT ?1
        )",
        params![max],
    )
}

/// 按最近播放时间倒序分页读取历史。
pub fn list(
    conn: &Connection,
    limit: u32,
    offset: u32,
) -> rusqlite::Result<Vec<PlaybackHistoryEntry>> {
    let sql = format!(
        "SELECT {SONG_COLUMNS}, h.played_at, h.position_secs
         FROM playback_history h
         JOIN songs s ON s.id = h.song_id
         ORDER BY h.played_at DESC, s.id DESC
         LIMIT ?1 OFFSET ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![limit, offset], |row| {
        Ok(PlaybackHistoryEntry {
            song: row_to_song(row)?,
            played_at: row.get(10)?,
            position_secs: row.get(11)?,
        })
    })?;
    rows.collect()
}

pub fn count(conn: &Connection) -> rusqlite::Result<u64> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM playback_history", [], |r| r.get(0))?;
    Ok(count.max(0) as u64)
}

pub fn clear(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM playback_history", [])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::models::NewSong;
    use crate::storage::repositories::SongRepository;

    fn seed(conn: &Connection) -> Vec<i64> {
        (0..3)
            .map(|i| {
                let song = SongRepository::insert(
                    conn,
                    &NewSong::new(format!("BVrpo{i:05}"), 1, format!("歌{i}")),
                    100,
                )
                .unwrap();
                song.id
            })
            .collect()
    }

    #[test]
    fn list_orders_by_played_at_and_prune_keeps_newest() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::storage::migrations::apply_migrations(&mut conn).unwrap();
        let ids = seed(&conn);
        record(&conn, ids[0], 10, 1.0).unwrap();
        record(&conn, ids[1], 30, 2.0).unwrap();
        record(&conn, ids[2], 20, 3.0).unwrap();
        let entries = list(&conn, 10, 0).unwrap();
        assert_eq!(entries[0].song.id, ids[1]);
        assert_eq!(entries[1].song.id, ids[2]);
        assert_eq!(entries[2].song.id, ids[0]);
        assert_eq!(prune(&conn, 2).unwrap(), 1);
        let entries = list(&conn, 10, 0).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].song.id, ids[2]);
    }
}
