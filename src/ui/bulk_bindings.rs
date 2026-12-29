use std::rc::Rc;

use crate::MainWindow;
use crate::ui::controller::UiController;

impl UiController {
    pub(crate) fn bind_bulk(self: &Rc<Self>, ui: &MainWindow) {
        {
            let ctrl = Rc::clone(self);
            ui.on_toggle_bulk_mode(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.toggle_bulk_mode());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_bulk_clear(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.clear_bulk_selection());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_bulk_enqueue(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.bulk_enqueue_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_bulk_play_next(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let command = ctrl.with_state(|state| state.bulk_play_next_command());
                    ctrl.apply_playback_command(&ui, command);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_bulk_remove_from_playlist(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.request_bulk_remove_from_playlist());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_reorder_songs(move |from, to| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| {
                        state.reorder_songs_command(from.max(0) as usize, to.max(0) as usize)
                    });
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
    }
}
