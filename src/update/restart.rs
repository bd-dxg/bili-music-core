//! 进程内一次性重启请求：导入数据成功后置位，由 `main` 在事件循环退出后拉起新进程。

use std::sync::atomic::{AtomicBool, Ordering};

static RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);

/// 标记本次退出需要重新启动程序。
pub fn request_restart() {
    RESTART_REQUESTED.store(true, Ordering::SeqCst);
}

/// 读取并清除重启请求（每次退出只消费一次）。
pub fn take_restart_requested() -> bool {
    RESTART_REQUESTED.swap(false, Ordering::SeqCst)
}
