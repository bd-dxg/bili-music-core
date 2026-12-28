use bili_music_core::bilibili::BilibiliError;
use bili_music_core::music::MusicError;
use bili_music_core::storage::StorageError;

use crate::ui::model::UiError;

/// B 站搜索/解析错误到简短中文提示的映射；不包含 Cookie 或签名 URL。
pub(crate) fn bilibili_error(err: BilibiliError, context: &str) -> UiError {
    eprintln!("[bili-music] {context}失败: {err}");
    let message = match &err {
        BilibiliError::InvalidBvid => "无效的 BV 号",
        BilibiliError::InvalidInput(msg) => {
            let trimmed = msg.trim();
            if trimmed.is_empty() {
                "输入内容有误"
            } else {
                trimmed
            }
        }
        BilibiliError::Http(412) => "B 站搜索请求被限制，请稍后重试",
        BilibiliError::Http(_) => "B 站服务暂时不可用，请稍后重试",
        BilibiliError::Network(_) => "网络连接失败，请检查网络后重试",
        BilibiliError::Api { code: -412, .. } => "B 站搜索请求被限制，请稍后重试",
        BilibiliError::Api { .. } => "B 站接口返回错误，请稍后重试",
        BilibiliError::AccessRestricted => "该视频受访问权限限制",
        BilibiliError::PreviewOnly => "该视频仅提供试看片段",
        BilibiliError::NoSupportedAudio(_) => "该视频没有可播放的音轨",
        BilibiliError::Parse(_) => "解析 B 站数据失败，请稍后重试",
    };
    UiError {
        message: message.to_string(),
    }
}

pub(crate) fn music_error(err: MusicError, context: &str) -> UiError {
    eprintln!("[bili-music] {context}失败: {err}");
    UiError {
        message: friendly_music_error(&err),
    }
}

pub(crate) fn open_error(err: MusicError) -> UiError {
    eprintln!("[bili-music] 打开数据库失败: {err}");
    let message = match &err {
        MusicError::Storage(StorageError::Migration { .. }) => {
            "无法打开音乐库：数据库升级失败，请检查数据文件或程序版本".to_string()
        }
        MusicError::Storage(StorageError::InvalidInput(msg)) => format!("无法打开音乐库：{msg}"),
        MusicError::Storage(StorageError::Sqlite(_)) => {
            "无法打开音乐库文件，请检查磁盘权限或文件是否被其他程序占用".to_string()
        }
        MusicError::Storage(StorageError::LockPoisoned) => {
            "音乐库连接状态异常，请重启应用".to_string()
        }
        _ => format!("无法打开音乐库：{}", friendly_music_error(&err)),
    };
    UiError { message }
}

fn friendly_music_error(err: &MusicError) -> String {
    match err {
        MusicError::InvalidInput(msg) => {
            let message = msg.trim();
            if message.contains("歌单名称") && message.contains("不能为空") {
                "歌单名称不能为空".to_string()
            } else if message.is_empty() {
                "输入内容有误".to_string()
            } else {
                format!("输入内容有误：{message}")
            }
        }
        MusicError::SongNotFound(_) => "歌曲不存在，可能已被删除".to_string(),
        MusicError::PlaylistNotFound(_) => "歌单不存在，可能已被删除".to_string(),
        MusicError::DuplicateSong { .. } => "歌曲已在音乐库中".to_string(),
        MusicError::DuplicatePlaylistSong { .. } => {
            "所选歌曲中包含歌单里已有的歌曲，请重新选择".to_string()
        }
        MusicError::InvalidPlaylistOrder(_) => "歌单歌曲顺序无效".to_string(),
        MusicError::Storage(StorageError::Sqlite(e)) => {
            if is_busy_error(e) {
                "音乐库正忙，请稍后重试".to_string()
            } else {
                "音乐库读写失败，请稍后重试".to_string()
            }
        }
        MusicError::Storage(StorageError::LockPoisoned) => {
            "音乐库暂时不可用，请重启应用".to_string()
        }
        MusicError::Storage(StorageError::Migration { .. }) => {
            "数据库升级失败，请检查程序版本或数据文件".to_string()
        }
        MusicError::Storage(StorageError::InvalidInput(msg)) => {
            format!("音乐库不可用：{msg}")
        }
        MusicError::Storage(StorageError::NotFound(_)) => "记录不存在，请刷新后重试".to_string(),
        MusicError::Storage(StorageError::DuplicateSong { .. }) => "歌曲已在音乐库中".to_string(),
        MusicError::Storage(StorageError::DuplicatePlaylistSong { .. }) => {
            "所选歌曲中包含歌单里已有的歌曲，请重新选择".to_string()
        }
    }
}

fn is_busy_error(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::DatabaseBusy
                || code.code == rusqlite::ErrorCode::DatabaseLocked
    )
}
