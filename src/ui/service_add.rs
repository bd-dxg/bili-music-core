use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;
use bili_music_core::music::models::NewSong;
use bili_music_core::music::{MusicError, MusicService};

use crate::ui::error::music_error;
use crate::ui::model::AddSongsSummary;

pub(crate) fn check_library_songs(
    service: &MusicService,
    keys: &[(String, i64)],
) -> Result<HashSet<(String, i64)>, MusicError> {
    let mut existing = HashSet::new();
    for (bvid, cid) in keys {
        if service.library().find_by_bvid_cid(bvid, *cid)?.is_some() {
            existing.insert((bvid.clone(), *cid));
        }
    }
    Ok(existing)
}

/// 逐首添加歌曲到音乐库：重复跳过，其他错误记下提示并停止后续添加（已添加的保留）。
pub(crate) fn add_library_songs(service: &MusicService, songs: Vec<VideoCard>) -> AddSongsSummary {
    let mut summary = AddSongsSummary {
        added: 0,
        duplicates: 0,
        error: None,
        added_song_ids: Vec::new(),
    };
    for card in songs {
        let new = NewSong {
            bvid: card.bvid,
            cid: card.cid,
            title: card.title,
            artist: card.artist,
            cover: card.cover,
            duration: card.duration,
            extra_json: None,
        };
        match service.library().add_song(new) {
            Ok(song) => {
                summary.added += 1;
                summary.added_song_ids.push(song.id);
            }
            Err(MusicError::DuplicateSong { .. }) => summary.duplicates += 1,
            Err(err) => {
                summary.error = Some(music_error(err, "添加歌曲").message);
                break;
            }
        }
    }
    summary
}
