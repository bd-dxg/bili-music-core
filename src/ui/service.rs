use bili_music_core::music::{MusicError, MusicService};

use crate::ui::error::music_error;
use crate::ui::model::{ActiveView, InitialData, WorkerCommand, WorkerEvent};
use crate::ui::service_query::{
    add_library_songs, check_library_songs, load_add_candidates, load_playlists, load_view,
    playlist_meta,
};

pub(crate) fn initial_event(service: &MusicService) -> WorkerEvent {
    match bootstrap(service) {
        Ok(data) => WorkerEvent::Initialized(Ok(data)),
        Err(err) => WorkerEvent::Initialized(Err(music_error(err, "初始化音乐库"))),
    }
}

fn bootstrap(service: &MusicService) -> Result<InitialData, MusicError> {
    let view = load_view(service, ActiveView::Library, "", 0)?;
    let playlists = load_playlists(service)?;
    Ok(InitialData { view, playlists })
}

pub(crate) fn execute(service: &MusicService, command: WorkerCommand) -> WorkerEvent {
    match command {
        WorkerCommand::LoadView {
            token,
            view,
            query,
            offset,
            append,
        } => {
            let result = load_view(service, view, &query, offset)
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
            let result = if favorite {
                service.favorites().add(song_id)
            } else {
                service.favorites().remove(song_id)
            };
            match result {
                Ok(_) => WorkerEvent::FavoriteChanged {
                    song_id,
                    result: Ok(favorite),
                    actual: Some(favorite),
                },
                Err(err) => {
                    let actual = service.favorites().is_favorite(song_id).ok();
                    WorkerEvent::FavoriteChanged {
                        song_id,
                        result: Err(music_error(err, "修改收藏")),
                        actual,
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
            WorkerEvent::PlaylistDeleted {
                playlist_id: id,
                result,
            }
        }
        WorkerCommand::DeleteSong { id } => {
            let result = service
                .library()
                .delete_song(id)
                .map_err(|err| music_error(err, "删除歌曲"));
            WorkerEvent::SongDeleted {
                song_id: id,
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
        WorkerCommand::AddLibrarySongs { token, songs } => {
            let result = add_library_songs(service, songs);
            WorkerEvent::LibrarySongsAdded { token, result }
        }
        WorkerCommand::Shutdown => WorkerEvent::Fatal(crate::ui::model::UiError {
            message: "后台服务已停止".to_string(),
        }),
    }
}
