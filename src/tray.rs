use crate::MainWindow;
use slint::ComponentHandle;
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// 系统托盘：事件通过 Slint 的事件循环唤醒（事件驱动，无轮询）。
pub struct Tray {
    _tray: TrayIcon,
}

impl Tray {
    pub fn new(ui: &MainWindow) -> Result<Self, String> {
        let menu = Menu::new();
        let show_item = MenuItem::new("显示主窗口", true, None);
        let prev_item = MenuItem::new("上一首", true, None);
        let toggle_item = MenuItem::new("播放 / 暂停", true, None);
        let next_item = MenuItem::new("下一首", true, None);
        let separator = PredefinedMenuItem::separator();
        let quit_item = MenuItem::new("退出", true, None);
        menu.append_items(&[
            &show_item,
            &prev_item,
            &toggle_item,
            &next_item,
            &separator,
            &quit_item,
        ])
        .map_err(|e| format!("创建托盘菜单失败: {e}"))?;

        #[derive(Clone, Copy)]
        enum TrayCommand {
            Show,
            Previous,
            TogglePlay,
            Next,
            Quit,
        }

        let show_id = show_item.id().clone();
        let prev_id = prev_item.id().clone();
        let toggle_id = toggle_item.id().clone();
        let next_id = next_item.id().clone();
        let quit_id = quit_item.id().clone();

        let ui_weak = ui.as_weak();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let command = if event.id == show_id {
                Some(TrayCommand::Show)
            } else if event.id == prev_id {
                Some(TrayCommand::Previous)
            } else if event.id == toggle_id {
                Some(TrayCommand::TogglePlay)
            } else if event.id == next_id {
                Some(TrayCommand::Next)
            } else if event.id == quit_id {
                Some(TrayCommand::Quit)
            } else {
                None
            };
            let Some(command) = command else { return };
            let weak = ui_weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    match command {
                        TrayCommand::Show => show_main_window(&ui),
                        TrayCommand::Previous => ui.invoke_play_prev(),
                        TrayCommand::TogglePlay => ui.invoke_toggle_play(),
                        TrayCommand::Next => ui.invoke_play_next(),
                        TrayCommand::Quit => ui.invoke_quit_app(),
                    }
                }
            });
        })));

        let ui_weak = ui.as_weak();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let weak = ui_weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        show_main_window(&ui);
                    }
                });
            }
        }));

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("BiliMusic Native")
            .with_icon(crate::app_icon::tray_icon()?)
            .build()
            .map_err(|e| format!("创建托盘图标失败: {e}"))?;

        Ok(Self { _tray: tray })
    }
}

/// 从托盘恢复主窗口：先解除最小化再显示（关闭窗口隐藏后同样适用）。
fn show_main_window(ui: &MainWindow) {
    ui.window().set_minimized(false);
    let _ = ui.show();
}

/// 全局热键切换主窗口：可见且未最小化时隐藏，否则恢复并显示。
pub(crate) fn toggle_main_window(ui: &MainWindow) {
    let window = ui.window();
    if window.is_visible() && !window.is_minimized() {
        let _ = ui.hide();
    } else {
        show_main_window(ui);
    }
}
