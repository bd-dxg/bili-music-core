use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use slint::Weak;

use crate::MainWindow;
use crate::ui::cover_worker::CoverWorker;
use crate::ui::dispatch::{dispatch_cache_event, lock_state};
use crate::ui::model::{SearchCommand, UpdateCommand, WorkerCommand};
use crate::ui::platform::PlatformSlot;
use crate::ui::render;
use crate::ui::search_worker::SearchWorker;
use crate::ui::state::AppState;
use crate::ui::update_worker::UpdateWorker;
use crate::ui::worker::LibraryWorker;
use bili_music_core::cache::{CacheCommand, CacheRuntime, CacheWorker};
use bili_music_core::playback::PlaybackController;

#[path = "controller_hooks.rs"]
mod hooks;
#[path = "controller_start.rs"]
mod start;

pub struct UiController {
    pub(crate) ui: Weak<MainWindow>,
    state: Arc<Mutex<AppState>>,
    connection: RefCell<Option<(Sender<WorkerCommand>, LibraryWorker)>>,
    search_connection: RefCell<Option<(Sender<SearchCommand>, SearchWorker)>>,
    cover_worker: RefCell<Option<CoverWorker>>,
    playback: RefCell<Option<PlaybackController>>,
    platform_slot: PlatformSlot,
    cache_connection: RefCell<Option<(Sender<CacheCommand>, CacheWorker)>>,
    update_connection: RefCell<Option<(Sender<UpdateCommand>, UpdateWorker)>>,
    exit_on_close: Arc<AtomicBool>,
}

impl UiController {
    pub fn new(ui: Weak<MainWindow>, exit_on_close: Arc<AtomicBool>) -> Rc<Self> {
        let mut state = AppState::new();
        state.light_theme = crate::platform::system_uses_light_theme();
        Rc::new(Self {
            ui,
            state: Arc::new(Mutex::new(state)),
            connection: RefCell::new(None),
            search_connection: RefCell::new(None),
            cover_worker: RefCell::new(None),
            playback: RefCell::new(None),
            platform_slot: Arc::new(Mutex::new(None)),
            cache_connection: RefCell::new(None),
            update_connection: RefCell::new(None),
            exit_on_close,
        })
    }

    // 启动编排（后台线程与平台集成创建）见 controller_start.rs。
    pub fn sync(&self, ui: &MainWindow) {
        let snapshot = {
            let state = lock_state(&self.state);
            render::snapshot(&state)
        };
        snapshot.apply(ui);
    }

    pub(crate) fn with_state<R>(&self, f: impl FnOnce(&mut AppState) -> R) -> R {
        let mut state = lock_state(&self.state);
        f(&mut state)
    }

    fn send(&self, commands: Vec<WorkerCommand>) {
        let connection = self.connection.borrow();
        if let Some(connection) = connection.as_ref() {
            for command in commands {
                let _ = connection.0.send(command);
            }
        }
    }

    fn start_cache(&self, runtime: Arc<CacheRuntime>) -> Option<Sender<CacheCommand>> {
        let state = Arc::clone(&self.state);
        let ui = self.ui.clone();
        runtime.set_emitter(move |event| {
            dispatch_cache_event(event, Arc::clone(&state), ui.clone());
        });
        let worker = CacheWorker::spawn(runtime);
        if !worker.is_alive() {
            eprintln!("[bili-music] 无法启动缓存后台服务");
            return None;
        }
        let sender = worker.command_sender();
        *self.cache_connection.borrow_mut() = Some((sender.clone(), worker));
        Some(sender)
    }

    /// 用默认浏览器打开外部链接；失败时在界面上提示而不影响其他操作。
    pub(crate) fn open_url(&self, url: Option<String>) {
        let Some(url) = url else {
            self.with_state(|state| state.set_error("无法打开原视频：未找到对应的视频信息"));
            self.sync_with_current_ui();
            return;
        };
        if let Err(err) = crate::platform::open_in_browser(&url) {
            self.with_state(|state| state.set_error(err));
            self.sync_with_current_ui();
        }
    }

    fn sync_with_current_ui(&self) {
        if let Some(ui) = self.ui.upgrade() {
            self.sync(&ui);
        }
    }

    pub(crate) fn apply_commands(&self, ui: &MainWindow, commands: Vec<WorkerCommand>) {
        self.send(commands);
        self.flush_pending_playback();
        self.flush_pending_worker();
        self.flush_pending_cache();
        self.sync(ui);
    }

    fn flush_pending_worker(&self) {
        let commands = self.with_state(|state| state.take_pending_worker());
        self.send(commands);
    }

    fn flush_pending_cache(&self) {
        let commands = self.with_state(|state| state.take_pending_cache());
        if commands.is_empty() {
            return;
        }
        self.send_cache(commands);
    }

    fn send_cache(&self, commands: Vec<CacheCommand>) {
        let connection = self.cache_connection.borrow();
        if let Some(connection) = connection.as_ref() {
            for command in commands {
                let _ = connection.0.send(command);
            }
        }
    }

}

impl Drop for UiController {
    fn drop(&mut self) {
        // 先释放平台集成以唤醒并 join 平台线程，再由字段顺序收尾播放控制器。
        let platform = self
            .platform_slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        drop(platform);
    }
}
