use std::time::Instant;

use crate::ui::model::{
    ActiveView, AddDialogState, ConfirmDialogState, PlaylistDialogMode, PlaylistDialogState,
    SearchDialogState, SongActionsState, UiError, UiPlaylist, UiSong, WorkerCommand,
};
use bili_music_core::cache::{CacheCommand, CacheEntryStatus, CacheKey, DEFAULT_LIMIT_BYTES};
use bili_music_core::playback::{PlaybackItem, PlaybackStatus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub text: String,
    pub is_error: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayMode {
    Sequential,
    RepeatOne,
    RepeatAll,
    Shuffle,
}

impl PlayMode {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Sequential => Self::RepeatOne,
            Self::RepeatOne => Self::RepeatAll,
            Self::RepeatAll => Self::Shuffle,
            Self::Shuffle => Self::Sequential,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sequential => "顺序播放",
            Self::RepeatOne => "单曲循环",
            Self::RepeatAll => "列表循环",
            Self::Shuffle => "随机播放",
        }
    }

    pub(crate) fn to_audio(self) -> bili_music_core::queue::PlayMode {
        match self {
            Self::Sequential => bili_music_core::queue::PlayMode::Sequential,
            Self::RepeatOne => bili_music_core::queue::PlayMode::RepeatOne,
            Self::RepeatAll => bili_music_core::queue::PlayMode::RepeatAll,
            Self::Shuffle => bili_music_core::queue::PlayMode::Shuffle,
        }
    }

    pub(crate) fn from_audio(mode: bili_music_core::queue::PlayMode) -> Self {
        match mode {
            bili_music_core::queue::PlayMode::Sequential => Self::Sequential,
            bili_music_core::queue::PlayMode::RepeatOne => Self::RepeatOne,
            bili_music_core::queue::PlayMode::RepeatAll => Self::RepeatAll,
            bili_music_core::queue::PlayMode::Shuffle => Self::Shuffle,
        }
    }
}

pub(crate) struct AppState {
    pub(crate) active_view: ActiveView,
    pub(crate) search_text: String,
    pub(crate) songs: Vec<UiSong>,
    pub(crate) total_songs: u64,
    pub(crate) playlists: Vec<UiPlaylist>,
    pub(crate) selected_id: Option<i64>,
    pub(crate) current_song: Option<UiSong>,
    pub(crate) playing: bool,
    pub(crate) progress: f32,
    pub(crate) volume: f32,
    pub(crate) mode: PlayMode,
    pub(crate) playback_queue: Vec<PlaybackItem>,
    pub(crate) playback_current_index: Option<usize>,
    pub(crate) playback_status: PlaybackStatus,
    pub(crate) suspend_resume_position: Option<f64>,
    pub(crate) last_song_click: Option<(i64, Instant)>,
    pub(crate) view_loading: bool,
    pub(crate) loading_more: bool,
    pub(crate) fatal_error: Option<String>,
    pub(crate) notice: Option<Notice>,
    pub(crate) playlist_dialog: Option<PlaylistDialogState>,
    pub(crate) playlist_dialog_error: String,
    pub(crate) confirm_dialog: Option<ConfirmDialogState>,
    pub(crate) song_actions: Option<SongActionsState>,
    pub(crate) add_dialog: Option<AddDialogState>,
    pub(crate) search_dialog: Option<SearchDialogState>,
    pub(crate) covers: crate::ui::cover::CoverState,
    pub(crate) cache_enabled: bool,
    pub(crate) cache_consent_prompt: bool,
    pub(crate) cache_dialog_open: bool,
    pub(crate) cache_used_bytes: i64,
    pub(crate) cache_limit_bytes: i64,
    pub(crate) cache_ready_count: i64,
    pub(crate) cache_failed_count: i64,
    pub(crate) cache_status_map: std::collections::HashMap<CacheKey, CacheEntryStatus>,
    pub(crate) light_theme: bool,
    pub(crate) pending_cache: Vec<CacheCommand>,
    token_counter: u64,
    view_token: u64,
    playlists_token: u64,
}

impl AppState {
    pub(crate) fn new() -> Self {
        Self {
            active_view: ActiveView::Library,
            search_text: String::new(),
            songs: Vec::new(),
            total_songs: 0,
            playlists: Vec::new(),
            selected_id: None,
            current_song: None,
            playing: false,
            progress: 0.0,
            volume: 0.7,
            mode: PlayMode::RepeatAll,
            playback_queue: Vec::new(),
            playback_current_index: None,
            playback_status: PlaybackStatus::Stopped,
            suspend_resume_position: None,
            last_song_click: None,
            view_loading: true,
            loading_more: false,
            fatal_error: None,
            notice: None,
            playlist_dialog: None,
            playlist_dialog_error: String::new(),
            confirm_dialog: None,
            song_actions: None,
            add_dialog: None,
            search_dialog: None,
            covers: crate::ui::cover::CoverState::default(),
            cache_enabled: false,
            cache_consent_prompt: false,
            cache_dialog_open: false,
            cache_used_bytes: 0,
            cache_limit_bytes: DEFAULT_LIMIT_BYTES,
            cache_ready_count: 0,
            cache_failed_count: 0,
            cache_status_map: std::collections::HashMap::new(),
            light_theme: false,
            pending_cache: Vec::new(),
            token_counter: 0,
            view_token: 0,
            playlists_token: 0,
        }
    }

    pub(crate) fn next_token(&mut self) -> u64 {
        self.token_counter += 1;
        self.token_counter
    }

    pub(crate) fn view_token(&self) -> u64 {
        self.view_token
    }

    pub(crate) fn playlists_token(&self) -> u64 {
        self.playlists_token
    }

    pub(crate) fn set_error(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice {
            text: message.into(),
            is_error: true,
        });
    }

    pub(crate) fn set_success(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice {
            text: message.into(),
            is_error: false,
        });
    }

    pub(crate) fn clear_notice(&mut self) {
        self.notice = None;
    }

    pub(crate) fn blocked_by_fatal(&mut self) -> bool {
        if self.fatal_error.is_some() {
            self.set_error("音乐库不可用，请重启应用后重试");
            true
        } else {
            false
        }
    }

    pub(crate) fn has_more(&self) -> bool {
        (self.songs.len() as u64) < self.total_songs
    }

    pub(crate) fn select_song(&mut self, song_id: i64) {
        let Some(song) = self.songs.iter().find(|s| s.id == song_id).cloned() else {
            return;
        };
        self.selected_id = Some(song_id);
        if !self.playback_status.is_active() {
            self.current_song = Some(song);
            self.progress = 0.0;
        }
    }

    pub(crate) fn load_fatal(&mut self, err: UiError) {
        self.fatal_error = Some(err.message.clone());
        self.view_loading = false;
        self.loading_more = false;
        self.songs.clear();
        self.total_songs = 0;
        self.playlists.clear();
        self.playback_queue.clear();
        self.playback_current_index = None;
        self.playback_status = PlaybackStatus::Stopped;
        self.suspend_resume_position = None;
        self.playing = false;
        self.progress = 0.0;
        self.selected_id = None;
        self.current_song = None;
        self.playlist_dialog = None;
        self.confirm_dialog = None;
        self.song_actions = None;
        self.add_dialog = None;
        self.search_dialog = None;
        self.set_error(err.message);
    }

    pub(crate) fn view_loading_command(&mut self) -> Option<WorkerCommand> {
        if self.fatal_error.is_some() {
            return None;
        }
        let token = self.next_token();
        self.view_token = token;
        self.view_loading = true;
        self.loading_more = false;
        Some(WorkerCommand::LoadView {
            token,
            view: self.active_view,
            query: self.search_text.clone(),
            offset: 0,
            append: false,
        })
    }

    pub(crate) fn load_more_command(&mut self) -> Option<WorkerCommand> {
        if self.fatal_error.is_some() || self.view_loading || self.loading_more || !self.has_more()
        {
            return None;
        }
        let token = self.next_token();
        self.view_token = token;
        self.loading_more = true;
        let offset = u32::try_from(self.songs.len()).unwrap_or(u32::MAX);
        Some(WorkerCommand::LoadView {
            token,
            view: self.active_view,
            query: self.search_text.clone(),
            offset,
            append: true,
        })
    }

    pub(crate) fn playlists_command(&mut self) -> Option<WorkerCommand> {
        if self.fatal_error.is_some() {
            return None;
        }
        let token = self.next_token();
        self.playlists_token = token;
        Some(WorkerCommand::LoadPlaylists { token })
    }

    pub(crate) fn playlist_dialog_mode(&self) -> Option<PlaylistDialogMode> {
        self.playlist_dialog.as_ref().map(|d| d.mode.clone())
    }

    pub(crate) fn take_pending_cache(&mut self) -> Vec<CacheCommand> {
        std::mem::take(&mut self.pending_cache)
    }

    #[cfg(test)]
    pub(crate) fn seed_songs_for_tests(&mut self, songs: Vec<UiSong>) {
        self.fatal_error = None;
        self.view_loading = false;
        self.total_songs = songs.len() as u64;
        self.songs = songs;
        if self.current_song.is_none()
            && let Some(first) = self.songs.first().cloned()
        {
            self.selected_id = Some(first.id);
            self.current_song = Some(first);
        }
    }
}
