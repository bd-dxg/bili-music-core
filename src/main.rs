#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

// Phase 0 本地 WAV 引擎保留编译以维持依赖与既有文件不变，Phase 3B 不实例化也不调用它。
#[allow(dead_code)]
mod audio;
mod app_icon;
mod platform;
mod single_instance;
mod tray;
mod ui;

slint::include_modules!();

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use slint::{CloseRequestResponse, ComponentHandle};
use ui::UiController;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = match single_instance::acquire() {
        single_instance::Acquire::AlreadyRunning => {
            println!("bili-music-core 已在运行，已唤醒已有窗口");
            return Ok(());
        }
        single_instance::Acquire::Primary(instance) => instance,
    };
    platform::init_app_identity();
    let ui = MainWindow::new()?;
    ui.set_window_title(bili_music_core::test_build::window_title().into());
    ui.set_app_icon(app_icon::window_icon());
    ui.set_reward_image(app_icon::reward_image());
    let exit_on_close = Arc::new(AtomicBool::new(false));
    let controller = UiController::new(ui.as_weak(), Arc::clone(&exit_on_close));
    controller.bind(&ui);
    controller.sync(&ui);

    let close_controller = Rc::clone(&controller);
    let close_exit_flag = Arc::clone(&exit_on_close);
    ui.window().on_close_requested(move || {
        if close_exit_flag.load(Ordering::Relaxed) {
            close_controller.persist_session_before_quit();
            close_controller.launch_staged_before_quit();
            slint::quit_event_loop().ok();
        }
        CloseRequestResponse::HideWindow
    });

    ui.show()?;
    let _tray = tray::Tray::new(&ui)?;

    // 限时测试包：启动时检查一次，之后每小时再查一次（程序常驻托盘跨过到期时刻也提示）。
    controller.check_test_build_expiry();
    let expiry_controller = Rc::clone(&controller);
    let expiry_timer = slint::Timer::default();
    expiry_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(3600),
        move || {
            expiry_controller.check_test_build_expiry();
        },
    );

    // 重复启动时把已有实例的主窗口唤到前台（监听线程 → 事件循环线程）。
    let activate_ui = ui.as_weak();
    instance.listen(move || {
        let weak = activate_ui.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                tray::show_main_window(&ui);
            }
        });
    });

    let starter = Rc::clone(&controller);
    slint::Timer::single_shot(Duration::from_millis(0), move || {
        starter.start();
    });
    let update_starter = Rc::clone(&controller);
    slint::Timer::single_shot(Duration::from_secs(3), move || {
        update_starter.startup_update_check();
    });
    apply_window_chrome_when_ready(0);

    println!("bili-music-core 已启动（连接本地音乐库）");
    slint::run_event_loop_until_quit()?;

    drop(_tray);
    drop(controller);
    if bili_music_core::update::take_restart_requested() {
        println!("数据已导入，重新启动程序");
        // 先释放单实例锁，新进程启动时才不会被判为重复实例而直接退出。
        drop(instance);
        restart_process();
    } else {
        println!("已退出");
    }
    Ok(())
}

/// 导入数据后用同一可执行文件、同一启动参数启动新进程；失败只记录日志，不阻断退出。
fn restart_process() {
    let exe = std::env::current_exe()
        .map_err(|err| format!("获取程序路径失败: {err}"))
        .and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .spawn()
                .map(|_| ())
                .map_err(|err| format!("启动新进程失败: {err}"))
        });
    if let Err(err) = exe {
        eprintln!("[bili-music] {err}");
    }
}

/// 主窗口创建/显示是异步的：首次立即尝试，之后短暂等待重试任务栏大图标、启动居中与 DWM 圆角，最多约 1 秒。
fn apply_window_chrome_when_ready(attempt: u8) {
    let delay_ms = if attempt == 0 { 0 } else { 100 };
    slint::Timer::single_shot(Duration::from_millis(delay_ms), move || {
        let icon_done = app_icon::apply_taskbar_icon();
        let chrome_done = platform::apply_window_chrome();
        if !(icon_done && chrome_done) && attempt < 10 {
            apply_window_chrome_when_ready(attempt + 1);
        }
    });
}
