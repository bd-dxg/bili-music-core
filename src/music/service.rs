use std::fmt;
use std::sync::Arc;

use crate::music::favorite::FavoriteService;
use crate::music::history::PlaybackHistoryService;
use crate::music::library::LibraryService;
use crate::music::models::PageRequest;
use crate::music::playlist::PlaylistService;
use crate::music::preferences::PreferencesService;
use crate::storage::database::default_database_path;
use crate::storage::{Database, StorageError};

#[derive(Debug)]
pub enum MusicError {
    Storage(StorageError),
    InvalidInput(String),
    SongNotFound(i64),
    PlaylistNotFound(i64),
    DuplicateSong {
        bvid: String,
        cid: i64,
    },
    DuplicatePlaylistSong {
        playlist_id: i64,
        song_id: i64,
    },
    InvalidPlaylistOrder(String),
}

impl fmt::Display for MusicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(e) => write!(f, "{e}"),
            Self::InvalidInput(msg) => write!(f, "无效输入: {msg}"),
            Self::SongNotFound(id) => write!(f, "歌曲不存在: {id}"),
            Self::PlaylistNotFound(id) => write!(f, "歌单不存在: {id}"),
            Self::DuplicateSong { bvid, cid } => {
                write!(f, "歌曲已存在: {bvid}/{cid}")
            }
            Self::DuplicatePlaylistSong {
                playlist_id,
                song_id,
            } => write!(f, "歌单 {playlist_id} 已包含歌曲 {song_id}"),
            Self::InvalidPlaylistOrder(msg) => write!(f, "无效的歌单顺序: {msg}"),
        }
    }
}

impl std::error::Error for MusicError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(e) => Some(e),
            _ => None,
        }
    }
}

impl From<StorageError> for MusicError {
    fn from(value: StorageError) -> Self {
        match value {
            StorageError::DuplicateSong { bvid, cid } => Self::DuplicateSong { bvid, cid },
            StorageError::DuplicatePlaylistSong {
                playlist_id,
                song_id,
            } => Self::DuplicatePlaylistSong {
                playlist_id,
                song_id,
            },
            StorageError::InvalidInput(msg) => Self::InvalidInput(msg),
            other => Self::Storage(other),
        }
    }
}

/// 音乐业务统一入口，持有共享数据库并对外提供 Library / Favorite / Playlist 三个服务。
pub struct MusicService {
    db: Arc<Database>,
}

impl MusicService {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, MusicError> {
        let db = Database::open(path)?;
        Ok(Self { db: Arc::new(db) })
    }

    pub fn open_default() -> Result<Self, MusicError> {
        let path = default_database_path()?;
        Self::open(path)
    }

    pub fn in_memory() -> Result<Self, MusicError> {
        let db = Database::open_in_memory()?;
        Ok(Self { db: Arc::new(db) })
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    /// 共享数据库句柄，供缓存等独立后台模块使用同一连接（不额外打开数据库文件）。
    pub fn db_arc(&self) -> Arc<Database> {
        Arc::clone(&self.db)
    }

    pub fn library(&self) -> LibraryService {
        LibraryService::new(Arc::clone(&self.db))
    }

    pub fn favorites(&self) -> FavoriteService {
        FavoriteService::new(Arc::clone(&self.db))
    }

    pub fn playlists(&self) -> PlaylistService {
        PlaylistService::new(Arc::clone(&self.db))
    }

    pub fn history(&self) -> PlaybackHistoryService {
        PlaybackHistoryService::new(Arc::clone(&self.db))
    }

    pub fn preferences(&self) -> PreferencesService {
        PreferencesService::new(Arc::clone(&self.db))
    }
}

pub(crate) fn validate_page(page: PageRequest) -> Result<(), MusicError> {
    if page.limit == 0 || page.limit > 1000 {
        return Err(MusicError::InvalidInput(
            "分页 limit 必须在 1..=1000 之间".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn normalize_required(field: &str, value: &str) -> Result<String, MusicError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(MusicError::InvalidInput(format!("{field} 不能为空")));
    }
    Ok(trimmed.to_string())
}

pub(crate) fn validate_extra_json(value: &str) -> Result<String, MusicError> {
    let trimmed = value.trim();
    let parsed: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| MusicError::InvalidInput(format!("extra_json 不是合法 JSON: {e}")))?;
    if !parsed.is_object() {
        return Err(MusicError::InvalidInput(
            "extra_json 必须是 JSON 对象".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}
