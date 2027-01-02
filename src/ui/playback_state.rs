use std::time::Duration;
use std::time::Instant;

use crate::ui::model::{UiSong, WorkerCommand};
use crate::ui::state::AppState;
use bili_music_core::music::preferences::play_mode_key;
use bili_music_core::playback::{PlaybackCommand, PlaybackItem, PlaybackStatus};

#[path = "playback_events.rs"]
mod events;

impl AppState {
    pub(crate) fn playback_current_item(&self) -> Option<&PlaybackItem> {
        self.playback_current_index
            .and_then(|index| self.playback_queue.get(index))
    }

    pub(crate) fn playback_current_song_id(&self) -> Option<i64> {
        self.playback_current_item().map(|item| item.song_id)
    }

    fn selected_view_index(&self) -> Option<usize> {
        let selected = self.selected_id?;
        self.songs.iter().position(|song| song.id == selected)
    }

    fn build_play_items(&self) -> Vec<PlaybackItem> {
        self.songs
            .iter()
            .map(|song| PlaybackItem {
                song_id: song.id,
                bvid: song.bvid.clone(),
                cid: song.cid,
                title: song.title.clone(),
                artist: song.artist.clone(),
                duration: song.duration,
                favorite: song.favorite,
                accent: song.accent,
                cover: song.cover.clone(),
            })
            .collect()
    }

    pub(crate) fn toggle_play_command(&mut self) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        if self.playback_status.is_active() {
            return Some(PlaybackCommand::TogglePlay);
        }
        if self.playback_status == PlaybackStatus::Error
            && self.playback_current_song_id().is_some()
        {
            return Some(PlaybackCommand::TogglePlay);
        }
        // 试听结束（或出错）后停留在试听歌曲：播放键重播试听，不回到选中歌曲或恢复会话。
        if self.preview.is_some()
            && matches!(
                self.playback_status,
                PlaybackStatus::Stopped | PlaybackStatus::Error
            )
        {
            self.restored_playback = None;
            return Some(PlaybackCommand::TogglePlay);
        }
        if let Some(restored) = self.restored_playback.take()
            && !restored.items.is_empty()
        {
            let index = restored.current_index.min(restored.items.len() - 1);
            let item = restored.items[index].clone();
            let favorite = self.known_favorite(&item);
            self.current_song = Some(UiSong {
                id: item.song_id,
                bvid: item.bvid,
                cid: item.cid,
                title: item.title,
                artist: item.artist,
                duration: item.duration,
                favorite,
                accent: item.accent,
                cover: item.cover,
                cache_status: None,
                page: None,
            });
            return Some(PlaybackCommand::PlayQueueAt {
                items: restored.items,
                start_index: index,
                position_secs: restored.position_secs,
            });
        }
        if let Some(index) = self.selected_view_index() {
            return Some(PlaybackCommand::PlayQueue {
                items: self.build_play_items(),
                start_index: index,
            });
        }
        if !self.songs.is_empty() {
            return Some(PlaybackCommand::PlayQueue {
                items: self.build_play_items(),
                start_index: 0,
            });
        }
        if self.playback_current_song_id().is_some() {
            return Some(PlaybackCommand::TogglePlay);
        }
        None
    }

    /// 双击列表歌曲：以当前视图歌曲重建队列并从该歌曲开始播放。
    pub(crate) fn play_song_command(&mut self, song_id: i64) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        self.restored_playback = None;
        let index = self.songs.iter().position(|song| song.id == song_id)?;
        Some(PlaybackCommand::PlayQueue {
            items: self.build_play_items(),
            start_index: index,
        })
    }

    /// 列表单击保持选中；同一歌曲在 450ms 内再次单击视为双击并立即播放。
    pub(crate) fn clicked_song(&mut self, song_id: i64) -> Option<PlaybackCommand> {
        const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(450);
        if !self.songs.iter().any(|song| song.id == song_id) {
            return None;
        }
        if self.bulk_mode {
            self.toggle_bulk_song(song_id);
            return None;
        }
        let now = Instant::now();
        let is_double = self
            .last_song_click
            .is_some_and(|(id, at)| id == song_id && now.duration_since(at) <= DOUBLE_CLICK_WINDOW);
        self.last_song_click = if is_double {
            None
        } else {
            Some((song_id, now))
        };
        self.select_song(song_id);
        if is_double {
            self.play_song_command(song_id)
        } else {
            None
        }
    }

    pub(crate) fn play_next_command(&mut self) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        self.restored_playback = None;
        if self.playback_queue.is_empty() {
            let items = self.build_play_items();
            if items.is_empty() {
                return None;
            }
            let start_index = self.selected_view_index().unwrap_or(0);
            return Some(PlaybackCommand::PlayQueue { items, start_index });
        }
        Some(PlaybackCommand::Next)
    }

    pub(crate) fn play_prev_command(&mut self) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        self.restored_playback = None;
        if self.playback_queue.is_empty() {
            let items = self.build_play_items();
            if items.is_empty() {
                return None;
            }
            let start_index = self.selected_view_index().unwrap_or(0);
            return Some(PlaybackCommand::PlayQueue { items, start_index });
        }
        Some(PlaybackCommand::Previous)
    }

    pub(crate) fn seek_command(&mut self, ratio: f32) -> Option<PlaybackCommand> {
        if !ratio.is_finite() || !self.playback_status.is_active() {
            return None;
        }
        let ratio = ratio.clamp(0.0, 1.0);
        let duration = self
            .playback_current_item()
            .map(|item| item.duration)
            .or_else(|| self.current_song.as_ref().map(|song| song.duration))?;
        if duration <= 0 {
            return None;
        }
        self.progress = ratio;
        Some(PlaybackCommand::Seek {
            secs: f64::from(ratio) * duration as f64,
        })
    }

    pub(crate) fn set_volume_command(&mut self, ratio: f32) -> Option<PlaybackCommand> {
        if !ratio.is_finite() {
            return None;
        }
        let ratio = ratio.clamp(0.0, 1.0);
        self.volume = ratio;
        self.pending_worker.push(WorkerCommand::SavePreferences {
            volume: Some(ratio),
            play_mode: None,
            close_to_tray: None,
            hotkeys_json: None,
            update_mode: None,
        });
        Some(PlaybackCommand::SetVolume(ratio))
    }

    pub(crate) fn cycle_mode_command(&mut self) -> Option<PlaybackCommand> {
        self.mode = self.mode.next();
        self.pending_worker.push(WorkerCommand::SavePreferences {
            volume: None,
            play_mode: Some(play_mode_key(self.mode.to_audio()).to_string()),
            close_to_tray: None,
            hotkeys_json: None,
            update_mode: None,
        });
        Some(PlaybackCommand::SetMode(self.mode.to_audio()))
    }

    pub(crate) fn select_queue_song_command(&mut self, song_id: i64) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        self.restored_playback = None;
        let index = self
            .playback_queue
            .iter()
            .position(|item| item.song_id == song_id)?;
        Some(PlaybackCommand::PlayIndex(index))
    }

    /// 退出前保存当前播放会话进度。
    pub(crate) fn queue_session_save(&mut self, position_secs: f64) {
        self.push_session_save(position_secs);
    }

}
