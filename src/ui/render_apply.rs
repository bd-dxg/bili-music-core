use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::ui::render::UiSnapshot;
use crate::{MainWindow, Theme};

impl UiSnapshot {
    pub(crate) fn apply(self, ui: &MainWindow) {
        ui.global::<Theme>().set_light_mode(self.light_theme);
        let queue_count = self.queue_items.len() as i32;
        ui.set_songs(model(self.songs));
        ui.set_playlists(model(self.playlists));
        ui.set_queue_items(model(self.queue_items));
        ui.set_queue_count(queue_count);
        ui.set_add_dialog_candidates(model(self.add_candidates));
        ui.set_page_title(self.page_title.into());
        ui.set_page_subtitle(self.page_subtitle.into());
        ui.set_active_nav(self.active_nav.into());
        ui.set_active_playlist_id(self.active_playlist_id);
        ui.set_empty_title(self.empty_title.into());
        ui.set_empty_hint(self.empty_hint.into());
        ui.set_loading(self.loading);
        ui.set_loading_more(self.loading_more);
        ui.set_has_more(self.has_more);
        ui.set_notice_text(self.notice_text.into());
        ui.set_notice_error(self.notice_error);
        ui.set_bulk_mode(self.bulk_mode);
        ui.set_bulk_selected_count(self.bulk_selected_count);
        ui.set_bulk_remove_label(self.bulk_remove_label.into());
        ui.set_current_title(self.current_title.into());
        ui.set_current_artist(self.current_artist.into());
        ui.set_current_duration(self.current_duration.into());
        ui.set_current_time(self.current_time.into());
        ui.set_current_accent(self.current_accent);
        ui.set_current_cover(self.current_cover);
        ui.set_current_favorite(self.current_favorite);
        ui.set_current_previewing(self.current_previewing);
        ui.set_playing(self.playing);
        ui.set_progress_ratio(self.progress_ratio);
        ui.set_volume_ratio(self.volume_ratio);
        ui.set_volume_text(self.volume_text.into());
        ui.set_mode_label(self.mode_label.into());
        ui.set_playlist_dialog_open(self.playlist_dialog_open);
        ui.set_playlist_dialog_title(self.playlist_dialog_title.into());
        ui.set_playlist_dialog_hint(self.playlist_dialog_hint.into());
        ui.set_playlist_dialog_confirm_label(self.playlist_dialog_confirm_label.into());
        ui.set_playlist_dialog_error(self.playlist_dialog_error.into());
        ui.set_playlist_dialog_allow_delete(self.playlist_dialog_allow_delete);
        ui.set_confirm_open(self.confirm_open);
        ui.set_confirm_title(self.confirm_title.into());
        ui.set_confirm_message(self.confirm_message.into());
        ui.set_confirm_emphasis(self.confirm_emphasis.into());
        ui.set_confirm_label(self.confirm_label.into());
        ui.set_song_actions_open(self.song_actions_open);
        ui.set_song_actions_title(self.song_actions_title.into());
        ui.set_song_actions_can_remove(self.song_actions_can_remove);
        ui.set_song_actions_remove_label(self.song_actions_remove_label.into());
        ui.set_add_dialog_open(self.add_dialog_open);
        ui.set_add_dialog_playlist(self.add_dialog_playlist.into());
        ui.set_add_dialog_error(self.add_dialog_error.into());
        ui.set_add_dialog_loading(self.add_dialog_loading);
        ui.set_add_dialog_selected_count(self.add_dialog_selected_count);
        ui.set_search_dialog_searching(self.search_dialog_searching);
        ui.set_search_dialog_has_searched(self.search_dialog_has_searched);
        ui.set_search_dialog_error(self.search_dialog_error.into());
        ui.set_search_dialog_selected_count(self.search_dialog_selected_count);
        ui.set_search_dialog_submitting(self.search_dialog_submitting);
        ui.set_search_dialog_results(model(self.search_results));
        ui.set_cache_consent_open(self.cache_consent_open);
        ui.set_cache_dialog_open(self.cache_dialog_open);
        ui.set_cache_enabled(self.cache_enabled);
        ui.set_cache_toggle_label(self.cache_toggle_label.into());
        ui.set_cache_usage_text(self.cache_usage_text.into());
        ui.set_cache_count_text(self.cache_count_text.into());
        ui.set_cache_has_failed(self.cache_has_failed);
        ui.set_cache_can_clear(self.cache_can_clear);
        ui.set_settings_open(self.settings_open);
        ui.set_close_to_tray(self.close_to_tray);
        ui.set_hotkey_play_pause(self.hotkey_play_pause.into());
        ui.set_hotkey_previous(self.hotkey_previous.into());
        ui.set_hotkey_next(self.hotkey_next.into());
        ui.set_hotkey_toggle_window(self.hotkey_toggle_window.into());
        ui.set_hotkey_capturing(self.hotkey_capturing);
        ui.set_hotkey_capture_title(self.hotkey_capture_title.into());
        ui.set_hotkey_input(self.hotkey_input.into());
        ui.set_settings_error(self.settings_error.into());
        ui.set_update_mode(self.update_mode);
        ui.set_current_version(self.current_version.into());
        ui.set_update_status(self.update_status.into());
        ui.set_update_check_enabled(self.update_check_enabled);
        ui.set_update_check_label(self.update_check_label.into());
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}
