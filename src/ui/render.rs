use crate::ui::cache::{cache_display, format_bytes};
use crate::ui::model::ActiveView;
use crate::ui::render_text::{empty_state, page_header, player_fields, playlist_dialog_fields};
use crate::ui::render_text::{format_time, to_slint_id};
use crate::ui::state::AppState;
use crate::{PlaylistItem, QueueItem, SearchResultItem, SelectableSong, SongItem};

pub(crate) struct UiSnapshot {
    pub(crate) songs: Vec<SongItem>,
    pub(crate) playlists: Vec<PlaylistItem>,
    pub(crate) queue_items: Vec<QueueItem>,
    pub(crate) add_candidates: Vec<SelectableSong>,
    pub(crate) page_title: String,
    pub(crate) page_subtitle: String,
    pub(crate) active_nav: String,
    pub(crate) active_playlist_id: i32,
    pub(crate) search_text: String,
    pub(crate) empty_title: String,
    pub(crate) empty_hint: String,
    pub(crate) loading: bool,
    pub(crate) loading_more: bool,
    pub(crate) has_more: bool,
    pub(crate) notice_text: String,
    pub(crate) notice_error: bool,
    pub(crate) current_title: String,
    pub(crate) current_artist: String,
    pub(crate) current_duration: String,
    pub(crate) current_time: String,
    pub(crate) current_accent: i32,
    pub(crate) current_favorite: bool,
    pub(crate) playing: bool,
    pub(crate) progress_ratio: f32,
    pub(crate) volume_ratio: f32,
    pub(crate) volume_text: String,
    pub(crate) mode_label: String,
    pub(crate) playlist_dialog_open: bool,
    pub(crate) playlist_dialog_title: String,
    pub(crate) playlist_dialog_hint: String,
    pub(crate) playlist_dialog_confirm_label: String,
    pub(crate) playlist_dialog_error: String,
    pub(crate) playlist_dialog_allow_delete: bool,
    pub(crate) confirm_open: bool,
    pub(crate) confirm_title: String,
    pub(crate) confirm_message: String,
    pub(crate) confirm_label: String,
    pub(crate) song_actions_open: bool,
    pub(crate) song_actions_title: String,
    pub(crate) song_actions_can_remove: bool,
    pub(crate) add_dialog_open: bool,
    pub(crate) add_dialog_playlist: String,
    pub(crate) add_dialog_error: String,
    pub(crate) add_dialog_loading: bool,
    pub(crate) add_dialog_selected_count: i32,
    pub(crate) search_dialog_open: bool,
    pub(crate) search_dialog_searching: bool,
    pub(crate) search_dialog_has_searched: bool,
    pub(crate) search_dialog_error: String,
    pub(crate) search_dialog_selected_count: i32,
    pub(crate) search_dialog_submitting: bool,
    pub(crate) cache_consent_open: bool,
    pub(crate) cache_dialog_open: bool,
    pub(crate) cache_enabled: bool,
    pub(crate) cache_toggle_label: String,
    pub(crate) cache_usage_text: String,
    pub(crate) cache_count_text: String,
    pub(crate) cache_has_failed: bool,
    pub(crate) search_results: Vec<SearchResultItem>,
}

pub(crate) fn snapshot(state: &AppState) -> UiSnapshot {
    let current_id = state.current_song.as_ref().map(|song| song.id);
    let songs: Vec<SongItem> = state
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
                duration: format_time(song.duration).into(),
                favorite: song.favorite,
                accent: song.accent,
                selected: state.selected_id == Some(song.id),
                current: current_id == Some(song.id),
                cache_text: cache_text.into(),
                cache_state,
            }
        })
        .collect();

    let active_playlist_id = match state.active_view {
        ActiveView::Playlist(id) => to_slint_id(id),
        _ => -1,
    };
    let playlists: Vec<PlaylistItem> = state
        .playlists
        .iter()
        .map(|playlist| PlaylistItem {
            id: to_slint_id(playlist.id),
            name: playlist.name.clone().into(),
            description: playlist.description.clone().into(),
            count_text: format!("{} 首", playlist.song_count).into(),
            selected: active_playlist_id == to_slint_id(playlist.id),
        })
        .collect();

    let queue_items: Vec<QueueItem> = state
        .playback_queue
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let (cache_text, _) = cache_display(state.cache_status_for(&item.bvid, item.cid));
            QueueItem {
                id: to_slint_id(item.song_id),
                index_text: format!("{}", index + 1).into(),
                title: item.title.clone().into(),
                artist: item.artist.clone().into(),
                current: state.playback_current_index == Some(index),
                cache_text: cache_text.into(),
            }
        })
        .collect();

    let add_candidates: Vec<SelectableSong> = state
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
        .unwrap_or_default();

    let search_results: Vec<SearchResultItem> = state
        .search_dialog
        .as_ref()
        .map(|dialog| {
            dialog
                .results
                .iter()
                .enumerate()
                .map(|(index, candidate)| SearchResultItem {
                    key: candidate.card.key().into(),
                    title: candidate.card.title.clone().into(),
                    artist: if candidate.card.artist.is_empty() {
                        "未知UP主".to_string()
                    } else {
                        candidate.card.artist.clone()
                    }
                    .into(),
                    bvid: candidate.card.bvid.clone().into(),
                    duration: format_time(candidate.card.duration).into(),
                    accent: (index % 6) as i32,
                    in_library: candidate.in_library,
                    selected: candidate.selected && !candidate.in_library,
                })
                .collect()
        })
        .unwrap_or_default();

    let (page_title, page_subtitle, active_nav) = page_header(state);
    let (empty_title, empty_hint) = empty_state(state);
    let (notice_text, notice_error) = state
        .notice
        .as_ref()
        .map(|notice| (notice.text.clone(), notice.is_error))
        .unwrap_or_default();
    let (
        current_title,
        current_artist,
        current_duration,
        current_time,
        current_accent,
        current_favorite,
    ) = player_fields(state);

    let (
        playlist_dialog_open,
        playlist_dialog_title,
        playlist_dialog_hint,
        playlist_dialog_confirm_label,
        playlist_dialog_allow_delete,
    ) = playlist_dialog_fields(state);

    let confirm = state.confirm_dialog.as_ref();
    let song_actions = state.song_actions.as_ref();
    let add_dialog = state.add_dialog.as_ref();
    let search_dialog = state.search_dialog.as_ref();

    UiSnapshot {
        songs,
        playlists,
        queue_items,
        add_candidates,
        page_title,
        page_subtitle,
        active_nav,
        active_playlist_id,
        search_text: state.search_text.clone(),
        empty_title,
        empty_hint,
        loading: state.view_loading,
        loading_more: state.loading_more,
        has_more: state.has_more(),
        notice_text,
        notice_error,
        current_title,
        current_artist,
        current_duration,
        current_time,
        current_accent,
        current_favorite,
        playing: state.playing,
        progress_ratio: state.progress,
        volume_ratio: state.volume,
        volume_text: format!("{}%", (state.volume * 100.0).round() as i32),
        mode_label: state.mode.label().to_string(),
        playlist_dialog_open,
        playlist_dialog_title,
        playlist_dialog_hint,
        playlist_dialog_confirm_label,
        playlist_dialog_error: state.playlist_dialog_error.clone(),
        playlist_dialog_allow_delete,
        confirm_open: confirm.is_some(),
        confirm_title: confirm.map(|d| d.title.clone()).unwrap_or_default(),
        confirm_message: confirm.map(|d| d.message.clone()).unwrap_or_default(),
        confirm_label: confirm
            .map(|d| d.confirm_label.clone())
            .unwrap_or_else(|| "确认".to_string()),
        song_actions_open: song_actions.is_some(),
        song_actions_title: song_actions.map(|d| d.title.clone()).unwrap_or_default(),
        song_actions_can_remove: song_actions.is_some_and(|d| d.playlist_id.is_some()),
        add_dialog_open: add_dialog.is_some(),
        add_dialog_playlist: add_dialog
            .map(|d| d.playlist_name.clone())
            .unwrap_or_default(),
        add_dialog_error: add_dialog.map(|d| d.error.clone()).unwrap_or_default(),
        add_dialog_loading: add_dialog.is_some_and(|d| d.loading),
        add_dialog_selected_count: add_dialog
            .map(|d| {
                d.candidates
                    .iter()
                    .filter(|c| d.selected.contains(&c.id) && !c.in_playlist)
                    .count() as i32
            })
            .unwrap_or(0),
        search_dialog_open: search_dialog.is_some(),
        search_dialog_searching: search_dialog.is_some_and(|dialog| dialog.searching),
        search_dialog_has_searched: search_dialog.is_some_and(|dialog| dialog.has_searched),
        search_dialog_error: search_dialog
            .map(|dialog| dialog.error.clone())
            .unwrap_or_default(),
        search_dialog_selected_count: search_dialog
            .map(|dialog| {
                dialog
                    .results
                    .iter()
                    .filter(|candidate| candidate.selected && !candidate.in_library)
                    .count() as i32
            })
            .unwrap_or(0),
        search_dialog_submitting: search_dialog.is_some_and(|dialog| dialog.submitting),
        cache_consent_open: state.cache_consent_prompt,
        cache_dialog_open: state.cache_dialog_open,
        cache_enabled: state.cache_enabled,
        cache_toggle_label: if state.cache_enabled {
            "关闭缓存".to_string()
        } else {
            "启用缓存".to_string()
        },
        cache_usage_text: format!(
            "{} / {}",
            format_bytes(state.cache_used_bytes),
            format_bytes(state.cache_limit_bytes)
        ),
        cache_count_text: format!(
            "已缓存 {} 首 · 失败 {} 首",
            state.cache_ready_count, state.cache_failed_count
        ),
        cache_has_failed: state.cache_failed_count > 0,
        search_results,
    }
}
