pub mod backend;
mod controller;
pub mod types;
mod worker;

pub use controller::PlaybackController;
pub use types::{PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot};

use crate::audio_core::PlaybackError;

/// 把引擎/解析层的错误映射为面向用户的简短中文提示，避免在界面暴露带签名的播放地址。
pub(crate) fn friendly_error(err: &PlaybackError) -> String {
    match err {
        PlaybackError::Device(_) => "音频输出设备不可用，请检查系统音频设备".to_string(),
        PlaybackError::Http(401 | 403 | 404 | 410) => "播放地址已失效，请重试".to_string(),
        PlaybackError::Http(code) => format!(
            "音频请求失败（HTTP {code}），请稍后重试；持续失败请检查网络或代理"
        ),
        PlaybackError::Network(_) => "网络连接中断，播放失败，请重试".to_string(),
        PlaybackError::Source(msg) => friendly_source(msg),
        PlaybackError::Unsupported(_) | PlaybackError::Decode(_) => {
            "音频解码失败，无法播放该歌曲".to_string()
        }
    }
}

fn friendly_source(msg: &str) -> String {
    if msg.contains("无效的 BV 号") {
        "歌曲信息无效，无法播放".to_string()
    } else if msg.contains("访问权限") {
        "该歌曲受访问权限限制，无法播放".to_string()
    } else if msg.contains("试看") {
        "该歌曲仅提供试看片段，无法播放".to_string()
    } else if msg.contains("音轨") || msg.contains("Symphonia") {
        "没有可播放的音轨，暂不支持该音频编码".to_string()
    } else if msg.contains("网络") || msg.contains("HTTP") {
        "无法获取播放地址，请检查网络后重试".to_string()
    } else {
        "无法解析播放地址，请重试".to_string()
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_control;
#[cfg(test)]
mod tests_recovery;
#[cfg(test)]
mod tests_queue_edit;
#[cfg(test)]
mod tests_preview;
