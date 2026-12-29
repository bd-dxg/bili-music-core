use std::time::Duration;
use std::time::Instant;

use crate::ui::model::UiSong;
use crate::ui::state::{AppState, PlayMode};
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};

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
        Some(PlaybackCommand::SetVolume(ratio))
    }

    pub(crate) fn cycle_mode_command(&mut self) -> Option<PlaybackCommand> {
        self.mode = self.mode.next();
        Some(PlaybackCommand::SetMode(self.mode.to_audio()))
    }

    pub(crate) fn select_queue_song_command(&mut self, song_id: i64) -> Option<PlaybackCommand> {
        self.suspend_resume_position = None;
        let index = self
            .playback_queue
            .iter()
            .position(|item| item.song_id == song_id)?;
        Some(PlaybackCommand::PlayIndex(index))
    }

    pub(crate) fn handle_playback_event(&mut self, event: PlaybackEvent) {
        match event {
            PlaybackEvent::Queue(snapshot) => self.apply_queue_snapshot(snapshot),
            PlaybackEvent::State(status) => {
                self.set_playback_status(status);
                if status == PlaybackStatus::Stopped {
                    self.progress = 0.0;
                }
            }
            PlaybackEvent::Progress {
                position_secs,
                duration_secs,
            } => {
                self.progress = if duration_secs > 0.0 {
                    (position_secs / duration_secs).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
            }
            PlaybackEvent::Error { message } => {
                self.set_error(message);
            }
        }
    }

    fn set_playback_status(&mut self, status: PlaybackStatus) {
        self.playback_status = status;
        self.playing = status == PlaybackStatus::Playing;
    }

    fn apply_queue_snapshot(&mut self, snapshot: QueueSnapshot) {
        self.playback_queue = snapshot.items;
        self.playback_current_index = snapshot.current_index;
        self.mode = PlayMode::from_audio(snapshot.mode);
        self.volume = snapshot.volume;
        self.set_playback_status(snapshot.status);
        let Some(item) = self.playback_current_item().cloned() else {
            return;
        };
        let favorite = self.known_favorite(&item);
        let same_song = self
            .current_song
            .as_ref()
            .is_some_and(|song| song.id == item.song_id);
        if same_song {
            if let Some(song) = self.current_song.as_mut() {
                song.bvid = item.bvid;
                song.cid = item.cid;
                song.title = item.title;
                song.artist = item.artist;
                song.duration = item.duration;
                song.favorite = favorite;
                song.accent = item.accent;
                song.cover = item.cover;
            }
        } else {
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
            });
            self.progress = 0.0;
        }
    }

    fn known_favorite(&self, item: &PlaybackItem) -> bool {
        if let Some(song) = self.songs.iter().find(|song| song.id == item.song_id) {
            return song.favorite;
        }
        if let Some(song) = self
            .current_song
            .as_ref()
            .filter(|song| song.id == item.song_id)
        {
            return song.favorite;
        }
        item.favorite
    }
}
