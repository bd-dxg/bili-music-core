use std::collections::HashSet;

use bili_music_core::cache::{CacheCommand, CacheKey};
use bili_music_core::music::{DeletedSong, RemovalOutcome};

use crate::ui::model::{ActiveView, UiError, WorkerCommand};
use crate::ui::state::AppState;

impl AppState {
    /// 已从歌曲表删除的歌曲：清本地缓存，从当前列表移除并清理选择/播放栏引用。
    pub(crate) fn cleanup_deleted_songs(&mut self, deleted_songs: &[DeletedSong]) {
        if deleted_songs.is_empty() {
            return;
        }
        let keys: Vec<CacheKey> = deleted_songs
            .iter()
            .map(|song| CacheKey::new(song.bvid.clone(), song.cid))
            .collect();
        self.pending_cache.push(CacheCommand::RemoveKeys(keys));
        let deleted_ids: HashSet<i64> = deleted_songs.iter().map(|song| song.id).collect();
        let before = self.songs.len();
        self.songs.retain(|song| !deleted_ids.contains(&song.id));
        if self.songs.len() < before {
            let removed = (before - self.songs.len()) as u64;
            self.total_songs = self.total_songs.saturating_sub(removed);
        }
        for &song_id in &deleted_ids {
            self.bulk_selected.remove(&song_id);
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
        result: Result<RemovalOutcome, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(outcome) => {
                if outcome.removed == 0 {
                    self.clear_notice();
                    return Vec::new();
                }
                if self.is_favorites_playlist(playlist_id) {
                    self.apply_favorite_flag(&[song_id], false);
                }
                self.cleanup_deleted_songs(&outcome.deleted_songs);
                let in_view = matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                );
                if in_view {
                    let before = self.songs.len();
                    self.songs.retain(|song| song.id != song_id);
                    if self.songs.len() < before {
                        self.total_songs = self.total_songs.saturating_sub(1);
                    }
                }
                if self.selected_id == Some(song_id) {
                    self.selected_id = None;
                }
                let mut commands = Vec::new();
                if (in_view || !outcome.deleted_songs.is_empty())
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
        result: Result<RemovalOutcome, UiError>,
    ) -> Vec<WorkerCommand> {
        match result {
            Ok(outcome) => {
                let in_view = matches!(
                    self.active_view,
                    ActiveView::Playlist(id) if id == playlist_id
                );
                if outcome.removed > 0 && self.is_favorites_playlist(playlist_id) {
                    self.apply_favorite_flag(&song_ids, false);
                }
                self.cleanup_deleted_songs(&outcome.deleted_songs);
                if outcome.removed > 0 && in_view {
                    let before = self.songs.len();
                    self.songs.retain(|song| !song_ids.contains(&song.id));
                    if self.songs.len() < before {
                        let removed = (before - self.songs.len()) as u64;
                        self.total_songs = self.total_songs.saturating_sub(removed);
                    }
                    if self.selected_id.is_some_and(|id| song_ids.contains(&id)) {
                        self.selected_id = None;
                    }
                }
                self.bulk_selected.retain(|id| !song_ids.contains(id));
                let mut commands = Vec::new();
                if (outcome.removed > 0 && in_view || !outcome.deleted_songs.is_empty())
                    && let Some(command) = self.view_loading_command()
                {
                    commands.push(command);
                }
                if let Some(command) = self.playlists_command() {
                    commands.push(command);
                }
                if outcome.removed > 0 {
                    self.set_success(format!("已从歌单移除 {} 首歌曲", outcome.removed));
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
