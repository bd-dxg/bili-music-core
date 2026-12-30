use std::collections::HashSet;

use crate::ui::model::{ActiveView, UiError, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn handle_song_deleted(
        &mut self,
        song_id: i64,
        result: Result<(), UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(()) => {
                let key = self
                    .songs
                    .iter()
                    .find(|song| song.id == song_id)
                    .or_else(|| self.current_song.as_ref().filter(|song| song.id == song_id))
                    .map(|song| bili_music_core::cache::CacheKey::new(song.bvid.clone(), song.cid));
                if let Some(key) = key {
                    self.pending_cache
                        .push(bili_music_core::cache::CacheCommand::RemoveKeys(vec![key]));
                }
                let before = self.songs.len();
                self.songs.retain(|song| song.id != song_id);
                self.bulk_selected.remove(&song_id);
                if self.songs.len() < before {
                    self.total_songs = self.total_songs.saturating_sub(1);
                }
                if self.selected_id == Some(song_id) {
                    self.selected_id = None;
                }
                if self
                    .current_song
                    .as_ref()
                    .is_some_and(|song| song.id == song_id)
                    && self.playback_current_song_id() != Some(song_id)
                {
                    self.current_song = None;
                }
                let mut commands = Vec::new();
                if let Some(command) = self.view_loading_command() {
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
                self.view_loading_command().into_iter().collect()
            }
        }
    }

    pub(crate) fn handle_songs_added(
        &mut self,
        playlist_id: i64,
        song_ids: Vec<i64>,
        result: Result<usize, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(count) => {
                if self.is_favorites_playlist(playlist_id) {
                    self.apply_favorite_flag(&song_ids, true);
                }
                if count > 0 {
                    self.pending_cache
                        .push(bili_music_core::cache::CacheCommand::EnqueueSongIds(
                            song_ids,
                        ));
                }
                if self
                    .add_dialog
                    .as_ref()
                    .is_some_and(|d| d.playlist_id == playlist_id)
                {
                    self.add_dialog = None;
                }
                if count > 0 {
                    self.set_success(format!("已添加 {count} 首歌曲"));
                } else {
                    self.clear_notice();
                }
                let mut commands = Vec::new();
                if matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                ) && let Some(command) = self.view_loading_command()
                {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                commands
            }
            Err(err) => {
                if let Some(dialog) = self.add_dialog.as_mut()
                    && dialog.playlist_id == playlist_id
                {
                    dialog.submitting = false;
                    dialog.error = err.message;
                } else {
                    self.set_error(err.message);
                }
                Vec::new()
            }
        }
    }

    pub(crate) fn handle_song_removed(
        &mut self,
        playlist_id: i64,
        song_id: i64,
        result: Result<bool, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(removed) => {
                if removed {
                    if self.is_favorites_playlist(playlist_id) {
                        self.apply_favorite_flag(&[song_id], false);
                    }
                    if matches!(
                        self.active_view,
                        ActiveView::Playlist(id) if id == playlist_id
                    ) {
                        let before = self.songs.len();
                        self.songs.retain(|song| song.id != song_id);
                        if self.songs.len() < before {
                            self.total_songs = self.total_songs.saturating_sub(1);
                        }
                        if self.selected_id == Some(song_id) {
                            self.selected_id = None;
                        }
                    }
                    let mut commands = Vec::new();
                    if matches!(
                        self.active_view,
                        ActiveView::Playlist(id) if id == playlist_id
                    ) && let Some(command) = self.view_loading_command()
                    {
                        commands.push(command);
                    }
                    if let Some(command) = self.playlists_command() {
                        commands.push(command);
                    }
                    self.clear_notice();
                    commands
                } else {
                    self.clear_notice();
                    Vec::new()
                }
            }
            Err(err) => {
                self.set_error(err.message);
                if matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                ) {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    pub(crate) fn handle_songs_removed(
        &mut self,
        playlist_id: i64,
        song_ids: Vec<i64>,
        result: Result<usize, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(removed) => {
                let in_view = matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                );
                if removed > 0 && self.is_favorites_playlist(playlist_id) {
                    self.apply_favorite_flag(&song_ids, false);
                }
                if removed > 0 && in_view {
                    self.songs.retain(|song| !song_ids.contains(&song.id));
                    self.total_songs = self.total_songs.saturating_sub(removed as u64);
                    if self.selected_id.is_some_and(|id| song_ids.contains(&id)) {
                        self.selected_id = None;
                    }
                }
                self.bulk_selected.retain(|id| !song_ids.contains(id));
                let mut commands = Vec::new();
                if in_view && let Some(command) = self.view_loading_command() {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                if removed > 0 {
                    self.set_success(format!("已从歌单移除 {removed} 首歌曲"));
                } else {
                    self.clear_notice();
                }
                commands
            }
            Err(err) => {
                self.set_error(err.message);
                if matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                ) {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    pub(crate) fn handle_add_candidates_loaded(
        &mut self,
        token: u64,
        playlist_id: i64,
        result: Result<Vec<crate::ui::model::AddCandidate>, UiError>,
    ) -> Vec<WorkerCommand> {
        let Some(dialog) = self.add_dialog.as_mut() else {
            return Vec::new();
        };
        if dialog.token != token || dialog.playlist_id != playlist_id {
            return Vec::new();
        }
        dialog.loading = false;
        match result {
            Ok(candidates) => {
                dialog.candidates = candidates;
                let selectable: HashSet<i64> = dialog
                    .candidates
                    .iter()
                    .filter(|candidate| !candidate.in_playlist)
                    .map(|candidate| candidate.id)
                    .collect();
                dialog.selected.retain(|id| selectable.contains(id));
            }
            Err(err) => dialog.error = err.message,
        }
        Vec::new()
    }
}
