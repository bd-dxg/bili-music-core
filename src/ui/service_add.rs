use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;
use bili_music_core::music::models::NewSong;
use bili_music_core::music::{MusicError, MusicService};

use crate::ui::error::music_error;
use crate::ui::model::AddSongsSummary;

/// 把分 P 序号写进歌曲扩展元数据，供列表里打开原视频时定位到对应分 P。
fn page_extra_json(page: Option<u32>) -> Option<String> {
    page.filter(|page| *page > 0)
        .map(|page| serde_json::json!({ "page": page }).to_string())
}

pub(crate) fn check_library_songs(
    service: &MusicService,
    keys: &[(String, i64)],
) -> Result<HashSet<(String, i64)>, MusicError> {
    // 一次搜索命中多个合集时 keys 可达上千条，逐条 find_by_bvid_cid 会变成 N 次查询；
    // 改成按 bvid 分组一次查回已有 (bvid, cid) 再在内存里比对。
    let mut bvids: Vec<String> = keys.iter().map(|(bvid, _)| bvid.clone()).collect();
    bvids.sort();
    bvids.dedup();
    let existing = service.library().existing_bvid_cids(&bvids)?;
    Ok(keys
        .iter()
        .filter(|key| existing.contains(key))
        .cloned()
        .collect())
}

/// 逐首添加歌曲到音乐库：重复跳过，其他错误记下提示并停止后续添加（已添加的保留）。
/// `target` 为 `None` 时加入「我喜欢的」，否则加入指定歌单。
pub(crate) fn add_library_songs(
    service: &MusicService,
    songs: Vec<VideoCard>,
    target: Option<i64>,
) -> AddSongsSummary {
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
            extra_json: page_extra_json(card.page_number),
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
    if summary.error.is_none() && !summary.added_song_ids.is_empty() {
        match target {
            Some(playlist_id) => {
                if let Err(err) = service
                    .playlists()
                    .add_songs_to_playlist(playlist_id, &summary.added_song_ids)
                {
                    summary.error = Some(music_error(err, "添加到歌单").message);
                }
            }
            None => {
                for &song_id in &summary.added_song_ids {
                    if let Err(err) = service.favorites().add(song_id) {
                        summary.error = Some(music_error(err, "添加到我喜欢的").message);
                        break;
                    }
                }
            }
        }
    }
    summary
}
