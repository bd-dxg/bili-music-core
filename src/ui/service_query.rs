use std::collections::HashSet;

use bili_music_core::bilibili::VideoCard;
use bili_music_core::cache::CacheEntryStatus;
use bili_music_core::music::models::{NewSong, PageRequest, Song, SongSort};
use bili_music_core::music::{MusicError, MusicService, Playlist};

use crate::ui::cache::cache_statuses;
use crate::ui::error::music_error;
use crate::ui::model::{
    ADD_CANDIDATE_LIMIT, ActiveView, AddCandidate, AddSongsSummary, PAGE_SIZE, PlaylistMeta,
    UiPlaylist, UiSong, ViewData,
};

pub(crate) fn load_view(
    service: &MusicService,
    view: ActiveView,
    query: &str,
    offset: u32,
) -> Result<ViewData, MusicError> {
    let keyword = query.trim();
    match view {
        ActiveView::Library => {
            let filter = if keyword.is_empty() {
                None
            } else {
                Some(keyword)
            };
            let page = service.library().list_songs(
                filter,
                SongSort::CreatedAtDesc,
                PageRequest::new(PAGE_SIZE, offset),
            )?;
            let favorites = favorite_ids(service)?;
            let statuses = cache_statuses(service, &page.items);
            let items = page
                .items
                .iter()
                .map(|song| {
                    ui_song(
                        song,
                        favorites.contains(&song.id),
                        statuses.get(&(song.bvid.clone(), song.cid)).copied(),
                    )
                })
                .collect();
            Ok(ViewData {
                items,
                total: page.total,
                playlist: None,
            })
        }
        ActiveView::Favorites => {
            if keyword.is_empty() {
                let page = service
                    .favorites()
                    .list(PageRequest::new(PAGE_SIZE, offset))?;
                let statuses = cache_statuses(service, &page.items);
                Ok(ViewData {
                    items: page
                        .items
                        .iter()
                        .map(|song| {
                            ui_song(
                                song,
                                true,
                                statuses.get(&(song.bvid.clone(), song.cid)).copied(),
                            )
                        })
                        .collect(),
                    total: page.total,
                    playlist: None,
                })
            } else {
                let all = all_favorites(service)?;
                let matched = filter_songs(all, keyword);
                let statuses = cache_statuses(service, &matched);
                let total = matched.len() as u64;
                let items = page_songs(matched, offset, |song| {
                    ui_song(
                        song,
                        true,
                        statuses.get(&(song.bvid.clone(), song.cid)).copied(),
                    )
                });
                Ok(ViewData {
                    items,
                    total,
                    playlist: None,
                })
            }
        }
        ActiveView::History => crate::ui::service_history::load_history_view(service, keyword, offset),
        ActiveView::Playlist(id) => {
            let detail = service.playlists().get_playlist(id)?;
            let favorites = favorite_ids(service)?;
            let meta = playlist_meta(detail.playlist);
            let all: Vec<Song> = detail.songs.into_iter().map(|item| item.song).collect();
            let matched = if keyword.is_empty() {
                all
            } else {
                filter_songs(all, keyword)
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
                playlist: Some(meta),
            })
        }
    }
}

pub(crate) fn load_playlists(service: &MusicService) -> Result<Vec<UiPlaylist>, MusicError> {
    let playlists = service.playlists().list_playlists()?;
    let mut result = Vec::with_capacity(playlists.len());
    for playlist in playlists {
        let song_count = service.playlists().playlist_songs(playlist.id)?.len() as u64;
        result.push(UiPlaylist {
            id: playlist.id,
            name: playlist.name,
            description: playlist.description,
            song_count,
        });
    }
    Ok(result)
}

pub(crate) fn load_add_candidates(
    service: &MusicService,
    playlist_id: i64,
) -> Result<Vec<AddCandidate>, MusicError> {
    let playlist_songs = service.playlists().playlist_songs(playlist_id)?;
    let in_playlist: HashSet<i64> = playlist_songs
        .into_iter()
        .map(|item| item.song.id)
        .collect();
    let page = service.library().list_songs(
        None,
        SongSort::CreatedAtDesc,
        PageRequest::new(ADD_CANDIDATE_LIMIT, 0),
    )?;
    Ok(page
        .items
        .into_iter()
        .map(|song| AddCandidate {
            id: song.id,
            title: song.title,
            artist: song.artist,
            duration: song.duration,
            in_playlist: in_playlist.contains(&song.id),
        })
        .collect())
}

pub(crate) fn favorite_ids(service: &MusicService) -> Result<HashSet<i64>, MusicError> {
    Ok(all_favorites(service)?
        .into_iter()
        .map(|song| song.id)
        .collect())
}

pub(crate) fn all_favorites(service: &MusicService) -> Result<Vec<Song>, MusicError> {
    let mut result = Vec::new();
    let mut offset = 0u32;
    loop {
        let page = service.favorites().list(PageRequest::new(1000, offset))?;
        let got = page.items.len() as u32;
        let total = page.total;
        result.extend(page.items);
        offset = offset.saturating_add(got);
        if got == 0 || u64::from(offset) >= total {
            break;
        }
    }
    Ok(result)
}

pub(crate) fn filter_songs(songs: Vec<Song>, keyword: &str) -> Vec<Song> {
    let needle = keyword.to_lowercase();
    songs
        .into_iter()
        .filter(|song| {
            song.title.to_lowercase().contains(&needle)
                || song.artist.to_lowercase().contains(&needle)
                || song.bvid.to_lowercase().contains(&needle)
        })
        .collect()
}

pub(crate) fn page_songs(
    songs: Vec<Song>,
    offset: u32,
    map: impl Fn(&Song) -> UiSong,
) -> Vec<UiSong> {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    songs
        .into_iter()
        .skip(start)
        .take(PAGE_SIZE as usize)
        .map(|song| map(&song))
        .collect()
}

pub(crate) fn ui_song(
    song: &Song,
    favorite: bool,
    cache_status: Option<CacheEntryStatus>,
) -> UiSong {
    UiSong {
        id: song.id,
        bvid: song.bvid.clone(),
        cid: song.cid,
        title: song.title.clone(),
        artist: song.artist.clone(),
        duration: song.duration,
        favorite,
        accent: (song.id - 1).rem_euclid(6) as i32,
        cover: song.cover.clone(),
        cache_status,
    }
}

pub(crate) fn playlist_meta(playlist: Playlist) -> PlaylistMeta {
    PlaylistMeta {
        id: playlist.id,
        name: playlist.name,
        description: playlist.description,
    }
}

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
