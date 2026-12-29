use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Media::SystemMediaTransportControls;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_FAILED};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT};

use super::smtc;
use super::types::{HotKeyConfig, PlatformCommand, PlatformEvent, PlatformPlaybackState};
use super::window::{self, EventHandler};

/// 平台服务句柄：持有隐藏窗口线程的命令通道、唤醒事件与 SMTC 同步状态。
pub struct PlatformIntegration {
    command_tx: Mutex<Sender<PlatformCommand>>,
    wake: SendHandle,
    last: Mutex<LastSent>,
    join: Mutex<Option<JoinHandle<()>>>,
}

struct SendHandle(HANDLE);
// HANDLE 只作为 Win32 事件句柄传给平台线程，跨线程共享 SetEvent 是线程安全的。
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

#[derive(Default)]
struct LastSent {
    now_playing: Option<(
        String,
        String,
        PlatformPlaybackState,
        Option<std::path::PathBuf>,
    )>,
    progress: Option<(i64, i64)>,
}

impl PlatformIntegration {
    pub fn start(
        initial_hotkeys: HotKeyConfig,
        on_event: impl Fn(PlatformEvent) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let (command_tx, command_rx) = mpsc::channel();
        let wake = unsafe { CreateEventW(None, false, false, windows::core::PCWSTR::null()) }
            .map_err(|err| format!("创建平台唤醒事件失败: {err}"))?;
        let wake_for_thread = SendHandle(HANDLE(wake.0));
        let wake_handle = SendHandle(HANDLE(wake.0));
        let on_event: EventHandler = Arc::new(on_event);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let join = match thread::Builder::new()
            .name("bili-music-platform".to_string())
            .spawn(move || {
                run_thread(
                    command_rx,
                    wake_for_thread,
                    on_event,
                    ready_tx,
                    initial_hotkeys,
                )
            })
        {
            Ok(join) => join,
            Err(err) => {
                unsafe {
                    let _ = CloseHandle(wake);
                }
                return Err(format!("创建平台线程失败: {err}"));
            }
        };
        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                command_tx: Mutex::new(command_tx),
                wake: wake_handle,
                last: Mutex::new(LastSent::default()),
                join: Mutex::new(Some(join)),
            }),
            Ok(Err(err)) => {
                let _ = join.join();
                unsafe {
                    let _ = CloseHandle(wake);
                }
                Err(err)
            }
            Err(_) => {
                let _ = command_tx.send(PlatformCommand::Shutdown);
                unsafe {
                    let _ = SetEvent(wake);
                }
                let cleanup_wake = SendHandle(HANDLE(wake.0));
                let _ = thread::Builder::new()
                    .name("bili-music-platform-cleanup".to_string())
                    .spawn(move || {
                        let _ = join.join();
                        close_handle(cleanup_wake);
                    });
                Err("等待平台服务启动超时".to_string())
            }
        }
    }

    pub fn update_now_playing(
        &self,
        title: &str,
        artist: &str,
        state: PlatformPlaybackState,
        cover: Option<&Path>,
    ) {
        let cover = cover.map(Path::to_path_buf);
        let key = (title.to_string(), artist.to_string(), state, cover.clone());
        {
            let Ok(mut last) = self.last.lock() else {
                return;
            };
            if last.now_playing.as_ref() == Some(&key) {
                return;
            }
            last.now_playing = Some(key);
        }
        self.send(PlatformCommand::NowPlaying {
            title: title.to_string(),
            artist: artist.to_string(),
            state,
            cover,
        });
    }

    pub fn update_hotkeys(&self, config: HotKeyConfig) {
        self.send(PlatformCommand::UpdateHotKeys { config });
    }

    pub fn update_progress(&self, position_secs: f64, duration_secs: f64) {
        let key = (round_secs(position_secs), round_secs(duration_secs));
        {
            let Ok(mut last) = self.last.lock() else {
                return;
            };
            if last.progress == Some(key) {
                return;
            }
            last.progress = Some(key);
        }
        self.send(PlatformCommand::Progress {
            position_secs: key.0 as f64,
            duration_secs: key.1 as f64,
        });
    }

    fn send(&self, command: PlatformCommand) {
        if let Ok(tx) = self.command_tx.lock()
            && tx.send(command).is_ok()
        {
            unsafe {
                let _ = SetEvent(self.wake.0);
            }
        }
    }
}

impl Drop for PlatformIntegration {
    fn drop(&mut self) {
        if let Ok(tx) = self.command_tx.lock() {
            let _ = tx.send(PlatformCommand::Shutdown);
        }
        unsafe {
            let _ = SetEvent(self.wake.0);
        }
        if let Ok(mut join) = self.join.lock()
            && let Some(handle) = join.take()
        {
            let _ = handle.join();
        }
        unsafe {
            let _ = CloseHandle(self.wake.0);
        }
    }
}

fn round_secs(value: f64) -> i64 {
    if value.is_finite() {
        value.max(0.0).round() as i64
    } else {
        0
    }
}

fn close_handle(handle: SendHandle) {
    unsafe {
        let _ = CloseHandle(handle.0);
    }
}

fn run_thread(
    rx: Receiver<PlatformCommand>,
    wake: SendHandle,
    on_event: EventHandler,
    ready: Sender<Result<(), String>>,
    initial_hotkeys: HotKeyConfig,
) {
    if let Err(err) = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) } {
        let _ = ready.send(Err(format!("初始化 COM 失败: {err}")));
        return;
    }
    super::aumid::ensure_start_menu_shortcut();
    let init = || -> Result<(HWND, Option<SystemMediaTransportControls>, Vec<i32>), String> {
        let hwnd = window::create_window(Arc::clone(&on_event))?;
        let hotkeys = window::register_hotkeys(hwnd, &initial_hotkeys);
        let smtc = match smtc::init(hwnd, Arc::clone(&on_event)) {
            Ok(controls) => Some(controls),
            Err(err) => {
                eprintln!("[bili-music] 初始化系统媒体控制失败: {err}");
                None
            }
        };
        Ok((hwnd, smtc, hotkeys.registered))
    };
    let (hwnd, controls, mut registered_hotkeys) = match init() {
        Ok(value) => {
            let _ = ready.send(Ok(()));
            value
        }
        Err(err) => {
            let _ = ready.send(Err(err));
            unsafe {
                RoUninitialize();
            }
            return;
        }
    };

    loop {
        let mut shutdown = false;
        loop {
            match rx.try_recv() {
                Ok(PlatformCommand::Shutdown) => {
                    shutdown = true;
                    break;
                }
                Ok(PlatformCommand::UpdateHotKeys { config }) => {
                    window::apply_hotkeys(hwnd, &mut registered_hotkeys, &config, &on_event);
                }
                Ok(command) => smtc::apply(controls.as_ref(), &command),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    shutdown = true;
                    break;
                }
            }
        }
        if shutdown {
            break;
        }
        window::pump_messages();
        let handles = [HANDLE(wake.0.0)];
        let result =
            unsafe { MsgWaitForMultipleObjects(Some(&handles), false, u32::MAX, QS_ALLINPUT) };
        if result == WAIT_FAILED {
            break;
        }
    }

    window::unregister_hotkeys(hwnd, &registered_hotkeys);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
    }
    window::clear_handler();
    drop(controls);
    unsafe {
        RoUninitialize();
    }
}
