use bili_music_core::music::DeletedSong;

use crate::ui::model::{ActiveView, PlaylistDialogMode, PlaylistMeta, UiError, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn handle_playlist_created(
        &mut self,
        result: Result<PlaylistMeta, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(meta) => {
                self.upsert_playlist_meta(meta.clone());
                if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == meta.id) {
                    playlist.song_count = 0;
                }
                self.playlist_dialog = None;
                self.playlist_dialog_error.clear();
                self.clear_notice();
                self.exit_bulk_mode();
                self.active_view = ActiveView::Playlist(meta.id);
                self.songs.clear();
                self.total_songs = 0;
                self.selected_id = None;
                self.loading_more = false;
                let mut commands = Vec::new();
                if let Some(command) = self.view_loading_command() {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                commands
            }
            Err(err) => {
                if self.playlist_dialog.is_some() {
                    self.playlist_dialog_error = err.message;
                } else {
                    self.set_error(err.message);
                }
                Vec::new()
            }
        }
    }

    pub(crate) fn handle_playlist_updated(
        &mut self,
        result: Result<PlaylistMeta, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(meta) => {
                self.upsert_playlist_meta(meta.clone());
                if matches!(
                    self.playlist_dialog_mode(),
                    Some(PlaylistDialogMode::Edit { id }) if id == meta.id
                ) {
                    self.playlist_dialog = None;
                    self.playlist_dialog_error.clear();
                }
                self.clear_notice();
                self.playlists_command().into_iter().collect()
            }
            Err(err) => {
                if self.playlist_dialog.is_some() {
                    self.playlist_dialog_error = err.message;
                } else {
                    self.set_error(err.message);
                }
                Vec::new()
            }
        }
    }

    pub(crate) fn handle_playlist_deleted(
        &mut self,
        playlist_id: i64,
        deleted_songs: Vec<DeletedSong>,
        result: Result<(), UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(()) => {
                let has_deleted = !deleted_songs.is_empty();
                self.cleanup_deleted_songs(&deleted_songs);
                self.playlists.retain(|playlist| playlist.id != playlist_id);
                let mut commands = Vec::new();
                let in_view = matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                );
                if in_view {
                    self.exit_bulk_mode();
                    self.active_view = ActiveView::Library;
                    self.songs.clear();
                    self.total_songs = 0;
                    self.selected_id = None;
                    self.loading_more = false;
                }
                if (in_view || has_deleted)
                    && let Some(command) = self.view_loading_command()
                {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                self.clear_notice();
                commands
            }
            Err(err) => {
                self.set_error(err.message);
                self.playlists_command().into_iter().collect()
            }
        }
    }
}
