use bili_music_core::music::{MusicError, MusicService};

use crate::ui::error::music_error;
use crate::ui::model::WorkerEvent;

/// 把歌单中 `from_index` 的歌曲移动到 `to_index`，基于全量顺序重排并持久化 position。
pub(crate) fn move_playlist_song(
    service: &MusicService,
    playlist_id: i64,
    from_index: usize,
    to_index: usize,
) -> Result<(), MusicError> {
    if from_index == to_index {
        return Ok(());
    }
    let songs = service.playlists().playlist_songs(playlist_id)?;
    let len = songs.len();
    if from_index >= len || to_index >= len {
        return Err(MusicError::InvalidInput("歌曲顺序位置越界".to_string()));
    }
    let mut ids: Vec<i64> = songs.into_iter().map(|item| item.song.id).collect();
    let moved = ids.remove(from_index);
    ids.insert(to_index, moved);
    service.playlists().reorder_playlist_songs(playlist_id, &ids)
}

pub(crate) fn handle_move_playlist_song(
    service: &MusicService,
    playlist_id: i64,
    from_index: usize,
    to_index: usize,
) -> WorkerEvent {
    let result = move_playlist_song(service, playlist_id, from_index, to_index)
        .map_err(|err| music_error(err, "调整歌单顺序"));
    WorkerEvent::PlaylistSongsMoved {
        playlist_id,
        result,
    }
}
