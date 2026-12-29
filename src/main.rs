// Phase 0 本地 WAV 引擎保留编译以维持依赖与既有文件不变，Phase 3B 不实例化也不调用它。
#[allow(dead_code)]
mod audio;
mod app_icon;
mod platform;
mod tray;
mod ui;

slint::include_modules!();

use std::rc::Rc;
use std::time::Duration;

use slint::{CloseRequestResponse, ComponentHandle};
use ui::UiController;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    platform::init_app_identity();
    let ui = MainWindow::new()?;
    ui.set_app_icon(app_icon::window_icon());
    let controller = UiController::new(ui.as_weak());
    controller.bind(&ui);
    controller.sync(&ui);

    ui.window()
        .on_close_requested(|| CloseRequestResponse::HideWindow);

    ui.show()?;
    let _tray = tray::Tray::new(&ui)?;

    let starter = Rc::clone(&controller);
    slint::Timer::single_shot(Duration::from_millis(0), move || {
        starter.start();
    });
    apply_taskbar_icon_when_ready(0);

    println!("BiliMusic Native 已启动（连接本地音乐库）");
    slint::run_event_loop_until_quit()?;

    drop(_tray);
    drop(controller);
    println!("已退出");
    Ok(())
}

/// 主窗口创建/显示是异步的：短暂等待后设置任务栏大图标，最多重试约 1 秒。
fn apply_taskbar_icon_when_ready(attempt: u8) {
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        if !app_icon::apply_taskbar_icon() && attempt < 10 {
            apply_taskbar_icon_when_ready(attempt + 1);
        }
    });
}
