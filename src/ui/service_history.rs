use bili_music_core::music::models::Song;
use bili_music_core::music::{MusicError, MusicService};
use bili_music_core::playback::PlaybackItem;

use crate::ui::cache::cache_statuses;
use crate::ui::model::{RestoredPlayback, ViewData};
use crate::ui::service_query::{favorite_ids, filter_songs, page_songs, ui_song};

/// 加载「最近播放」视图：按播放时间倒序，支持关键词过滤。
pub(crate) fn load_history_view(
    service: &MusicService,
    keyword: &str,
    offset: u32,
) -> Result<ViewData, MusicError> {
    let favorites = favorite_ids(service)?;
    let entries = service.history().list_all()?;
    let songs: Vec<Song> = entries.into_iter().map(|entry| entry.song).collect();
    let matched = if keyword.is_empty() {
        songs
    } else {
        filter_songs(songs, keyword)
    };
    let total = matched.len() as u64;
    let statuses = cache_statuses(service, &matched);
    let items = page_songs(matched, offset, |song| {
        ui_song(
            song,
            favorites.contains(&song.id),
            statuses.get(&(song.bvid.clone(), song.cid)).copied(),
        )
    });
    Ok(ViewData {
        items,
        total,
        playlist: None,
    })
}

/// 读取上次播放会话：按保存的歌曲 id 顺序恢复队列与当前位置，跳过已删除歌曲。
pub(crate) fn load_restore_session(
    service: &MusicService,
) -> Result<Option<RestoredPlayback>, MusicError> {
    let Some(session) = service.preferences().load_session()? else {
        return Ok(None);
    };
    let favorites = favorite_ids(service)?;
    let mut items = Vec::new();
    let mut current_index = None;
    for (old_index, id) in session.queue_song_ids.into_iter().enumerate() {
        let song = match service.library().get_song(id) {
            Ok(song) => song,
            Err(MusicError::SongNotFound(_)) => continue,
            Err(err) => return Err(err),
        };
        if old_index == session.current_index {
            current_index = Some(items.len());
        }
        items.push(PlaybackItem {
            song_id: song.id,
            bvid: song.bvid,
            cid: song.cid,
            title: song.title,
            artist: song.artist,
            duration: song.duration,
            favorite: favorites.contains(&song.id),
            accent: (song.id - 1).rem_euclid(6) as i32,
            cover: song.cover,
        });
    }
    let Some(current_index) = current_index else {
        return Ok(None);
    };
    let duration = items[current_index].duration.max(0) as f64;
    let mut position_secs = if session.position_secs.is_finite() {
        session.position_secs.max(0.0)
    } else {
        0.0
    };
    if duration > 0.0 {
        if position_secs >= duration {
            position_secs = 0.0;
        }
        position_secs = position_secs.min(duration);
    }
    Ok(Some(RestoredPlayback {
        items,
        current_index,
        position_secs,
    }))
}
