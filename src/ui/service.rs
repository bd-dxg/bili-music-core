use bili_music_core::music::preferences::parse_play_mode;
use bili_music_core::music::{AppPreferences, MusicError, MusicService, PlaybackSession};
use bili_music_core::update::UpdateMode;

use crate::ui::error::music_error;
use crate::ui::model::{ActiveView, InitialData, OrderView, WorkerCommand, WorkerEvent};
use crate::ui::service_history::load_restore_session;
use crate::ui::service_add::{add_library_songs, check_library_songs};
use crate::ui::service_query::{load_add_candidates, load_playlists, load_view, playlist_meta};

pub(crate) fn initial_event(service: &MusicService) -> WorkerEvent {
    match bootstrap(service) {
        Ok(data) => WorkerEvent::Initialized(Ok(data)),
        Err(err) => WorkerEvent::Initialized(Err(music_error(err, "初始化音乐库"))),
    }
}

fn bootstrap(service: &MusicService) -> Result<InitialData, MusicError> {
    let view = load_view(service, ActiveView::Library, 0)?;
    let playlists = load_playlists(service)?;
    let preferences = service.preferences().load().unwrap_or_default();
    let restore = load_restore_session(service).unwrap_or(None);
    Ok(InitialData {
        view,
        playlists,
        preferences,
        restore,
    })
}

/// 启动时同步读取偏好供平台热键与播放器初始音量/模式使用（失败时回落默认值）。
pub(crate) fn load_startup_preferences() -> AppPreferences {
    MusicService::open_default()
        .ok()
        .and_then(|service| service.preferences().load().ok())
        .unwrap_or_default()
}

fn save_preferences(
    service: &MusicService,
    volume: Option<f32>,
    play_mode: Option<String>,
    close_to_tray: Option<bool>,
    hotkeys_json: Option<String>,
    update_mode: Option<UpdateMode>,
) -> Result<(), crate::ui::model::UiError> {
    let prefs = service.preferences();
    let result = (|| -> Result<(), MusicError> {
        if let Some(volume) = volume {
            prefs.set_volume(volume)?;
        }
        if let Some(mode) = play_mode {
            let parsed = parse_play_mode(&mode).ok_or_else(|| {
                MusicError::InvalidInput(format!("未知播放模式: {mode}"))
            })?;
            prefs.set_play_mode(parsed)?;
        }
        if let Some(close_to_tray) = close_to_tray {
            prefs.set_close_to_tray(close_to_tray)?;
        }
        if let Some(hotkeys_json) = hotkeys_json {
            prefs.set_hotkeys_json(&hotkeys_json)?;
        }
        if let Some(update_mode) = update_mode {
            prefs.set_update_mode(update_mode)?;
        }
        Ok(())
    })();
    result.map_err(|err| music_error(err, "保存设置"))
}

pub(crate) fn execute(service: &MusicService, command: WorkerCommand) -> WorkerEvent {
    match command {
        WorkerCommand::LoadView {
            token,
            view,
            offset,
            append,
        } => {
            let result = load_view(service, view, offset)
                .map_err(|err| music_error(err, "加载列表"));
            WorkerEvent::ViewLoaded {
                token,
                append,
                result,
            }
        }
        WorkerCommand::LoadPlaylists { token } => {
            let result = load_playlists(service).map_err(|err| music_error(err, "加载歌单列表"));
            WorkerEvent::PlaylistsLoaded { token, result }
        }
        WorkerCommand::SetFavorite { song_id, favorite } => {
            let mut deleted_songs = Vec::new();
            let result = if favorite {
                service.favorites().add(song_id).map(|_| ())
            } else {
                service.favorites().remove(song_id).map(|outcome| {
                    deleted_songs = outcome.deleted_songs;
                })
            };
            match result {
                Ok(()) => WorkerEvent::FavoriteChanged {
                    song_id,
                    result: Ok(favorite),
                    actual: Some(favorite),
                    deleted_songs,
                },
                Err(err) => {
                    let actual = service.favorites().is_favorite(song_id).ok();
                    WorkerEvent::FavoriteChanged {
                        song_id,
                        result: Err(music_error(err, "修改收藏")),
                        actual,
                        deleted_songs: Vec::new(),
                    }
                }
            }
        }
        WorkerCommand::CreatePlaylist { name, description } => {
            let result = service
                .playlists()
                .create_playlist(&name, &description)
                .map(playlist_meta)
                .map_err(|err| music_error(err, "创建歌单"));
            WorkerEvent::PlaylistCreated { result }
        }
        WorkerCommand::UpdatePlaylist {
            id,
            name,
            description,
        } => {
            let result = service
                .playlists()
                .update_playlist(id, Some(&name), Some(&description))
                .map(playlist_meta)
                .map_err(|err| music_error(err, "更新歌单"));
            WorkerEvent::PlaylistUpdated { result }
        }
        WorkerCommand::DeletePlaylist { id } => {
            let result = service
                .playlists()
                .delete_playlist(id)
                .map_err(|err| music_error(err, "删除歌单"));
            let (result, deleted_songs) = match result {
                Ok(songs) => (Ok(()), songs),
                Err(err) => (Err(err), Vec::new()),
            };
            WorkerEvent::PlaylistDeleted {
                playlist_id: id,
                deleted_songs,
                result,
            }
        }
        WorkerCommand::AddSongsToPlaylist {
            playlist_id,
            song_ids,
        } => {
            let result = service
                .playlists()
                .add_songs_to_playlist(playlist_id, &song_ids)
                .map_err(|err| music_error(err, "添加歌单歌曲"));
            WorkerEvent::SongsAdded {
                playlist_id,
                song_ids,
                result,
            }
        }
        WorkerCommand::RemoveSongFromPlaylist {
            playlist_id,
            song_id,
        } => {
            let result = service
                .playlists()
                .remove_song_from_playlist(playlist_id, song_id)
                .map_err(|err| music_error(err, "移除歌单歌曲"));
            WorkerEvent::SongRemoved {
                playlist_id,
                song_id,
                result,
            }
        }
        WorkerCommand::RemoveSongsFromPlaylist {
            playlist_id,
            song_ids,
        } => {
            let result = service
                .playlists()
                .remove_songs_from_playlist(playlist_id, &song_ids)
                .map_err(|err| music_error(err, "移除歌单歌曲"));
            WorkerEvent::SongsRemoved {
                playlist_id,
                song_ids,
                result,
            }
        }
        WorkerCommand::MovePlaylistSong {
            playlist_id,
            from_index,
            to_index,
        } => crate::ui::service_playlist::handle_move_playlist_song(
            service,
            playlist_id,
            from_index,
            to_index,
        ),
        WorkerCommand::MoveLibrarySong { from_index, to_index } => {
            crate::ui::service_order::handle_move_order(
                service,
                OrderView::Library,
                from_index,
                to_index,
            )
        }
        WorkerCommand::LoadAddCandidates { token, playlist_id } => {
            let result = load_add_candidates(service, playlist_id)
                .map_err(|err| music_error(err, "加载可选歌曲"));
            WorkerEvent::AddCandidatesLoaded {
                token,
                playlist_id,
                result,
            }
        }
        WorkerCommand::CheckLibrarySongs { token, keys } => {
            let result = check_library_songs(service, &keys)
                .map_err(|err| music_error(err, "检查音乐库歌曲"));
            WorkerEvent::LibrarySongsChecked { token, result }
        }
        WorkerCommand::AddLibrarySongs {
            token,
            songs,
            target,
        } => {
            let result = add_library_songs(service, songs, target);
            WorkerEvent::LibrarySongsAdded { token, result }
        }
        WorkerCommand::SavePreferences {
            volume,
            play_mode,
            close_to_tray,
            hotkeys_json,
            update_mode,
        } => WorkerEvent::PreferencesSaved {
            result: save_preferences(
                service,
                volume,
                play_mode,
                close_to_tray,
                hotkeys_json,
                update_mode,
            ),
        },
        WorkerCommand::SavePlaybackSession {
            queue_song_ids,
            current_index,
            position_secs,
        } => {
            let result = service
                .preferences()
                .save_session(&PlaybackSession {
                    queue_song_ids,
                    current_index,
                    position_secs,
                })
                .map_err(|err| music_error(err, "保存播放进度"));
            WorkerEvent::PlaybackSessionSaved { result }
        }
        WorkerCommand::RecordPlayed { song_id } => {
            let result = service
                .history()
                .record(song_id, 0.0)
                .map_err(|err| music_error(err, "记录播放历史"));
            WorkerEvent::HistoryRecorded { result }
        }
        WorkerCommand::ClearHistory => {
            let result = service
                .history()
                .clear()
                .map(|_| ())
                .map_err(|err| music_error(err, "清空播放历史"));
            WorkerEvent::HistoryCleared { result }
        }
        WorkerCommand::ExportData { path } => {
            crate::ui::service_backup::export_event(service, path)
        }
        WorkerCommand::ImportData { path } => {
            crate::ui::service_backup::import_event(service, path)
        }
        WorkerCommand::Shutdown => WorkerEvent::Fatal(crate::ui::model::UiError {
            message: "后台服务已停止".to_string(),
        }),
    }
}
