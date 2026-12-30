//! 设置弹窗“关于与更新”区的状态与文案。

use bili_music_core::update::UpdateMode;

use crate::ui::model::{UpdateEvent, WorkerCommand};
use crate::ui::state::AppState;

/// 更新流程在界面上的状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateStatus {
    /// 尚未检查。
    Idle,
    /// 正在检查（后台线程）。
    Checking,
    /// 已是最新版本。
    UpToDate,
    /// 发现新版本（仅提示模式，不自动下载）。
    Available { version: String, notes: String },
    /// 正在后台下载，`0..=100`。
    Downloading { version: String, percent: u8 },
    /// 已下载暂存，等待退出程序时安装（下次启动生效）。
    Staged { version: String },
    /// 检查或下载失败。
    Failed(String),
}

fn update_mode_from_index(index: i32) -> Option<UpdateMode> {
    match index {
        0 => Some(UpdateMode::Off),
        1 => Some(UpdateMode::Notify),
        2 => Some(UpdateMode::Silent),
        _ => None,
    }
}

pub(crate) fn update_mode_index(mode: UpdateMode) -> i32 {
    match mode {
        UpdateMode::Off => 0,
        UpdateMode::Notify => 1,
        UpdateMode::Silent => 2,
    }
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    format!("{}…", prefix.trim_end())
}

pub(crate) fn update_status_text(mode: UpdateMode, status: &UpdateStatus) -> String {
    if mode == UpdateMode::Off {
        return "自动更新已关闭".to_string();
    }
    match status {
        UpdateStatus::Idle => "尚未检查更新".to_string(),
        UpdateStatus::Checking => "正在检查更新…".to_string(),
        UpdateStatus::UpToDate => "当前已是最新版本".to_string(),
        UpdateStatus::Available { version, notes } => {
            let head = if mode == UpdateMode::Notify {
                format!("发现新版本 v{version}（仅提示模式，不自动下载）")
            } else {
                format!("发现新版本 v{version}")
            };
            let trimmed = notes.trim();
            if trimmed.is_empty() {
                head
            } else {
                format!("{head}：{}", truncate_text(trimmed, 120))
            }
        }
        UpdateStatus::Downloading { version, percent } => {
            format!("正在下载 v{version}：{percent}%")
        }
        UpdateStatus::Staged { version } => {
            format!("v{version} 已下载，将在退出程序时自动安装，下次启动生效")
        }
        UpdateStatus::Failed(message) => format!("更新失败：{}", truncate_text(message, 120)),
    }
}

pub(crate) fn update_check_label(status: &UpdateStatus) -> &'static str {
    match status {
        UpdateStatus::Checking => "检查中…",
        UpdateStatus::Downloading { .. } => "下载中…",
        UpdateStatus::Failed(_) => "重试",
        _ => "检查更新",
    }
}

pub(crate) fn update_check_enabled(mode: UpdateMode, status: &UpdateStatus) -> bool {
    mode != UpdateMode::Off
        && !matches!(
            status,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        )
}

impl AppState {
    pub(crate) fn update_mode_index(&self) -> i32 {
        update_mode_index(self.update_mode)
    }

    pub(crate) fn current_version_text(&self) -> String {
        format!("当前版本 v{}", env!("CARGO_PKG_VERSION"))
    }

    pub(crate) fn update_status_text(&self) -> String {
        update_status_text(self.update_mode, &self.update_status)
    }

    pub(crate) fn update_check_label(&self) -> String {
        update_check_label(&self.update_status).to_string()
    }

    pub(crate) fn update_check_enabled(&self) -> bool {
        update_check_enabled(self.update_mode, &self.update_status)
    }

    /// 切换更新模式并返回保存偏好的命令。
    pub(crate) fn set_update_mode_command(&mut self, index: i32) -> Vec<WorkerCommand> {
        let Some(mode) = update_mode_from_index(index) else {
            return Vec::new();
        };
        if self.update_mode == mode {
            return Vec::new();
        }
        self.update_mode = mode;
        if mode == UpdateMode::Off {
            self.update_status = UpdateStatus::Idle;
        }
        vec![WorkerCommand::SavePreferences {
            volume: None,
            play_mode: None,
            close_to_tray: None,
            hotkeys_json: None,
            update_mode: Some(mode),
        }]
    }

    /// 用户点击“检查更新”：关闭模式下不可用，检查/下载中禁止重入。
    pub(crate) fn request_manual_update_check(&mut self) -> Option<UpdateMode> {
        if self.update_mode == UpdateMode::Off
            || matches!(
                self.update_status,
                UpdateStatus::Checking | UpdateStatus::Downloading { .. }
            )
        {
            return None;
        }
        self.update_status = UpdateStatus::Checking;
        Some(self.update_mode)
    }

    /// 启动后一次性延迟检查：仅在未关闭且尚未检查时触发。
    pub(crate) fn request_startup_update_check(&mut self) -> Option<UpdateMode> {
        if self.update_mode == UpdateMode::Off || self.update_status != UpdateStatus::Idle {
            return None;
        }
        self.update_status = UpdateStatus::Checking;
        Some(self.update_mode)
    }

    pub(crate) fn handle_update_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::UpToDate => self.update_status = UpdateStatus::UpToDate,
            UpdateEvent::Available { version, notes } => {
                self.update_status = UpdateStatus::Available { version, notes };
            }
            UpdateEvent::Downloading { version, percent } => {
                self.update_status = UpdateStatus::Downloading { version, percent };
            }
            UpdateEvent::Staged { version } => {
                self.update_status = UpdateStatus::Staged { version };
            }
            UpdateEvent::Failed(message) => {
                self.update_status = UpdateStatus::Failed(message);
            }
        }
    }
}
