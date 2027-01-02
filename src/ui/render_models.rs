use crate::ui::cache::cache_display;
use crate::ui::model::ActiveView;
use crate::ui::render_text::{format_play_count, format_time, to_slint_id};
use crate::ui::state::AppState;
use crate::{PlaylistItem, QueueItem, SearchResultItem, SelectableSong, SongItem};

pub(crate) fn active_playlist_id(state: &AppState) -> i32 {
    match state.active_view {
        ActiveView::Playlist(id) => to_slint_id(id),
        _ => -1,
    }
}

pub(crate) fn song_items(state: &AppState) -> Vec<SongItem> {
    let current_id = state.current_song.as_ref().map(|song| song.id);
    state
        .songs
        .iter()
        .enumerate()
        .map(|(index, song)| {
            let status = state
                .cache_status_for(&song.bvid, song.cid)
                .or(song.cache_status);
            let (cache_text, cache_state) = cache_display(status);
            SongItem {
                id: to_slint_id(song.id),
                index_text: format!("{}", index + 1).into(),
                title: song.title.clone().into(),
                artist: song.artist.clone().into(),
                bvid: song.bvid.clone().into(),
                duration: format_time(song.duration).into(),
                favorite: song.favorite,
                accent: song.accent,
                cover: state.cover_image(&song.cover),
                selected: state.selected_id == Some(song.id),
                current: current_id == Some(song.id),
                checked: state.bulk_selected.contains(&song.id),
                cache_text: cache_text.into(),
                cache_state,
            }
        })
        .collect()
}

pub(crate) fn playlist_items(state: &AppState, active_playlist_id: i32) -> Vec<PlaylistItem> {
    state
        .playlists
        .iter()
        .map(|playlist| PlaylistItem {
            id: to_slint_id(playlist.id),
            name: playlist.name.clone().into(),
            description: playlist.description.clone().into(),
            count_text: format!("{} 首", playlist.song_count).into(),
            selected: active_playlist_id == to_slint_id(playlist.id),
            is_favorites: playlist.is_favorites,
        })
        .collect()
}

pub(crate) fn queue_items(state: &AppState) -> Vec<QueueItem> {
    state
        .playback_queue
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let (cache_text, _) = cache_display(state.cache_status_for(&item.bvid, item.cid));
            QueueItem {
                id: to_slint_id(item.song_id),
                index: to_slint_id(index as i64),
                index_text: format!("{}", index + 1).into(),
                title: item.title.clone().into(),
                artist: item.artist.clone().into(),
                current: state.playback_current_index == Some(index),
                cache_text: cache_text.into(),
            }
        })
        .collect()
}

pub(crate) fn add_candidates(state: &AppState) -> Vec<SelectableSong> {
    state
        .add_dialog
        .as_ref()
        .map(|dialog| {
            dialog
                .candidates
                .iter()
                .map(|candidate| SelectableSong {
                    id: to_slint_id(candidate.id),
                    title: candidate.title.clone().into(),
                    artist: candidate.artist.clone().into(),
                    duration: format_time(candidate.duration).into(),
                    in_playlist: candidate.in_playlist,
                    selected: dialog.selected.contains(&candidate.id) && !candidate.in_playlist,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn search_results(state: &AppState) -> Vec<SearchResultItem> {
    state
        .search_dialog
        .as_ref()
        .map(|dialog| {
            // 合集首行的勾选态 = 该合集下所有未入库分 P 是否都已选中。
            // 先把每个 bvid 的成员选中情况聚合一次，避免首行里再扫全表（O(n²)）。
            let collections = collection_selection_summary(dialog);
            // 只有存在合集首行的 bvid 才折叠分 P：带 `?p=` 链接直接搜到单个分 P 时
            // 结果里只有成员、没有首行，本来无首行可展开，必须直接显示。
            let collapsed_bvids: std::collections::HashSet<&str> = dialog
                .results
                .iter()
                .filter(|c| c.is_collection_header())
                .map(|c| c.card.bvid.as_str())
                .collect();
            let mut items = Vec::new();
            for (index, candidate) in dialog.results.iter().enumerate() {
                let is_header = candidate.is_collection_header();
                let in_collection = collapsed_bvids.contains(candidate.card.bvid.as_str());
                // 分 P 默认折叠：只有展开对应合集才显示。
                if candidate.is_collection_member()
                    && in_collection
                    && !dialog.expanded_collections.contains(&candidate.card.bvid)
                {
                    continue;
                }
                // 没有合集首行时（`?p=` 链接直搜单个分 P）不当成缩进的分 P 行。
                let is_member = candidate.is_collection_member() && in_collection;
                let expanded = dialog.expanded_collections.contains(&candidate.card.bvid);
                let header_selected = is_header
                    && collections
                        .get(candidate.card.bvid.as_str())
                        .is_some_and(|c| c.all_selected);
                let key = candidate.card.key();
                items.push(SearchResultItem {
                    key: key.clone().into(),
                    title: candidate.card.title.clone().into(),
                    artist: if candidate.card.artist.is_empty() {
                        "未知UP主".to_string()
                    } else {
                        candidate.card.artist.clone()
                    }
                    .into(),
                    bvid: candidate.card.bvid.clone().into(),
                    duration: format_time(candidate.card.duration).into(),
                    play_count: format_play_count(candidate.card.views).into(),
                    accent: (index % 6) as i32,
                    cover: state.cover_image(&candidate.card.cover),
                    in_library: candidate.in_library,
                    selected: if is_header {
                        header_selected
                    } else {
                        candidate.selected && !candidate.in_library
                    },
                    is_collection: is_header,
                    collection_expanded: is_header && expanded,
                    page_count_text: if is_header {
                        format!("{} 首", candidate.card.page_count).into()
                    } else {
                        "".into()
                    },
                    is_member,
                    previewing: state
                        .preview
                        .as_ref()
                        .is_some_and(|preview| preview.key == key),
                });
            }
            items
        })
        .unwrap_or_default()
}

/// 每个合集（按 bvid）的分 P 选中汇总：全部未入库分 P 已被选中则为 `all_selected`。
struct CollectionSelection {
    all_selected: bool,
}

fn collection_selection_summary(
    dialog: &crate::ui::model::SearchDialogState,
) -> std::collections::HashMap<&str, CollectionSelection> {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for candidate in &dialog.results {
        if !candidate.is_collection_member() {
            continue;
        }
        let entry = counts.entry(candidate.card.bvid.as_str()).or_insert((0, 0));
        if candidate.in_library {
            continue;
        }
        entry.0 += 1;
        if candidate.selected {
            entry.1 += 1;
        }
    }
    counts
        .into_iter()
        .map(|(bvid, (total, selected))| {
            (
                bvid,
                CollectionSelection {
                    all_selected: total > 0 && total == selected,
                },
            )
        })
        .collect()
}
