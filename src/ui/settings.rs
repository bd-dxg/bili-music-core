use crate::platform::{
    GlobalHotKey, HotKeyConfig, action_from_index, action_label, parse_key_token,
};
use crate::ui::model::WorkerCommand;
use crate::ui::state::AppState;
use bili_music_core::music::AppPreferences;

impl AppState {
    pub(crate) fn apply_preferences(&mut self, prefs: &AppPreferences) {
        self.volume = prefs.volume.clamp(0.0, 1.0);
        self.mode = crate::ui::state::PlayMode::from_audio(prefs.play_mode);
        self.close_to_tray = prefs.close_to_tray;
        self.hotkeys = HotKeyConfig::from_json(&prefs.hotkeys_json);
        self.update_mode = prefs.update_mode;
    }

    pub(crate) fn open_settings(&mut self) {
        self.settings_open = true;
        self.hotkey_capturing = 0;
        self.hotkey_input.clear();
        self.settings_error.clear();
    }

    pub(crate) fn close_settings(&mut self) {
        self.settings_open = false;
        self.hotkey_capturing = 0;
        self.hotkey_input.clear();
        self.settings_error.clear();
    }

    pub(crate) fn set_close_to_tray_command(&mut self, to_tray: bool) -> Vec<WorkerCommand> {
        self.close_to_tray = to_tray;
        self.settings_error.clear();
        vec![WorkerCommand::SavePreferences {
            volume: None,
            play_mode: None,
            close_to_tray: Some(to_tray),
            hotkeys_json: None,
            update_mode: None,
        }]
    }

    /// 打开「导入数据」二次确认弹窗：提示会覆盖当前数据且导入前自动备份。
    pub(crate) fn request_import_data(&mut self, path: String) {
        self.close_settings();
        self.confirm_dialog = Some(crate::ui::model::ConfirmDialogState {
            action: crate::ui::model::ConfirmAction::ImportData { path },
            title: "导入数据".to_string(),
            message: "导入会覆盖当前的歌曲库、收藏、歌单、设置和播放历史（不包含缓存），且无法撤销；导入前会自动备份当前数据。确定继续吗？".to_string(),
            confirm_label: "覆盖导入".to_string(),
        });
    }

    pub(crate) fn begin_hotkey_capture(&mut self, index: i32) {
        if action_from_index(index).is_some() {
            self.hotkey_capturing = index;
            self.hotkey_input.clear();
            self.settings_error.clear();
        }
    }

    pub(crate) fn cancel_hotkey_capture(&mut self) {
        self.hotkey_capturing = 0;
        self.hotkey_input.clear();
    }

    /// 应用捕获的按键：校验支持范围与重复，返回新配置供持久化与平台更新。
    pub(crate) fn confirm_hotkey_capture(&mut self, input: &str) -> Option<HotKeyConfig> {
        let action = action_from_index(self.hotkey_capturing)?;
        let Some(vk) = parse_key_token(input) else {
            self.settings_error =
                "请输入单个字母或数字，或点击下方方向键".to_string();
            return None;
        };
        if self.hotkeys.conflicts_with(action, vk) {
            self.settings_error = "该按键已被其他全局热键占用".to_string();
            return None;
        }
        self.hotkeys.set_vk(action, vk);
        self.hotkey_capturing = 0;
        self.hotkey_input.clear();
        self.settings_error.clear();
        Some(self.hotkeys)
    }

    pub(crate) fn reset_hotkeys(&mut self) -> HotKeyConfig {
        self.hotkeys = HotKeyConfig::default();
        self.hotkey_capturing = 0;
        self.hotkey_input.clear();
        self.settings_error.clear();
        self.hotkeys
    }

    pub(crate) fn handle_preferences_saved(
        &mut self,
        result: &Result<(), crate::ui::model::UiError>,
    ) {
        if let Err(err) = result {
            self.settings_error = err.message.clone();
            self.set_error(err.message.clone());
        }
    }

    pub(crate) fn handle_hotkeys_updated(&mut self, failed: Vec<GlobalHotKey>) {
        if failed.is_empty() {
            if self.settings_error.starts_with("以下热键注册失败") {
                self.settings_error.clear();
            }
            return;
        }
        let names: Vec<&str> = failed.iter().map(|action| action_label(*action)).collect();
        self.settings_error = format!(
            "以下热键注册失败（可能被其他程序占用）：{}",
            names.join("、")
        );
    }

    pub(crate) fn hotkey_capture_title(&self) -> String {
        action_from_index(self.hotkey_capturing)
            .map(|action| format!("设置「{}」快捷键", action_label(action)))
            .unwrap_or_default()
    }

}
