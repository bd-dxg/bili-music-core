// Phase 0 本地 WAV 引擎保留编译以维持依赖与既有文件不变，Phase 3B 不实例化也不调用它。
#[allow(dead_code)]
mod audio;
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

    println!("BiliMusic Native 已启动（连接本地音乐库）");
    slint::run_event_loop_until_quit()?;

    drop(_tray);
    drop(controller);
    println!("已退出");
    Ok(())
}
