use crate::music::service::MusicError;
use crate::storage::repositories::settings;
use crate::storage::{StorageError, now_unix_seconds};

use super::PreferencesService;

pub const SETTING_QUEUE_IDS: &str = "playback_queue_ids";
pub const SETTING_CURRENT_INDEX: &str = "playback_current_index";
pub const SETTING_POSITION_SECS: &str = "playback_position_secs";

/// 上次播放会话：队列歌曲 id 顺序、当前索引与暂停位置（秒）。
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackSession {
    pub queue_song_ids: Vec<i64>,
    pub current_index: usize,
    pub position_secs: f64,
}

impl PreferencesService {
    /// 读取上次播放会话；缺失或无法解析时返回 None。
    pub fn load_session(&self) -> Result<Option<PlaybackSession>, MusicError> {
        self.db.with_conn(|conn| -> Result<Option<PlaybackSession>, MusicError> {
            let get = |key: &str| -> Result<Option<String>, MusicError> {
                settings::get(conn, key).map_err(|e| MusicError::from(StorageError::from(e)))
            };
            let Some(ids_json) = get(SETTING_QUEUE_IDS)? else {
                return Ok(None);
            };
            let Ok(ids) = serde_json::from_str::<Vec<i64>>(&ids_json) else {
                return Ok(None);
            };
            if ids.is_empty() {
                return Ok(None);
            }
            let current_index = get(SETTING_CURRENT_INDEX)?
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(ids.len() - 1);
            let position_secs = get(SETTING_POSITION_SECS)?
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .map(|v| v.max(0.0))
                .unwrap_or(0.0);
            Ok(Some(PlaybackSession {
                queue_song_ids: ids,
                current_index,
                position_secs,
            }))
        })
    }

    pub fn save_session(&self, session: &PlaybackSession) -> Result<(), MusicError> {
        let ids = &session.queue_song_ids;
        if ids.is_empty() {
            return self.clear_session();
        }
        // 保留原数组顺序（包括异常 id），避免过滤后 current_index 与歌曲错位。
        let ids_json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string());
        let index = session.current_index.min(ids.len() - 1).to_string();
        let position = if session.position_secs.is_finite() {
            session.position_secs.max(0.0)
        } else {
            0.0
        };
        let position = format!("{position:.3}");
        let now = now_unix_seconds();
        self.db.with_conn(|conn| -> Result<(), MusicError> {
            for (key, value) in [
                (SETTING_QUEUE_IDS, ids_json.as_str()),
                (SETTING_CURRENT_INDEX, index.as_str()),
                (SETTING_POSITION_SECS, position.as_str()),
            ] {
                settings::set(conn, key, value, now)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
            }
            Ok(())
        })
    }

    pub fn clear_session(&self) -> Result<(), MusicError> {
        self.db.with_conn(|conn| -> Result<(), MusicError> {
            for key in [SETTING_QUEUE_IDS, SETTING_CURRENT_INDEX, SETTING_POSITION_SECS] {
                settings::delete(conn, key)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::MusicService;

    #[test]
    fn session_roundtrip_clamps_index_and_clears() {
        let service = MusicService::in_memory().unwrap();
        let prefs = service.preferences();
        prefs
            .save_session(&PlaybackSession {
                queue_song_ids: vec![3, 1, 2],
                current_index: 9,
                position_secs: 42.5,
            })
            .unwrap();
        let session = prefs.load_session().unwrap().unwrap();
        assert_eq!(session.queue_song_ids, vec![3, 1, 2]);
        assert_eq!(session.current_index, 2);
        assert!((session.position_secs - 42.5).abs() < 0.001);
        prefs.clear_session().unwrap();
        assert_eq!(prefs.load_session().unwrap(), None);
    }

    #[test]
    fn load_session_keeps_index_alignment_for_invalid_song_ids() {
        let service = MusicService::in_memory().unwrap();
        service
            .db()
            .with_conn(|conn| -> Result<(), MusicError> {
                settings::set(conn, SETTING_QUEUE_IDS, "[0,5]", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                settings::set(conn, SETTING_CURRENT_INDEX, "1", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                Ok(())
            })
            .unwrap();
        let session = service.preferences().load_session().unwrap().unwrap();
        assert_eq!(session.queue_song_ids, vec![0, 5]);
        assert_eq!(session.current_index, 1);
    }
}
