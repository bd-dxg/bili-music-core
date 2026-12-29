use super::PreferencesService;
use crate::music::service::MusicError;
use crate::storage::repositories::settings;
use crate::storage::{StorageError, now_unix_seconds};

pub const SETTING_LIBRARY_ORDER: &str = "library_custom_order";
pub const SETTING_FAVORITES_ORDER: &str = "favorites_custom_order";

impl PreferencesService {
    /// 读取视图自定义歌曲顺序；缺失或非法 JSON 返回 None。
    pub fn load_custom_order(&self, key: &str) -> Result<Option<Vec<i64>>, MusicError> {
        let value = self.db.with_conn(|conn| -> Result<Option<String>, MusicError> {
            settings::get(conn, key).map_err(|e| MusicError::from(StorageError::from(e)))
        })?;
        let Some(raw) = value else {
            return Ok(None);
        };
        let Ok(ids) = serde_json::from_str::<Vec<i64>>(&raw) else {
            return Ok(None);
        };
        Ok(Some(ids))
    }

    /// 保存视图自定义歌曲顺序（JSON 数组）。
    pub fn save_custom_order(&self, key: &str, ids: &[i64]) -> Result<(), MusicError> {
        let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string());
        let now = now_unix_seconds();
        self.db.with_conn(|conn| -> Result<(), MusicError> {
            settings::set(conn, key, &json, now)
                .map_err(|e| MusicError::from(StorageError::from(e)))?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::MusicService;

    #[test]
    fn custom_order_roundtrip_and_invalid_value_falls_back() {
        let service = MusicService::in_memory().unwrap();
        let prefs = service.preferences();
        assert_eq!(prefs.load_custom_order(SETTING_LIBRARY_ORDER).unwrap(), None);
        prefs
            .save_custom_order(SETTING_LIBRARY_ORDER, &[3, 1, 2])
            .unwrap();
        assert_eq!(
            prefs.load_custom_order(SETTING_LIBRARY_ORDER).unwrap(),
            Some(vec![3, 1, 2])
        );
        prefs
            .save_custom_order(SETTING_FAVORITES_ORDER, &[])
            .unwrap();
        assert_eq!(
            prefs.load_custom_order(SETTING_FAVORITES_ORDER).unwrap(),
            Some(vec![])
        );
        service
            .db()
            .with_conn(|conn| -> Result<(), MusicError> {
                settings::set(conn, SETTING_LIBRARY_ORDER, "not-json", 1)
                    .map_err(|e| MusicError::from(StorageError::from(e)))?;
                Ok(())
            })
            .unwrap();
        assert_eq!(prefs.load_custom_order(SETTING_LIBRARY_ORDER).unwrap(), None);
    }
}
