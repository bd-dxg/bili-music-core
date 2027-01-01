use crate::music::service::MusicError;
use crate::storage::repositories::settings;
use crate::storage::{Database, StorageError, now_unix_seconds};
use crate::update::UpdateMode;
use crate::queue::PlayMode;
use std::sync::Arc;

#[path = "preferences_session.rs"]
mod session;
#[path = "preferences_order.rs"]
mod order;

pub use session::{
    PlaybackSession, SETTING_CURRENT_INDEX, SETTING_POSITION_SECS, SETTING_QUEUE_IDS,
};
pub use order::SETTING_LIBRARY_ORDER;

pub const SETTING_VOLUME: &str = "volume";
pub const SETTING_PLAY_MODE: &str = "play_mode";
pub const SETTING_CLOSE_ACTION: &str = "close_action";
pub const SETTING_HOTKEYS: &str = "hotkeys";
pub const SETTING_UPDATE_MODE: &str = "update_mode";

pub const DEFAULT_VOLUME: f32 = 0.7;
pub const DEFAULT_PLAY_MODE: PlayMode = PlayMode::RepeatAll;

/// 应用级偏好：音量、播放模式、关闭行为、全局热键配置 JSON 与自动更新模式。
#[derive(Clone, Debug, PartialEq)]
pub struct AppPreferences {
    pub volume: f32,
    pub play_mode: PlayMode,
    pub close_to_tray: bool,
    pub hotkeys_json: String,
    pub update_mode: UpdateMode,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            play_mode: DEFAULT_PLAY_MODE,
            close_to_tray: true,
            hotkeys_json: String::new(),
            update_mode: UpdateMode::default(),
        }
    }
}

pub fn play_mode_key(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::Sequential => "sequential",
        PlayMode::RepeatOne => "repeat_one",
        PlayMode::RepeatAll => "repeat_all",
        PlayMode::Shuffle => "shuffle",
    }
}

pub fn parse_play_mode(value: &str) -> Option<PlayMode> {
    match value {
        "sequential" => Some(PlayMode::Sequential),
        "repeat_one" => Some(PlayMode::RepeatOne),
        "repeat_all" => Some(PlayMode::RepeatAll),
        "shuffle" => Some(PlayMode::Shuffle),
        _ => None,
    }
}

pub fn parse_volume(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|volume| volume.is_finite())
        .map(|volume| volume.clamp(0.0, 1.0))
}

pub struct PreferencesService {
    db: Arc<Database>,
}

impl PreferencesService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    /// 读取全部偏好；缺失或非法值回落默认值，保证启动不被旧数据阻断。
    pub fn load(&self) -> Result<AppPreferences, MusicError> {
        let mut prefs = AppPreferences::default();
        self.db.with_conn(|conn| -> Result<(), MusicError> {
            let read = |key: &str| -> Result<Option<String>, MusicError> {
                settings::get(conn, key).map_err(|e| MusicError::from(StorageError::from(e)))
            };
            if let Some(value) = read(SETTING_VOLUME)? {
                prefs.volume = parse_volume(&value).unwrap_or(DEFAULT_VOLUME);
            }
            if let Some(value) = read(SETTING_PLAY_MODE)? {
                prefs.play_mode = parse_play_mode(&value).unwrap_or(DEFAULT_PLAY_MODE);
            }
            if let Some(value) = read(SETTING_CLOSE_ACTION)? {
                prefs.close_to_tray = value != "exit";
            }
            if let Some(value) = read(SETTING_HOTKEYS)? {
                prefs.hotkeys_json = value;
            }
            if let Some(value) = read(SETTING_UPDATE_MODE)? {
                prefs.update_mode = UpdateMode::parse(&value).unwrap_or_default();
            }
            Ok(())
        })?;
        Ok(prefs)
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), MusicError> {
        if !volume.is_finite() {
            return Ok(());
        }
        let value = format!("{:.4}", volume.clamp(0.0, 1.0));
        self.set(SETTING_VOLUME, &value)
    }

    pub fn set_play_mode(&self, mode: PlayMode) -> Result<(), MusicError> {
        self.set(SETTING_PLAY_MODE, play_mode_key(mode))
    }

    pub fn set_close_to_tray(&self, close_to_tray: bool) -> Result<(), MusicError> {
        self.set(
            SETTING_CLOSE_ACTION,
            if close_to_tray { "tray" } else { "exit" },
        )
    }

    pub fn set_hotkeys_json(&self, json: &str) -> Result<(), MusicError> {
        self.set(SETTING_HOTKEYS, json)
    }

    pub fn set_update_mode(&self, mode: UpdateMode) -> Result<(), MusicError> {
        self.set(SETTING_UPDATE_MODE, mode.key())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), MusicError> {
        let now = now_unix_seconds();
        self.db.with_conn(|conn| -> Result<(), MusicError> {
            settings::set(conn, key, value, now)
                .map_err(|e| MusicError::from(StorageError::from(e)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::MusicService;

    #[test]
    fn defaults_when_settings_empty() {
        let service = MusicService::in_memory().unwrap();
        let prefs = service.preferences().load().unwrap();
        assert_eq!(prefs, AppPreferences::default());
        assert_eq!(service.preferences().load_session().unwrap(), None);
    }

    #[test]
    fn setters_roundtrip_and_invalid_values_fall_back() {
        let service = MusicService::in_memory().unwrap();
        let prefs = service.preferences();
        prefs.set_volume(0.35).unwrap();
        prefs.set_play_mode(PlayMode::Shuffle).unwrap();
        prefs.set_close_to_tray(false).unwrap();
        prefs.set_hotkeys_json("{\"play_pause\":65}").unwrap();
        prefs.set_update_mode(UpdateMode::Notify).unwrap();
        let loaded = prefs.load().unwrap();
        assert!((loaded.volume - 0.35).abs() < 0.001);
        assert_eq!(loaded.play_mode, PlayMode::Shuffle);
        assert!(!loaded.close_to_tray);
        assert_eq!(loaded.hotkeys_json, "{\"play_pause\":65}");
        assert_eq!(loaded.update_mode, UpdateMode::Notify);

        service
            .db()
            .with_conn(|conn| -> Result<(), MusicError> {
                settings::set(conn, SETTING_VOLUME, "abc", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                settings::set(conn, SETTING_PLAY_MODE, "bad", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                settings::set(conn, SETTING_UPDATE_MODE, "bad", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                Ok(())
            })
            .unwrap();
        let loaded = prefs.load().unwrap();
        assert_eq!(loaded.volume, DEFAULT_VOLUME);
        assert_eq!(loaded.play_mode, DEFAULT_PLAY_MODE);
        assert_eq!(loaded.update_mode, UpdateMode::Silent, "非法模式回落默认 silent");
    }
}
