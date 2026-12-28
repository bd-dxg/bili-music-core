use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use slint::{Timer, Weak};

use crate::MainWindow;
use crate::ui::model::{SearchCommand, SearchEvent, UiError, WorkerCommand, WorkerEvent};
use crate::ui::render;
use crate::ui::render_text;
use crate::ui::search_worker::SearchWorker;
use crate::ui::state::AppState;
use crate::ui::worker::LibraryWorker;
use bili_music_core::playback::{PlaybackCommand, PlaybackController, PlaybackEvent};

struct WorkerConnection {
    sender: Sender<WorkerCommand>,
    _worker: LibraryWorker,
}

struct SearchConnection {
    sender: Sender<SearchCommand>,
    _worker: SearchWorker,
}

pub struct UiController {
    pub(crate) ui: Weak<MainWindow>,
    state: Arc<Mutex<AppState>>,
    pub(crate) search_timer: Timer,
    connection: RefCell<Option<WorkerConnection>>,
    search_connection: RefCell<Option<SearchConnection>>,
    playback: RefCell<Option<PlaybackController>>,
}

impl UiController {
    pub fn new(ui: Weak<MainWindow>) -> Rc<Self> {
        Rc::new(Self {
            ui,
            state: Arc::new(Mutex::new(AppState::new())),
            search_timer: Timer::default(),
            connection: RefCell::new(None),
            search_connection: RefCell::new(None),
            playback: RefCell::new(None),
        })
    }

    /// 在事件循环启动后调用：创建后台 Service 线程并打开真实音乐库。
    pub fn start(&self) {
        if self.connection.borrow().is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let state = Arc::clone(&self.state);
        let ui_weak = self.ui.clone();
        let event_sender = sender.clone();
        let worker = LibraryWorker::spawn_default(sender.clone(), receiver, move |event| {
            dispatch_from_worker(
                event,
                Arc::clone(&state),
                ui_weak.clone(),
                event_sender.clone(),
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
        *self.connection.borrow_mut() = Some(WorkerConnection {
            sender: sender.clone(),
            _worker: worker,
        });
        let (search_sender, search_receiver) = mpsc::channel();
        let search_state = Arc::clone(&self.state);
        let search_ui = self.ui.clone();
        let library_sender = sender.clone();
        let search_worker =
            SearchWorker::spawn_default(search_sender.clone(), search_receiver, move |event| {
                dispatch_search_event(
                    event,
                    Arc::clone(&search_state),
                    search_ui.clone(),
                    library_sender.clone(),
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
            *self.search_connection.borrow_mut() = Some(SearchConnection {
                sender: search_sender,
                _worker: search_worker,
            });
        }
        let playback_state = Arc::clone(&self.state);
        let playback_ui = self.ui.clone();
        let playback = PlaybackController::spawn(move |event| {
            dispatch_playback_event(event, Arc::clone(&playback_state), playback_ui.clone());
        });
        *self.playback.borrow_mut() = Some(playback);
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
                let _ = connection.sender.send(command);
            }
        }
    }

    pub(crate) fn apply_commands(&self, ui: &MainWindow, commands: Vec<WorkerCommand>) {
        self.send(commands);
        self.sync(ui);
    }

    pub(crate) fn apply_search_commands(&self, ui: &MainWindow, commands: Vec<SearchCommand>) {
        if let Some(connection) = self.search_connection.borrow().as_ref() {
            for command in commands {
                let _ = connection.sender.send(command);
            }
        }
        self.sync(ui);
    }

    pub(crate) fn apply_playback_command(&self, ui: &MainWindow, command: Option<PlaybackCommand>) {
        if let Some(command) = command
            && let Some(playback) = self.playback.borrow().as_ref()
        {
            playback.send(command);
        }
        self.sync(ui);
    }
}

fn dispatch_from_worker(
    event: WorkerEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    sender: Sender<WorkerCommand>,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        let follow_ups = {
            let mut state = lock_state(&state);
            state.handle_event(event)
        };
        for command in follow_ups {
            let _ = sender.send(command);
        }
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递界面事件: {err}");
    }
}

fn dispatch_search_event(
    event: SearchEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    library_sender: Sender<WorkerCommand>,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        let follow_ups = {
            let mut state = lock_state(&state);
            state.handle_search_event(event)
        };
        for command in follow_ups {
            let _ = library_sender.send(command);
        }
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递搜索事件: {err}");
    }
}

fn dispatch_playback_event(
    event: PlaybackEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
) {
    let progress_only = matches!(event, PlaybackEvent::Progress { .. });
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        {
            let mut state = lock_state(&state);
            state.handle_playback_event(event);
        }
        if progress_only {
            let (playing, progress_ratio, current_time) = {
                let state = lock_state(&state);
                (
                    state.playing,
                    state.progress,
                    render_text::player_fields(&state).3,
                )
            };
            ui.set_playing(playing);
            ui.set_progress_ratio(progress_ratio);
            ui.set_current_time(current_time.into());
            return;
        }
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递播放事件: {err}");
    }
}

fn lock_state(state: &Mutex<AppState>) -> MutexGuard<'_, AppState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
