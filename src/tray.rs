use crate::MainWindow;
use slint::ComponentHandle;
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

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
            .with_icon(make_icon()?)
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

/// 生成一个 32x32 蓝色圆形托盘图标（RGBA，无需额外图像解码依赖）。
fn make_icon() -> Result<Icon, String> {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 14.5 {
                rgba.extend_from_slice(&[64, 140, 255, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| format!("生成托盘图标失败: {e}"))
}
