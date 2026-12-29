use std::rc::Rc;

use crate::MainWindow;
use crate::platform::HotKeyConfig;
use crate::ui::controller::UiController;
use crate::ui::model::WorkerCommand;

impl UiController {
    pub(crate) fn bind_settings(self: &Rc<Self>, ui: &MainWindow) {
        {
            let ctrl = Rc::clone(self);
            ui.on_open_settings(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.open_settings());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_settings_close(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.close_settings());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_set_close_to_tray(move |to_tray| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.set_close_to_tray_command(to_tray));
                    ctrl.set_exit_on_close(!to_tray);
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_toggle_autostart(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let commands = ctrl.with_state(|state| state.toggle_autostart_command());
                    ctrl.apply_commands(&ui, commands);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_begin_hotkey_capture(move |index| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.begin_hotkey_capture(index));
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_cancel_hotkey_capture(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    ctrl.with_state(|state| state.cancel_hotkey_capture());
                    ctrl.sync(&ui);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_confirm_hotkey_capture(move |input| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let config =
                        ctrl.with_state(|state| state.confirm_hotkey_capture(input.as_str()));
                    apply_hotkeys(&ctrl, &ui, config);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_pick_hotkey_key(move |token| {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let config =
                        ctrl.with_state(|state| state.confirm_hotkey_capture(token.as_str()));
                    apply_hotkeys(&ctrl, &ui, config);
                }
            });
        }
        {
            let ctrl = Rc::clone(self);
            ui.on_reset_hotkeys(move || {
                if let Some(ui) = ctrl.ui.upgrade() {
                    let config = ctrl.with_state(|state| state.reset_hotkeys());
                    apply_hotkeys(&ctrl, &ui, Some(config));
                }
            });
        }
    }
}

fn apply_hotkeys(ctrl: &Rc<UiController>, ui: &MainWindow, config: Option<HotKeyConfig>) {
    let Some(config) = config else {
        ctrl.sync(ui);
        return;
    };
    ctrl.update_hotkeys(config);
    let commands = vec![WorkerCommand::SavePreferences {
        volume: None,
        play_mode: None,
        close_to_tray: None,
        autostart: None,
        hotkeys_json: Some(config.to_json()),
    }];
    ctrl.apply_commands(ui, commands);
}
