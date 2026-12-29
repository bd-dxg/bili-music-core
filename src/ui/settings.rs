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
        self.autostart = prefs.autostart;
        self.hotkeys = HotKeyConfig::from_json(&prefs.hotkeys_json);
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
            autostart: None,
            hotkeys_json: None,
        }]
    }

    pub(crate) fn toggle_autostart_command(&mut self) -> Vec<WorkerCommand> {
        if self.pending_autostart.is_some() {
            return Vec::new();
        }
        let desired = !self.autostart;
        self.pending_autostart = Some(desired);
        self.settings_error.clear();
        vec![WorkerCommand::SavePreferences {
            volume: None,
            play_mode: None,
            close_to_tray: None,
            autostart: Some(desired),
            hotkeys_json: None,
        }]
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
        match result {
            Ok(()) => {
                if let Some(desired) = self.pending_autostart.take() {
                    self.autostart = desired;
                }
            }
            Err(err) => {
                self.pending_autostart = None;
                self.settings_error = err.message.clone();
                self.set_error(err.message.clone());
            }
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
