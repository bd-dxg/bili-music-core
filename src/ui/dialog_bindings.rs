use std::rc::Rc;

use crate::MainWindow;
use crate::ui::controller::UiController;

impl UiController {
    pub(crate) fn bind_dialogs(self: &Rc<Self>, ui: &MainWindow) {
        {
            let ctrl = Rc::clone(self);
            ui.on_playlist_more(move |playlist_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(playlist_id);
                    let prefill = ctrl.with_state(|state| state.open_edit_playlist_dialog(id));
                    if let Some((name, description)) = prefill {
                        ui.set_playlist_dialog_name(name.into());
                        ui.set_playlist_dialog_description(description.into());
                    }
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_open_create_playlist(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.open_create_playlist_dialog());
                    ui.set_playlist_dialog_name("".into());
                    ui.set_playlist_dialog_description("".into());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_playlist_dialog_cancel(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.cancel_playlist_dialog());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_playlist_dialog_confirm(move |name, description| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| {
                        state.confirm_playlist_dialog(name.as_str(), description.as_str())
                    });
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_playlist_dialog_delete(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.request_delete_playlist_from_dialog());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_more(move |song_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(song_id);
                    ctrl.with_state(|state| state.open_song_actions(id));
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_confirm_cancel(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.cancel_confirm_dialog());
                    ctrl.sync(&ui);
                    ctrl.finish_test_build_exit(false);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_confirm_accept(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.accept_confirm_dialog());
                    ctrl.apply_commands(&ui, commands);
                    ctrl.finish_test_build_exit(true);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_actions_cancel(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.cancel_song_actions());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_actions_remove(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands =
                        ctrl.with_state(|state| state.remove_song_from_playlist_action());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_actions_enqueue(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.enqueue_from_actions());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_actions_play_next(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.play_next_from_actions());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_song_actions_add_to_playlist(move |playlist_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(playlist_id);
                    let commands = ctrl.with_state(|state| {
                        state.add_song_to_playlist_from_actions(id)
                    });
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_add_songs_open(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.open_add_songs_dialog());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_add_songs_close(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.close_add_songs_dialog());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_add_songs_toggle(move |song_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(song_id);
                    ctrl.with_state(|state| state.toggle_add_candidate(id));
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_add_songs_confirm(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.confirm_add_songs());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_add_submit(move |query| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.submit_search(query.as_str()));
                    ctrl.apply_search_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_add_toggle(move |key| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.toggle_search_result(key.as_str()));
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_add_toggle_expand(move |key| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.toggle_search_expand(key.as_str()));
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_add_confirm(move |target| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let target = (target >= 0).then_some(i64::from(target));
                    let commands = ctrl.with_state(|state| state.confirm_search_add(target));
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_open_cache_manager(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.open_cache_dialog());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_dialog_close(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.close_cache_dialog());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_toggle(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.toggle_cache_command());
                    ctrl.apply_cache_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_retry_failed(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.retry_failed_cache_command());
                    ctrl.apply_cache_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_clear_request(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.request_clear_cache());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_consent_accept(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.accept_cache_consent());
                    ctrl.apply_cache_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cache_consent_decline(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.decline_cache_consent());
                    ctrl.apply_cache_command(&ui, command);
                }
            });
        }
    }
}
