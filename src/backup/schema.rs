//! 数据备份 JSON 结构：只包含用户数据（歌曲库、歌单、设置、播放历史），
//! 不包含音频缓存、封面缓存及其元数据。

use serde::{Deserialize, Serialize};

/// 备份文件格式标识。
pub const BACKUP_FORMAT: &str = "bili-music-core-backup";
/// 当前备份格式版本。
pub const BACKUP_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupData {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    pub songs: Vec<BackupSong>,
    pub playlists: Vec<BackupPlaylist>,
    pub playlist_songs: Vec<BackupPlaylistSong>,
    pub playback_history: Vec<BackupHistoryEntry>,
    pub settings: Vec<BackupSetting>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupSong {
    pub id: i64,
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub duration: i64,
    #[serde(default = "default_extra_json")]
    pub extra_json: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn default_extra_json() -> String {
    "{}".to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupPlaylist {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub is_favorites: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupPlaylistSong {
    pub playlist_id: i64,
    pub song_id: i64,
    pub position: i64,
    pub added_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupHistoryEntry {
    pub song_id: i64,
    pub played_at: i64,
    #[serde(default)]
    pub position_secs: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupSetting {
    pub key: String,
    pub value: String,
    pub updated_at: i64,
}
