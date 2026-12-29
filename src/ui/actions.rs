use crate::ui::model::{ActiveView, ConfirmDialogState, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn navigate_library(&mut self) -> Vec<WorkerCommand> {
        self.switch_view(ActiveView::Library)
    }

    pub(crate) fn navigate_favorites(&mut self) -> Vec<WorkerCommand> {
        self.switch_view(ActiveView::Favorites)
    }

    pub(crate) fn navigate_history(&mut self) -> Vec<WorkerCommand> {
        self.switch_view(ActiveView::History)
    }

    pub(crate) fn request_clear_history(&mut self) {
        if self.blocked_by_fatal() {
            return;
        }
        self.confirm_dialog = Some(ConfirmDialogState {
            action: crate::ui::model::ConfirmAction::ClearHistory,
            title: "清空播放历史".to_string(),
            message: "确定要清空全部播放历史吗？清空后无法恢复。".to_string(),
            confirm_label: "清空历史".to_string(),
        });
    }

    pub(crate) fn select_playlist(&mut self, playlist_id: i64) -> Vec<WorkerCommand> {
        if !self.playlists.iter().any(|p| p.id == playlist_id) {
            return Vec::new();
        }
        self.switch_view(ActiveView::Playlist(playlist_id))
    }

    fn switch_view(&mut self, view: ActiveView) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        self.active_view = view;
        self.exit_bulk_mode();
        self.search_text.clear();
        self.songs.clear();
        self.total_songs = 0;
        self.selected_id = None;
        self.last_song_click = None;
        self.loading_more = false;
        self.view_loading_command().into_iter().collect()
    }

    pub(crate) fn edit_search(&mut self, query: &str) {
        self.search_text = query.to_string();
    }

    pub(crate) fn request_search_refresh(&mut self) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        self.view_loading_command().into_iter().collect()
    }

    pub(crate) fn load_more(&mut self) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        self.load_more_command().into_iter().collect()
    }

    pub(crate) fn request_toggle_favorite(&mut self, song_id: i64) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        let current = self
            .songs
            .iter()
            .find(|song| song.id == song_id)
            .map(|song| song.favorite)
            .or_else(|| {
                self.current_song
                    .as_ref()
                    .filter(|song| song.id == song_id)
                    .map(|song| song.favorite)
            });
        let Some(favorite) = current else {
            self.set_error("歌曲不存在，请刷新后重试");
            return Vec::new();
        };
        vec![WorkerCommand::SetFavorite {
            song_id,
            favorite: !favorite,
        }]
    }

    pub(crate) fn request_toggle_current_favorite(&mut self) -> Vec<WorkerCommand> {
        match self.current_song.as_ref() {
            Some(song) => self.request_toggle_favorite(song.id),
            None => Vec::new(),
        }
    }
}
