//! 用户数据导出与导入：把歌曲库、歌单、设置、播放历史导出为版本化 JSON 文件；
//! 导入采用覆盖式，导入前自动把当前数据备份到数据库同目录，不迁移任何缓存文件或缓存记录。

mod export;
mod import;
mod schema;

pub use schema::{
    BACKUP_FORMAT, BACKUP_VERSION, BackupData, BackupHistoryEntry, BackupPlaylist,
    BackupPlaylistSong, BackupSetting, BackupSong,
};

use std::fmt;
use std::path::{Path, PathBuf};

use crate::music::preferences::{
    SETTING_CLOSE_ACTION, SETTING_CURRENT_INDEX, SETTING_HOTKEYS, SETTING_LIBRARY_ORDER,
    SETTING_PLAY_MODE, SETTING_POSITION_SECS, SETTING_QUEUE_IDS, SETTING_UPDATE_MODE,
    SETTING_VOLUME,
};
use crate::storage::{Database, StorageError, now_unix_seconds};

#[derive(Debug)]
pub enum BackupError {
    Io(String),
    Invalid(String),
    Storage(StorageError),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) | Self::Invalid(msg) => write!(f, "{msg}"),
            Self::Storage(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for BackupError {}

impl From<StorageError> for BackupError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}

/// 导出结果统计。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportSummary {
    pub songs: usize,
    pub playlists: usize,
    pub history: usize,
}

/// 导入结果统计与导入前自动备份路径（内存数据库无备份文件）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportSummary {
    pub songs: usize,
    pub playlists: usize,
    pub history: usize,
    pub backup_path: Option<PathBuf>,
}

/// 导出时包含的设置键：应用偏好与列表自定义顺序；不含缓存开关与播放会话。
pub(super) fn exported_setting_keys() -> [&'static str; 6] {
    [
        SETTING_VOLUME,
        SETTING_PLAY_MODE,
        SETTING_CLOSE_ACTION,
        SETTING_HOTKEYS,
        SETTING_UPDATE_MODE,
        SETTING_LIBRARY_ORDER,
    ]
}

/// 导入时一并清除的设置键：导出键 + 旧播放会话（避免引用导入前歌曲 id）。
pub(super) fn cleared_setting_keys() -> [&'static str; 9] {
    [
        SETTING_VOLUME,
        SETTING_PLAY_MODE,
        SETTING_CLOSE_ACTION,
        SETTING_HOTKEYS,
        SETTING_UPDATE_MODE,
        SETTING_LIBRARY_ORDER,
        SETTING_QUEUE_IDS,
        SETTING_CURRENT_INDEX,
        SETTING_POSITION_SECS,
    ]
}

/// 把当前数据库中的用户数据导出为格式化 JSON 并写入指定路径（先写临时文件再改名）。
pub fn export_to_file(db: &Database, path: &Path) -> Result<ExportSummary, BackupError> {
    let data = export::build_backup(db)?;
    let json = serde_json::to_string_pretty(&data)
        .map_err(|e| BackupError::Invalid(format!("生成备份文件失败：{e}")))?;
    write_atomic(path, &json)?;
    Ok(ExportSummary {
        songs: data.songs.len(),
        playlists: data.playlists.len(),
        history: data.playback_history.len(),
    })
}

/// 读取并校验备份文件，自动备份当前数据后覆盖导入。
pub fn import_from_file(db: &Database, path: &Path) -> Result<ImportSummary, BackupError> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| BackupError::Io(format!("读取备份文件失败：{e}")))?;
    let data = parse_backup(&content)?;
    let backup_path = write_pre_import_backup(db)?;
    let mut summary = import::import_backup(db, &data)?;
    summary.backup_path = backup_path;
    Ok(summary)
}

/// 解析并校验备份 JSON（格式标识、版本号与系统歌单完整性）。
pub fn parse_backup(json: &str) -> Result<BackupData, BackupError> {
    let data: BackupData = serde_json::from_str(json)
        .map_err(|e| BackupError::Invalid(format!("备份文件格式不正确：{e}")))?;
    if data.format != BACKUP_FORMAT {
        return Err(BackupError::Invalid(
            "不是 bili-music-core 导出的数据文件".to_string(),
        ));
    }
    if data.version != BACKUP_VERSION {
        return Err(BackupError::Invalid(format!(
            "不支持的备份文件版本：v{}",
            data.version
        )));
    }
    let favorites = data.playlists.iter().filter(|p| p.is_favorites).count();
    if favorites != 1 {
        return Err(BackupError::Invalid(
            "备份文件缺少系统歌单「我喜欢的」".to_string(),
        ));
    }
    Ok(data)
}

fn write_pre_import_backup(db: &Database) -> Result<Option<PathBuf>, BackupError> {
    let Some(parent) = db.path().and_then(|path| path.parent()) else {
        return Ok(None);
    };
    let data = export::build_backup(db)?;
    let json = serde_json::to_string_pretty(&data)
        .map_err(|e| BackupError::Invalid(format!("生成备份文件失败：{e}")))?;
    let path = parent.join(format!("backup-before-import-{}.json", now_unix_seconds()));
    write_atomic(&path, &json)?;
    Ok(Some(path))
}

fn write_atomic(path: &Path, content: &str) -> Result<(), BackupError> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("bili-music-backup");
    let tmp = path.with_file_name(format!("{name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, content)
        .map_err(|e| BackupError::Io(format!("写入备份文件失败：{e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        BackupError::Io(format!("写入备份文件失败：{e}"))
    })
}

#[cfg(test)]
mod tests;
