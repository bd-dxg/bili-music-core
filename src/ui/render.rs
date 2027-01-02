use crate::platform::GlobalHotKey;
use crate::ui::cache::format_bytes;
use crate::ui::model::ActiveView;
use crate::ui::render_models;
use crate::ui::render_text::{empty_state, page_header, player_fields, playlist_dialog_fields};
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
    pub(crate) empty_title: String,
    pub(crate) empty_hint: String,
    pub(crate) loading: bool,
    pub(crate) loading_more: bool,
    pub(crate) has_more: bool,
    pub(crate) notice_text: String,
    pub(crate) notice_error: bool,
    pub(crate) bulk_mode: bool,
    pub(crate) bulk_selected_count: i32,
    pub(crate) bulk_remove_label: String,
    pub(crate) current_title: String,
    pub(crate) current_artist: String,
    pub(crate) current_duration: String,
    pub(crate) current_time: String,
    pub(crate) current_accent: i32,
    pub(crate) current_cover: slint::Image,
    pub(crate) current_favorite: bool,
    /// 底栏当前显示的是试听歌曲（心形置灰、显示「试听」标记）。
    pub(crate) current_previewing: bool,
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
    pub(crate) confirm_emphasis: String,
    pub(crate) confirm_label: String,
    pub(crate) song_actions_open: bool,
    pub(crate) song_actions_title: String,
    pub(crate) song_actions_can_remove: bool,
    pub(crate) song_actions_remove_label: String,
    pub(crate) add_dialog_open: bool,
    pub(crate) add_dialog_playlist: String,
    pub(crate) add_dialog_error: String,
    pub(crate) add_dialog_loading: bool,
    pub(crate) add_dialog_selected_count: i32,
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
    pub(crate) cache_can_clear: bool,
    pub(crate) light_theme: bool,
    pub(crate) search_results: Vec<SearchResultItem>,
    pub(crate) settings_open: bool,
    pub(crate) close_to_tray: bool,
    pub(crate) hotkey_play_pause: String,
    pub(crate) hotkey_previous: String,
    pub(crate) hotkey_next: String,
    pub(crate) hotkey_toggle_window: String,
    pub(crate) hotkey_capturing: i32,
    pub(crate) hotkey_capture_title: String,
    pub(crate) hotkey_input: String,
    pub(crate) settings_error: String,
    pub(crate) update_mode: i32,
    pub(crate) current_version: String,
    pub(crate) update_status: String,
    pub(crate) update_check_enabled: bool,
    pub(crate) update_check_label: String,
}

pub(crate) fn snapshot(state: &AppState) -> UiSnapshot {
    let active_playlist_id = render_models::active_playlist_id(state);
    let songs = render_models::song_items(state);
    let playlists = render_models::playlist_items(state, active_playlist_id);
    let queue_items = render_models::queue_items(state);
    let add_candidates = render_models::add_candidates(state);
    let search_results = render_models::search_results(state);
    let current_cover = state
        .current_song
        .as_ref()
        .map(|song| state.cover_image(&song.cover))
        .unwrap_or_default();

    let (page_title, page_subtitle, active_nav) = page_header(state);
    let bulk_remove_label = match state.active_view {
        ActiveView::Playlist(id) if state.is_favorites_playlist(id) => "取消收藏",
        _ => "从歌单移除",
    }
    .to_string();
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
    let song_actions_remove_label = song_actions
        .and_then(|d| d.playlist_id)
        .map(|id| {
            if state.is_favorites_playlist(id) {
                "取消收藏".to_string()
            } else {
                "从当前歌单移除".to_string()
            }
        })
        .unwrap_or_default();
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
        empty_title,
        empty_hint,
        loading: state.view_loading,
        loading_more: state.loading_more,
        has_more: state.has_more(),
        notice_text,
        notice_error,
        bulk_mode: state.bulk_mode,
        bulk_selected_count: state.bulk_selected_count() as i32,
        bulk_remove_label,
        current_title,
        current_artist,
        current_duration,
        current_time,
        current_accent,
        current_cover,
        current_favorite,
        current_previewing: state.preview.is_some(),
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
        confirm_emphasis: confirm.map(|d| d.emphasis().to_string()).unwrap_or_default(),
        confirm_label: confirm
            .map(|d| d.confirm_label.clone())
            .unwrap_or_else(|| "确认".to_string()),
        song_actions_open: song_actions.is_some(),
        song_actions_title: song_actions.map(|d| d.title.clone()).unwrap_or_default(),
        song_actions_can_remove: song_actions.is_some_and(|d| d.playlist_id.is_some()),
        song_actions_remove_label,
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
        cache_can_clear: state.cache_used_bytes > 0
            || state.cache_ready_count > 0
            || state.cache_failed_count > 0,
        light_theme: state.light_theme,
        search_results,
        settings_open: state.settings_open,
        close_to_tray: state.close_to_tray,
        hotkey_play_pause: state.hotkeys.label_for(GlobalHotKey::PlayPause),
        hotkey_previous: state.hotkeys.label_for(GlobalHotKey::Previous),
        hotkey_next: state.hotkeys.label_for(GlobalHotKey::Next),
        hotkey_toggle_window: state.hotkeys.label_for(GlobalHotKey::ToggleWindow),
        hotkey_capturing: state.hotkey_capturing,
        hotkey_capture_title: state.hotkey_capture_title(),
        hotkey_input: state.hotkey_input.clone(),
        settings_error: state.settings_error.clone(),
        update_mode: state.update_mode_index(),
        current_version: state.current_version_text(),
        update_status: state.update_status_text(),
        update_check_enabled: state.update_check_enabled(),
        update_check_label: state.update_check_label(),
    }
}
