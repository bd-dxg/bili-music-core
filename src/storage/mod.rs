pub mod database;
pub mod migrations;
pub mod repositories;

pub use database::{default_database_path, Database};
pub use repositories::{FavoriteRepository, PlaylistRepository, SongRepository};

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 时间戳（秒）。业务层与迁移统一使用它写入时间字段。
pub fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum StorageError {
    Sqlite(rusqlite::Error),
    LockPoisoned,
    InvalidInput(String),
    NotFound(String),
    DuplicateSong {
        bvid: String,
        cid: i64,
    },
    DuplicatePlaylistSong {
        playlist_id: i64,
        song_id: i64,
    },
    Migration {
        version: i32,
        message: String,
    },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "SQLite 错误: {e}"),
            Self::LockPoisoned => write!(f, "数据库连接锁状态异常"),
            Self::InvalidInput(msg) => write!(f, "无效输入: {msg}"),
            Self::NotFound(what) => write!(f, "记录不存在: {what}"),
            Self::DuplicateSong { bvid, cid } => write!(f, "歌曲已存在: {bvid}/{cid}"),
            Self::DuplicatePlaylistSong {
                playlist_id,
                song_id,
            } => write!(f, "歌单 {playlist_id} 已包含歌曲 {song_id}"),
            Self::Migration { version, message } => {
                write!(f, "数据库迁移 v{version} 失败: {message}")
            }
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}
