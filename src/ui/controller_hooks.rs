use std::sync::atomic::Ordering;

use bili_music_core::cache::CacheCommand;
use bili_music_core::playback::PlaybackCommand;

use crate::MainWindow;
use crate::platform::HotKeyConfig;
use crate::ui::model::SearchCommand;

use super::UiController;

impl UiController {
    pub(crate) fn set_exit_on_close(&self, exit: bool) {
        self.exit_on_close.store(exit, Ordering::Relaxed);
    }

    pub(crate) fn update_hotkeys(&self, config: HotKeyConfig) {
        let platform = self
            .platform_slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(platform) = platform {
            platform.update_hotkeys(config);
        }
    }

    /// 退出前保存当前播放会话进度（发送到后台线程后按队列顺序处理）。
    pub(crate) fn persist_session_before_quit(&self) {
        self.with_state(|state| {
            let position = state.current_position_secs();
            state.queue_session_save(position);
        });
        self.flush_pending_worker();
    }

    pub(crate) fn apply_cache_command(&self, ui: &MainWindow, command: Option<CacheCommand>) {
        if let Some(command) = command {
            self.send_cache(vec![command]);
        }
        self.sync(ui);
    }

    pub(crate) fn apply_search_commands(&self, ui: &MainWindow, commands: Vec<SearchCommand>) {
        if let Some(connection) = self.search_connection.borrow().as_ref() {
            for command in commands {
                let _ = connection.0.send(command);
            }
        }
        self.sync(ui);
    }

    pub(crate) fn apply_playback_command(&self, ui: &MainWindow, command: Option<PlaybackCommand>) {
        if let Some(command) = command
            && let Some(playback) = self.playback.borrow().as_ref()
        {
            playback.send(command);
        }
        self.flush_pending_playback();
        self.flush_pending_worker();
        self.sync(ui);
    }

    /// 把状态层排队的播放命令（如确认清空队列）发送给播放控制器。
    pub(crate) fn flush_pending_playback(&self) {
        let commands = self.with_state(|state| state.take_pending_playback());
        if commands.is_empty() {
            return;
        }
        if let Some(playback) = self.playback.borrow().as_ref() {
            for command in commands {
                playback.send(command);
            }
        }
    }
}
