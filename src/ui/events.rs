use crate::ui::model::{
    ActiveView, PlaylistMeta, RestoredPlayback, UiPlaylist, UiSong, ViewData, WorkerCommand,
    WorkerEvent,
};
use crate::ui::state::AppState;

impl AppState {
    pub(crate) fn handle_event(&mut self, event: WorkerEvent) -> Vec<WorkerCommand> {
        match event {
            WorkerEvent::Initialized(Ok(data)) => {
                self.fatal_error = None;
                self.playlists = data.playlists;
                if self.view_token() == 0
                    && self.active_view == ActiveView::Library
                    && self.search_text.is_empty()
                {
                    self.apply_view_data(data.view, false);
                }
                self.apply_preferences(&data.preferences);
                self.apply_restore(data.restore);
                Vec::new()
            }
            WorkerEvent::Initialized(Err(err)) | WorkerEvent::Fatal(err) => {
                self.load_fatal(err);
                Vec::new()
            }
            WorkerEvent::ViewLoaded {
                token,
                append,
                result,
            } => {
                if token != self.view_token() {
                    return Vec::new();
                }
                self.view_loading = false;
                self.loading_more = false;
                match result {
                    Ok(data) => self.apply_view_data(data, append),
                    Err(err) => self.set_error(err.message),
                }
                Vec::new()
            }
            WorkerEvent::PlaylistsLoaded { token, result } => {
                if token != self.playlists_token() {
                    return Vec::new();
                }
                match result {
                    Ok(playlists) => {
                        self.playlists = playlists;
                        if let ActiveView::Playlist(id) = self.active_view
                            && !self.playlists.iter().any(|playlist| playlist.id == id)
                        {
                            self.active_view = ActiveView::Library;
                            self.search_text.clear();
                            self.songs.clear();
                            self.total_songs = 0;
                            self.selected_id = None;
                            self.loading_more = false;
                            return self.view_loading_command().into_iter().collect::<Vec<_>>();
                        }
                    }
                    Err(err) => self.set_error(err.message),
                }
                Vec::new()
            }
            WorkerEvent::FavoriteChanged {
                song_id,
                result,
                actual,
            } => {
                if let Some(favorite) = actual {
                    for song in &mut self.songs {
                        if song.id == song_id {
                            song.favorite = favorite;
                        }
                    }
                    for item in &mut self.playback_queue {
                        if item.song_id == song_id {
                            item.favorite = favorite;
                        }
                    }
                    if let Some(current) = &mut self.current_song
                        && current.id == song_id
                    {
                        current.favorite = favorite;
                    }
                }
                let failed = result.is_err();
                match result {
                    Ok(_) => self.clear_notice(),
                    Err(err) => {
                        self.set_error(err.message);
                        if actual.is_none()
                            && self.current_song.as_ref().is_some_and(|s| s.id == song_id)
                        {
                            self.current_song = None;
                            if self.selected_id == Some(song_id) {
                                self.selected_id = None;
                            }
                        }
                    }
                }
                if failed || matches!(self.active_view, ActiveView::Favorites) {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            WorkerEvent::PlaylistCreated { result } => self.handle_playlist_created(result),
            WorkerEvent::PlaylistUpdated { result } => self.handle_playlist_updated(result),
            WorkerEvent::PlaylistDeleted {
                playlist_id,
                result,
            } => self.handle_playlist_deleted(playlist_id, result),
            WorkerEvent::SongDeleted { song_id, result } => {
                self.handle_song_deleted(song_id, result)
            }
            WorkerEvent::SongsAdded {
                playlist_id,
                song_ids,
                result,
            } => self.handle_songs_added(playlist_id, song_ids, result),
            WorkerEvent::SongRemoved {
                playlist_id,
                song_id,
                result,
            } => self.handle_song_removed(playlist_id, song_id, result),
            WorkerEvent::SongsRemoved {
                playlist_id,
                song_ids,
                result,
            } => self.handle_songs_removed(playlist_id, song_ids, result),
            WorkerEvent::PlaylistSongsMoved {
                playlist_id,
                result,
            } => self.handle_playlist_songs_moved(playlist_id, result),
            WorkerEvent::ViewOrderMoved { view, result } => {
                self.handle_view_order_moved(view, result)
            }
            WorkerEvent::AddCandidatesLoaded {
                token,
                playlist_id,
                result,
            } => self.handle_add_candidates_loaded(token, playlist_id, result),
            WorkerEvent::LibrarySongsChecked { token, result } => {
                self.handle_library_songs_checked(token, result);
                Vec::new()
            }
            WorkerEvent::LibrarySongsAdded { token, result } => {
                self.handle_library_songs_added(token, result)
            }
            WorkerEvent::PreferencesSaved { result } => {
                self.handle_preferences_saved(&result);
                Vec::new()
            }
            WorkerEvent::PlaybackSessionSaved { result } => {
                if let Err(err) = result {
                    eprintln!("[bili-music] 保存播放进度失败: {}", err.message);
                }
                Vec::new()
            }
            WorkerEvent::HistoryRecorded { result } => {
                match result {
                    Ok(()) if self.active_view == ActiveView::History => {
                        return self.view_loading_command().into_iter().collect();
                    }
                    Ok(()) => {}
                    Err(err) => {
                        eprintln!("[bili-music] 记录播放历史失败: {}", err.message);
                    }
                }
                Vec::new()
            }
            WorkerEvent::HistoryCleared { result } => {
                match result {
                    Ok(()) => self.clear_notice(),
                    Err(err) => self.set_error(err.message),
                }
                if self.active_view == ActiveView::History {
                    self.view_loading_command().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// 恢复上次播放会话到界面状态：只更新展示与待续播位置，不启动播放。
    pub(crate) fn apply_restore(&mut self, restore: Option<RestoredPlayback>) {
        let Some(restore) = restore else {
            self.restored_playback = None;
            return;
        };
        let Some(item) = restore.items.get(restore.current_index).cloned() else {
            return;
        };
        let duration = item.duration.max(0);
        self.progress = if duration > 0 {
            (restore.position_secs / duration as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        self.current_song = Some(UiSong {
            id: item.song_id,
            bvid: item.bvid.clone(),
            cid: item.cid,
            title: item.title.clone(),
            artist: item.artist.clone(),
            duration: item.duration,
            favorite: item.favorite,
            accent: item.accent,
            cover: item.cover.clone(),
            cache_status: None,
        });
        if self.songs.iter().any(|song| song.id == item.song_id) {
            self.selected_id = Some(item.song_id);
        }
        self.last_saved_position_secs = restore.position_secs;
        self.restored_playback = Some(restore);
    }

    pub(crate) fn apply_view_data(&mut self, data: ViewData, append: bool) {
        let ViewData {
            items,
            total,
            playlist,
        } = data;
        if let Some(meta) = playlist {
            self.upsert_playlist_meta(meta);
        }
        if append {
            for song in items {
                if !self.songs.iter().any(|existing| existing.id == song.id) {
                    self.songs.push(song);
                }
            }
        } else {
            self.songs = items;
        }
        self.total_songs = total;
        self.view_loading = false;
        self.loading_more = false;
        if !self.bulk_selected.is_empty() {
            let visible: std::collections::HashSet<i64> =
                self.songs.iter().map(|song| song.id).collect();
            self.bulk_selected.retain(|id| visible.contains(id));
        }
        if let Some(selected_id) = self.selected_id
            && !self.songs.iter().any(|song| song.id == selected_id)
        {
            self.selected_id = None;
        }
        if let Some(current) = self.current_song.clone()
            && let Some(updated) = self.songs.iter().find(|song| song.id == current.id)
        {
            self.current_song = Some(updated.clone());
        }
        if self.current_song.is_none()
            && let Some(first) = self.songs.first().cloned()
        {
            self.current_song = Some(first.clone());
            if self.selected_id.is_none() {
                self.selected_id = Some(first.id);
            }
        }
    }

    pub(crate) fn upsert_playlist_meta(&mut self, meta: PlaylistMeta) {
        if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == meta.id) {
            playlist.name = meta.name;
            playlist.description = meta.description;
        } else {
            self.playlists.push(UiPlaylist {
                id: meta.id,
                name: meta.name,
                description: meta.description,
                song_count: 0,
            });
        }
    }
}
