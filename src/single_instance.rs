//! 单实例运行：同一登录会话内只允许运行一个进程；
//! 重复启动不会新开窗口，而是把已有实例的主窗口唤到前台。

/// 单实例锁与唤醒事件名称前缀（`Local\` 表示按登录会话隔离）。
const INSTANCE_BASE: &str = "Local\\bili-music-core";

/// 获取单实例锁：已有实例在运行时立即发出唤醒信号。
pub fn acquire() -> Acquire {
    imp::acquire(INSTANCE_BASE)
}

/// 获取单实例锁的结果。
pub enum Acquire {
    /// 本进程是唯一实例，负责监听后续重复启动。
    Primary(PrimaryInstance),
    /// 已有实例在运行，已发出唤醒信号，本进程应立即退出。
    AlreadyRunning,
}

/// 唯一实例持有者：进程存活期间一直持有，Drop 时释放锁。
pub struct PrimaryInstance {
    inner: imp::Primary,
}

impl PrimaryInstance {
    /// 启动后台监听线程：每次收到重复启动信号时调用 `on_activate`。
    /// 重复调用无效（只启动一次监听）。
    pub fn listen(&self, on_activate: impl Fn() + Send + 'static) {
        self.inner.listen(on_activate);
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Mutex;
    use std::thread::{self, JoinHandle};

    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForMultipleObjects,
    };
    use windows::core::PCWSTR;

    use super::{Acquire, PrimaryInstance};

    /// Win32 句柄传递到监听线程时需要显式声明线程安全。
    #[derive(Clone, Copy)]
    struct SendHandle(HANDLE);
    unsafe impl Send for SendHandle {}

    impl SendHandle {
        fn handle(self) -> HANDLE {
            self.0
        }
    }

    struct Listener {
        stop: HANDLE,
        join: JoinHandle<()>,
    }

    pub struct Primary {
        mutex: Option<HANDLE>,
        activate: Option<HANDLE>,
        listener: Mutex<Option<Listener>>,
    }

    impl Primary {
        fn disabled() -> Self {
            Self {
                mutex: None,
                activate: None,
                listener: Mutex::new(None),
            }
        }

        pub fn listen(&self, on_activate: impl Fn() + Send + 'static) {
            let Some(activate) = self.activate else {
                return;
            };
            let Ok(mut slot) = self.listener.lock() else {
                return;
            };
            if slot.is_some() {
                return;
            }
            let stop = match unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
                Ok(handle) => handle,
                Err(err) => {
                    eprintln!("[bili-music] 创建单实例监听停止事件失败: {err}");
                    return;
                }
            };
            let activate = SendHandle(activate);
            let stop_for_thread = SendHandle(stop);
            let join = thread::Builder::new()
                .name("bili-music-single-instance".to_string())
                .spawn(move || {
                    let handles = [activate.handle(), stop_for_thread.handle()];
                    loop {
                        let result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                        // 只有唤醒事件（索引 0）触发才通知；停止事件或失败直接结束监听。
                        if result != WAIT_OBJECT_0 {
                            break;
                        }
                        on_activate();
                    }
                });
            match join {
                Ok(join) => *slot = Some(Listener { stop, join }),
                Err(err) => {
                    eprintln!("[bili-music] 创建单实例监听线程失败: {err}");
                    unsafe {
                        let _ = CloseHandle(stop);
                    }
                }
            }
        }
    }

    impl Drop for Primary {
        fn drop(&mut self) {
            if let Ok(mut slot) = self.listener.lock()
                && let Some(listener) = slot.take()
            {
                unsafe {
                    let _ = SetEvent(listener.stop);
                }
                let _ = listener.join.join();
                unsafe {
                    let _ = CloseHandle(listener.stop);
                }
            }
            unsafe {
                if let Some(activate) = self.activate.take() {
                    let _ = CloseHandle(activate);
                }
                if let Some(mutex) = self.mutex.take() {
                    let _ = CloseHandle(mutex);
                }
            }
        }
    }

    pub fn acquire(base: &str) -> Acquire {
        let activate_name = to_wide(&format!("{base}-activate"));
        // 先建唤醒事件再建互斥量：即使重复实例抢在监听线程启动前发出信号，
        // 自动重置事件也会保留信号，监听线程启动后立即收到。
        let activate = match unsafe {
            CreateEventW(None, false, false, PCWSTR(activate_name.as_ptr()))
        } {
            Ok(handle) => handle,
            Err(err) => {
                eprintln!("[bili-music] 创建单实例唤醒事件失败，跳过单实例保护: {err}");
                return Acquire::Primary(PrimaryInstance {
                    inner: Primary::disabled(),
                });
            }
        };
        let mutex_name = to_wide(&format!("{base}-instance"));
        let mutex = match unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) } {
            Ok(handle) => handle,
            Err(err) => {
                unsafe {
                    let _ = CloseHandle(activate);
                }
                eprintln!("[bili-music] 创建单实例互斥量失败，跳过单实例保护: {err}");
                return Acquire::Primary(PrimaryInstance {
                    inner: Primary::disabled(),
                });
            }
        };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = SetEvent(activate);
                let _ = CloseHandle(activate);
                let _ = CloseHandle(mutex);
            }
            return Acquire::AlreadyRunning;
        }
        Acquire::Primary(PrimaryInstance {
            inner: Primary {
                mutex: Some(mutex),
                activate: Some(activate),
                listener: Mutex::new(None),
            },
        })
    }

    fn to_wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Acquire, PrimaryInstance};

    pub struct Primary;

    impl Primary {
        pub fn listen(&self, _on_activate: impl Fn() + Send + 'static) {}
    }

    pub fn acquire(_base: &str) -> Acquire {
        Acquire::Primary(PrimaryInstance { inner: Primary })
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_reports_already_running() {
        let base = format!("Local\\bili-music-core-test-lock-{}", std::process::id());
        let Acquire::Primary(primary) = imp::acquire(&base) else {
            panic!("首次获取应为唯一实例");
        };
        assert!(matches!(imp::acquire(&base), Acquire::AlreadyRunning));
        drop(primary);
        assert!(matches!(imp::acquire(&base), Acquire::Primary(_)));
    }

    #[test]
    fn second_acquire_wakes_primary_listener() {
        let base = format!("Local\\bili-music-core-test-wake-{}", std::process::id());
        let Acquire::Primary(primary) = imp::acquire(&base) else {
            panic!("首次获取应为唯一实例");
        };
        let (tx, rx) = std::sync::mpsc::channel();
        primary.listen(move || {
            let _ = tx.send(());
        });
        assert!(matches!(imp::acquire(&base), Acquire::AlreadyRunning));
        rx.recv_timeout(std::time::Duration::from_secs(3))
            .expect("重复启动应唤醒已有实例");
    }
}
