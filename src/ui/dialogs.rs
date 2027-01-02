use crate::ui::model::{
    ActiveView, AddDialogState, ConfirmAction, ConfirmDialogState, PlaylistDialogMode,
    PlaylistDialogState, SongActionsState, WorkerCommand,
};
use crate::ui::state::AppState;
use bili_music_core::playback::PlaybackCommand;

impl AppState {
    pub(crate) fn open_create_playlist_dialog(&mut self) {
        if self.blocked_by_fatal() {
            return;
        }
        self.playlist_dialog = Some(PlaylistDialogState {
            mode: PlaylistDialogMode::Create,
        });
        self.playlist_dialog_error.clear();
    }

    pub(crate) fn open_edit_playlist_dialog(&mut self, id: i64) -> Option<(String, String)> {
        if self.blocked_by_fatal() {
            return None;
        }
        let playlist = self.playlists.iter().find(|p| p.id == id)?;
        if playlist.is_favorites {
            return None;
        }
        let prefill = (playlist.name.clone(), playlist.description.clone());
        self.playlist_dialog = Some(PlaylistDialogState {
            mode: PlaylistDialogMode::Edit { id },
        });
        self.playlist_dialog_error.clear();
        Some(prefill)
    }

    pub(crate) fn cancel_playlist_dialog(&mut self) {
        self.playlist_dialog = None;
        self.playlist_dialog_error.clear();
    }

    pub(crate) fn confirm_playlist_dialog(
        &mut self,
        name: &str,
        description: &str,
    ) -> Vec<WorkerCommand> {
        let Some(mode) = self.playlist_dialog_mode() else {
            return Vec::new();
        };
        if self.fatal_error.is_some() {
            self.playlist_dialog_error = "音乐库不可用，请重启应用后重试".to_string();
            return Vec::new();
        }
        self.playlist_dialog_error.clear();
        match mode {
            PlaylistDialogMode::Create => vec![WorkerCommand::CreatePlaylist {
                name: name.to_string(),
                description: description.to_string(),
            }],
            PlaylistDialogMode::Edit { id } => vec![WorkerCommand::UpdatePlaylist {
                id,
                name: name.to_string(),
                description: description.to_string(),
            }],
        }
    }

    pub(crate) fn request_delete_playlist_from_dialog(&mut self) {
        let Some(PlaylistDialogMode::Edit { id }) = self.playlist_dialog_mode() else {
            return;
        };
        let name = self
            .playlists
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "当前歌单".to_string());
        self.playlist_dialog = None;
        self.playlist_dialog_error.clear();
        self.confirm_dialog = Some(ConfirmDialogState {
            action: ConfirmAction::DeletePlaylist { id },
            title: "删除歌单".to_string(),
            message: format!(
                "确定要删除歌单「{name}」吗？只属于这个歌单的歌曲会从本地一并移除，同时在其他歌单或「我喜欢的」中的歌曲会保留。"
            ),
            confirm_label: "删除歌单".to_string(),
        });
    }

    pub(crate) fn cancel_confirm_dialog(&mut self) {
        // 测试包到期提示不能取消关闭：取消同样退出程序。
        if self
            .confirm_dialog
            .as_ref()
            .is_some_and(|dialog| matches!(dialog.action, ConfirmAction::TestBuildExpired))
        {
            self.pending_test_build_exit = true;
            return;
        }
        self.confirm_dialog = None;
    }

    pub(crate) fn accept_confirm_dialog(&mut self) -> Vec<WorkerCommand> {
        let Some(dialog) = self.confirm_dialog.take() else {
            return Vec::new();
        };
        if matches!(dialog.action, ConfirmAction::ClearCache) {
            self.pending_cache
                .push(bili_music_core::cache::CacheCommand::Clear);
            return Vec::new();
        }
        if matches!(dialog.action, ConfirmAction::ClearQueue) {
            if !self.blocked_by_fatal() {
                self.pending_playback.push(PlaybackCommand::QueueClear);
            }
            return Vec::new();
        }
        if matches!(dialog.action, ConfirmAction::TestBuildExpired) {
            self.pending_test_build_exit = true;
            return Vec::new();
        }
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        match dialog.action {
            ConfirmAction::DeletePlaylist { id } => vec![WorkerCommand::DeletePlaylist { id }],
            ConfirmAction::ClearCache => Vec::new(),
            ConfirmAction::ClearHistory => vec![WorkerCommand::ClearHistory],
            ConfirmAction::ImportData { path } => vec![WorkerCommand::ImportData { path }],
            ConfirmAction::ClearQueue => Vec::new(),
            ConfirmAction::TestBuildExpired => Vec::new(),
            ConfirmAction::RemoveBulkFromPlaylist {
                playlist_id,
                song_ids,
            } => vec![WorkerCommand::RemoveSongsFromPlaylist {
                playlist_id,
                song_ids,
            }],
        }
    }

    pub(crate) fn open_song_actions(&mut self, song_id: i64) {
        let Some(song) = self
            .songs
            .iter()
            .find(|song| song.id == song_id)
            .cloned()
            .or_else(|| {
                self.current_song
                    .as_ref()
                    .filter(|song| song.id == song_id)
                    .cloned()
            })
        else {
            return;
        };
        let playlist_id = match self.active_view {
            ActiveView::Playlist(id) => Some(id),
            _ => None,
        };
        self.song_actions = Some(SongActionsState {
            song_id,
            title: song.title,
            playlist_id,
        });
    }

    pub(crate) fn cancel_song_actions(&mut self) {
        self.song_actions = None;
    }

    /// 把当前操作弹窗里的歌曲添加到指定歌单。
    pub(crate) fn add_song_to_playlist_from_actions(
        &mut self,
        playlist_id: i64,
    ) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() || playlist_id <= 0 {
            return Vec::new();
        }
        let Some(actions) = self.song_actions.take() else {
            return Vec::new();
        };
        vec![WorkerCommand::AddSongsToPlaylist {
            playlist_id,
            song_ids: vec![actions.song_id],
        }]
    }

    pub(crate) fn remove_song_from_playlist_action(&mut self) -> Vec<WorkerCommand> {
        let Some(actions) = self.song_actions.take() else {
            return Vec::new();
        };
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        let Some(playlist_id) = actions.playlist_id else {
            return Vec::new();
        };
        vec![WorkerCommand::RemoveSongFromPlaylist {
            playlist_id,
            song_id: actions.song_id,
        }]
    }

    pub(crate) fn open_add_songs_dialog(&mut self) -> Vec<WorkerCommand> {
        if self.blocked_by_fatal() {
            return Vec::new();
        }
        let ActiveView::Playlist(playlist_id) = self.active_view else {
            return Vec::new();
        };
        let Some(playlist) = self.playlists.iter().find(|p| p.id == playlist_id) else {
            return Vec::new();
        };
        let playlist_name = playlist.name.clone();
        let token = self.next_token();
        self.add_dialog = Some(AddDialogState {
            playlist_id,
            playlist_name,
            candidates: Vec::new(),
            selected: std::collections::HashSet::new(),
            loading: true,
            submitting: false,
            error: String::new(),
            token,
        });
        vec![WorkerCommand::LoadAddCandidates { token, playlist_id }]
    }

    pub(crate) fn close_add_songs_dialog(&mut self) {
        self.add_dialog = None;
    }

    pub(crate) fn toggle_add_candidate(&mut self, song_id: i64) {
        let Some(dialog) = self.add_dialog.as_mut() else {
            return;
        };
        if dialog.loading || dialog.submitting {
            return;
        }
        let Some(candidate) = dialog.candidates.iter().find(|c| c.id == song_id) else {
            return;
        };
        if candidate.in_playlist {
            return;
        }
        if !dialog.selected.remove(&song_id) {
            dialog.selected.insert(song_id);
        }
    }

    pub(crate) fn confirm_add_songs(&mut self) -> Vec<WorkerCommand> {
        let Some(dialog) = self.add_dialog.as_mut() else {
            return Vec::new();
        };
        if self.fatal_error.is_some() {
            dialog.error = "音乐库不可用，请重启应用后重试".to_string();
            return Vec::new();
        }
        if dialog.loading {
            dialog.error = "歌曲列表仍在加载，请稍候".to_string();
            return Vec::new();
        }
        if dialog.submitting {
            return Vec::new();
        }
        let song_ids: Vec<i64> = dialog
            .candidates
            .iter()
            .filter(|candidate| dialog.selected.contains(&candidate.id) && !candidate.in_playlist)
            .map(|candidate| candidate.id)
            .collect();
        if song_ids.is_empty() {
            dialog.error = "请至少选择一首歌曲".to_string();
            return Vec::new();
        }
        let playlist_id = dialog.playlist_id;
        dialog.submitting = true;
        dialog.error.clear();
        vec![WorkerCommand::AddSongsToPlaylist {
            playlist_id,
            song_ids,
        }]
    }
}
