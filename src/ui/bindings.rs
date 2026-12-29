use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, TimerMode};

use crate::MainWindow;
use crate::ui::controller::UiController;

impl UiController {
    fn schedule_search(self: &Rc<Self>) {
        let weak_ctrl = Rc::downgrade(self);
        let weak_ui = self.ui.clone();
        self.search_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(200),
            move || {
                if let (Some(ctrl), Some(ui)) = (weak_ctrl.upgrade(), weak_ui.upgrade()) {
                    let commands = ctrl.with_state(|state| state.request_search_refresh());
                    ctrl.apply_commands(&ui, commands);
                }
            },
        );
    }

    pub fn bind(self: &Rc<Self>, ui: &MainWindow) {
        self.bind_dialogs(ui);
        self.bind_bulk(ui);
        self.bind_settings(ui);
        {
            let ctrl = Rc::clone(self);
            ui.on_navigate_library(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.search_timer.stop();
                    let commands = ctrl.with_state(|state| state.navigate_library());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_navigate_favorites(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.search_timer.stop();
                    let commands = ctrl.with_state(|state| state.navigate_favorites());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_navigate_history(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.search_timer.stop();
                    let commands = ctrl.with_state(|state| state.navigate_history());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_clear_history_request(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.request_clear_history());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_select_playlist(move |playlist_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.search_timer.stop();
                    let id = i64::from(playlist_id);
                    let commands = ctrl.with_state(|state| state.select_playlist(id));
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_changed(move |query| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.edit_search(query.as_str()));
                    ctrl.sync(&ui);
                    ctrl.schedule_search();
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_select_song(move |song_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(song_id);
                    let command = ctrl.with_state(|state| state.clicked_song(id));
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_select_queue_song(move |song_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(song_id);
                    let command = ctrl.with_state(|state| state.select_queue_song_command(id));
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_queue_remove(move |index| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let index = index.max(0) as usize;
                    let command =
                        ctrl.with_state(|state| state.remove_queue_item_command(index));
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_queue_move_up(move |index| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let from = index.max(0) as usize;
                    let command = ctrl.with_state(|state| {
                        state.move_queue_item_command(from, from.saturating_sub(1))
                    });
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_queue_move_down(move |index| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let from = index.max(0) as usize;
                    let command = ctrl.with_state(|state| {
                        state.move_queue_item_command(from, from.saturating_add(1))
                    });
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_queue_clear(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.request_clear_queue());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_toggle_favorite(move |song_id| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let id = i64::from(song_id);
                    let commands = ctrl.with_state(|state| state.request_toggle_favorite(id));
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_toggle_current_favorite(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.request_toggle_current_favorite());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_toggle_play(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.toggle_play_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_play_prev(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.play_prev_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_play_next(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.play_next_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_seek(move |ratio| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.seek_command(ratio));
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_set_volume(move |ratio| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.set_volume_command(ratio));
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cycle_mode(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.cycle_mode_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_load_more(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.load_more());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_dismiss_notice(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.clear_notice());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_quit_app(move || {
                ctrl.persist_session_before_quit();
                if let Some(ui) = ctrl.ui.upgrade() {
                    ui.hide().ok();
                }
                slint::quit_event_loop().ok();
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_search_add_open(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    if ctrl.with_state(|state| state.open_search_dialog()) {
                        ui.set_search_dialog_query("".into());
                    }
                    ctrl.sync(&ui);
                }
            });
        }
    }
}
