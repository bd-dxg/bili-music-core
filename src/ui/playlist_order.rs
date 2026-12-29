use crate::ui::model::{ActiveView, OrderView, UiError, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    /// 歌曲列表拖拽重排：歌单/音乐库/我喜欢的均支持（未搜索、非批量模式、非最近播放）。
    pub(crate) fn reorder_songs_command(
        &mut self,
        from: usize,
        to: usize,
    ) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal()
            || self.bulk_mode
            || !self.search_text.trim().is_empty()
        {
            return Vec::new();
        }
        let len = self.songs.len();
        if from >= len || to >= len || from == to {
            return Vec::new();
        }
        match self.active_view {
            ActiveView::Playlist(playlist_id) => vec![WorkerCommand::MovePlaylistSong {
                playlist_id,
                from_index: from,
                to_index: to,
            }],
            ActiveView::Library => vec![WorkerCommand::MoveLibrarySong {
                from_index: from,
                to_index: to,
            }],
            ActiveView::Favorites => vec![WorkerCommand::MoveFavoriteSong {
                from_index: from,
                to_index: to,
            }],
            ActiveView::History => Vec::new(),
        }
    }

    pub(crate) fn handle_playlist_songs_moved(
        &mut self,
        playlist_id: i64,
        result: Result<(), UiError>,
    ) -> Vec<WorkerCommand> {
        let in_view = matches!(
            self.active_view,
            ActiveView::Playlist(id) if id == playlist_id
        );
        match result {
            Ok(()) => {
                self.clear_notice();
                let mut commands = Vec::new();
                if in_view && let Some(command) = self.view_loading_command() {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                commands
            }
            Err(err) => {
                self.set_error(err.message);
                if in_view {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    pub(crate) fn handle_view_order_moved(
        &mut self,
        view: OrderView,
        result: Result<(), UiError>,
    ) -> Vec<WorkerCommand> {
        let in_view = matches!(
            (view, self.active_view),
            (OrderView::Library, ActiveView::Library)
                | (OrderView::Favorites, ActiveView::Favorites)
        );
        match result {
            Ok(()) => {
                self.clear_notice();
                if in_view {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            Err(err) => {
                self.set_error(err.message);
                if in_view {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }
}
