use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use slint::{Timer, Weak};

use crate::MainWindow;
use crate::platform::{HotKeyConfig, PlatformIntegration};
use crate::ui::cover_worker::{CoverWorker, start_cover_worker};
use crate::ui::dispatch::{
    dispatch_cache_event, dispatch_from_worker, dispatch_playback_event, dispatch_search_event,
    lock_state,
};
use crate::ui::service::load_startup_preferences;
use crate::ui::model::{SearchCommand, UiError, WorkerCommand};
use crate::ui::platform::{PlatformSlot, PlaybackSenderSlot, dispatch_platform_event};
use crate::ui::render;
use crate::ui::search_worker::SearchWorker;
use crate::ui::state::AppState;
use crate::ui::worker::LibraryWorker;
use bili_music_core::cache::{CacheCommand, CacheRuntime, CacheWorker};
use bili_music_core::playback::{PlaybackCommand, PlaybackController};

#[path = "controller_hooks.rs"]
mod hooks;

pub struct UiController {
    pub(crate) ui: Weak<MainWindow>,
    state: Arc<Mutex<AppState>>,
    pub(crate) search_timer: Timer,
    connection: RefCell<Option<(Sender<WorkerCommand>, LibraryWorker)>>,
    search_connection: RefCell<Option<(Sender<SearchCommand>, SearchWorker)>>,
    cover_worker: RefCell<Option<CoverWorker>>,
    playback: RefCell<Option<PlaybackController>>,
    platform_slot: PlatformSlot,
    cache_connection: RefCell<Option<(Sender<CacheCommand>, CacheWorker)>>,
    exit_on_close: Arc<AtomicBool>,
}

impl UiController {
    pub fn new(ui: Weak<MainWindow>, exit_on_close: Arc<AtomicBool>) -> Rc<Self> {
        let mut state = AppState::new();
        state.light_theme = crate::platform::system_uses_light_theme();
        Rc::new(Self {
            ui,
            state: Arc::new(Mutex::new(state)),
            search_timer: Timer::default(),
            connection: RefCell::new(None),
            search_connection: RefCell::new(None),
            cover_worker: RefCell::new(None),
            playback: RefCell::new(None),
            platform_slot: Arc::new(Mutex::new(None)),
            cache_connection: RefCell::new(None),
            exit_on_close,
        })
    }

    /// 在事件循环启动后调用：创建后台 Service 线程并打开真实音乐库。
    pub fn start(&self) {
        if self.connection.borrow().is_some() {
            return;
        }
        let cover_sender = start_cover_worker(
            &self.cover_worker,
            Arc::clone(&self.state),
            self.ui.clone(),
            Arc::clone(&self.platform_slot),
        );
        let cache_runtime = match CacheRuntime::open_default() {
            Ok(runtime) => Some(runtime),
            Err(err) => {
                eprintln!("[bili-music] 初始化本地缓存失败，继续在线播放: {err}");
                None
            }
        };
        let cache_sender = cache_runtime
            .as_ref()
            .and_then(|runtime| self.start_cache(Arc::clone(runtime)));
        let startup_prefs = load_startup_preferences();
        self.set_exit_on_close(!startup_prefs.close_to_tray);
        self.with_state(|state| state.apply_preferences(&startup_prefs));
        let (sender, receiver) = mpsc::channel();
        let state = Arc::clone(&self.state);
        let ui_weak = self.ui.clone();
        let event_sender = sender.clone();
        let cache_event_sender = cache_sender.clone();
        let cover_event_sender = cover_sender.clone();
        let worker = LibraryWorker::spawn_default(sender.clone(), receiver, move |event| {
            dispatch_from_worker(
                event,
                Arc::clone(&state),
                ui_weak.clone(),
                event_sender.clone(),
                cache_event_sender.clone(),
                cover_event_sender.clone(),
            );
        });
        if !worker.is_alive() {
            drop(sender);
            let mut state = lock_state(&self.state);
            state.load_fatal(UiError {
                message: "无法启动音乐库后台服务，请重启应用".to_string(),
            });
            drop(state);
            if let Some(ui) = self.ui.upgrade() {
                self.sync(&ui);
            }
            return;
        }
        *self.connection.borrow_mut() = Some((sender.clone(), worker));
        let (search_sender, search_receiver) = mpsc::channel();
        let search_state = Arc::clone(&self.state);
        let search_ui = self.ui.clone();
        let library_sender = sender.clone();
        let search_cover_sender = cover_sender.clone();
        let search_worker =
            SearchWorker::spawn_default(search_sender.clone(), search_receiver, move |event| {
                dispatch_search_event(
                    event,
                    Arc::clone(&search_state),
                    search_ui.clone(),
                    library_sender.clone(),
                    search_cover_sender.clone(),
                );
            });
        if !search_worker.is_alive() {
            let mut state = lock_state(&self.state);
            state.set_error("无法启动搜索服务，请重启应用");
            drop(state);
            if let Some(ui) = self.ui.upgrade() {
                self.sync(&ui);
            }
        } else {
            *self.search_connection.borrow_mut() = Some((search_sender, search_worker));
        }
        let playback = match cache_runtime.clone() {
            Some(runtime) => {
                let playback_state = Arc::clone(&self.state);
                let playback_ui = self.ui.clone();
                let playback_platform = Arc::clone(&self.platform_slot);
                let playback_covers = cover_sender.clone();
                let playback_library = sender.clone();
                PlaybackController::spawn_with_cache(
                    move |event| {
                        dispatch_playback_event(
                            event,
                            Arc::clone(&playback_state),
                            playback_ui.clone(),
                            Arc::clone(&playback_platform),
                            playback_covers.clone(),
                            playback_library.clone(),
                        );
                    },
                    runtime,
                )
            }
            None => {
                let playback_state = Arc::clone(&self.state);
                let playback_ui = self.ui.clone();
                let playback_platform = Arc::clone(&self.platform_slot);
                let playback_covers = cover_sender.clone();
                let playback_library = sender.clone();
                PlaybackController::spawn(move |event| {
                    dispatch_playback_event(
                        event,
                        Arc::clone(&playback_state),
                        playback_ui.clone(),
                        Arc::clone(&playback_platform),
                        playback_covers.clone(),
                        playback_library.clone(),
                    );
                })
            }
        };
        playback.send(PlaybackCommand::SetVolume(startup_prefs.volume));
        playback.send(PlaybackCommand::SetMode(startup_prefs.play_mode));
        let playback_sender: PlaybackSenderSlot = Arc::new(Mutex::new(playback.command_sender()));
        *self.playback.borrow_mut() = Some(playback);
        let platform_state = Arc::clone(&self.state);
        let platform_ui = self.ui.clone();
        match PlatformIntegration::start(
            HotKeyConfig::from_json(&startup_prefs.hotkeys_json),
            move |event| {
                dispatch_platform_event(
                    event,
                    Arc::clone(&platform_state),
                    platform_ui.clone(),
                    Arc::clone(&playback_sender),
                );
            },
        ) {
            Ok(platform) => {
                let mut slot = self
                    .platform_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *slot = Some(Arc::new(platform));
            }
            Err(err) => {
                eprintln!("[bili-music] 初始化平台集成失败，继续以无系统媒体控制运行: {err}")
            }
        }
    }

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
