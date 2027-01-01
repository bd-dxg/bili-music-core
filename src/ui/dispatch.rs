use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

use slint::{ComponentHandle, Weak};

use crate::MainWindow;
use crate::ui::model::{CoverCommand, SearchEvent, UpdateEvent, WorkerCommand, WorkerEvent};
use crate::ui::platform::{PlatformSlot, sync_platform};
use crate::ui::render;
use crate::ui::render_text;
use crate::ui::state::AppState;
use bili_music_core::cache::{CacheCommand, CacheEvent};
use bili_music_core::playback::PlaybackEvent;

/// 后台线程事件统一在 UI 线程处理：更新 AppState、回发后续命令并刷新界面。
pub(super) fn dispatch_from_worker(
    event: WorkerEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    sender: Sender<WorkerCommand>,
    cache_sender: Option<Sender<CacheCommand>>,
    cover_sender: Option<Sender<CoverCommand>>,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        let reset_search = match &event {
            WorkerEvent::LibrarySongsAdded { token, .. } => {
                let state = lock_state(&state);
                state
                    .search_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.submitting && dialog.add_token == *token)
            }
            _ => false,
        };
        let follow_ups = {
            let mut state = lock_state(&state);
            state.handle_event(event)
        };
        for command in follow_ups {
            let _ = sender.send(command);
        }
        for command in lock_state(&state).take_pending_worker() {
            let _ = sender.send(command);
        }
        let cache_commands = lock_state(&state).take_pending_cache();
        if let Some(cache_sender) = &cache_sender {
            for command in cache_commands {
                let _ = cache_sender.send(command);
            }
        }
        if let Some(cover_sender) = &cover_sender {
            lock_state(&state).request_missing_covers(cover_sender);
        }
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
        let quit_after_import = {
            let mut state = lock_state(&state);
            std::mem::take(&mut state.quit_after_import)
        };
        if quit_after_import {
            // 导入后直接重启：不发提示、不等延迟，立即隐藏窗口并退出事件循环。
            bili_music_core::update::request_restart();
            ui.hide().ok();
            slint::quit_event_loop().ok();
        }
        if reset_search {
            ui.set_search_dialog_query("".into());
        }
    }) {
        eprintln!("[bili-music] 无法投递界面事件: {err}");
    }
}

pub(super) fn dispatch_update_event(
    event: UpdateEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        lock_state(&state).handle_update_event(event);
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递更新事件: {err}");
    }
}

pub(super) fn dispatch_cache_event(
    event: CacheEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
) {
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        {
            let mut state = lock_state(&state);
            state.handle_cache_event(event);
        }
        let snapshot = {
            let state = lock_state(&state);
            render::snapshot(&state)
        };
        snapshot.apply(&ui);
    }) {
        eprintln!("[bili-music] 无法投递缓存事件: {err}");
    }
}

pub(super) fn dispatch_search_event(
    event: SearchEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    library_sender: Sender<WorkerCommand>,
    cover_sender: Option<Sender<CoverCommand>>,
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
        if let Some(cover_sender) = &cover_sender {
            lock_state(&state).request_missing_covers(cover_sender);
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

pub(super) fn dispatch_playback_event(
    event: PlaybackEvent,
    state: Arc<Mutex<AppState>>,
    ui: Weak<MainWindow>,
    platform: PlatformSlot,
    cover_sender: Option<Sender<CoverCommand>>,
    library_sender: Sender<WorkerCommand>,
) {
    let progress_only = matches!(event, PlaybackEvent::Progress { .. });
    if let Err(err) = slint::invoke_from_event_loop(move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        let progress = match &event {
            PlaybackEvent::Progress {
                position_secs,
                duration_secs,
            } => Some((*position_secs, *duration_secs)),
            _ => None,
        };
        let worker_commands = {
            let mut state = lock_state(&state);
            state.handle_playback_event(event);
            state.take_pending_worker()
        };
        for command in worker_commands {
            let _ = library_sender.send(command);
        }
        sync_platform(&platform, &state, progress);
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
        if let Some(cover_sender) = &cover_sender {
            lock_state(&state).request_missing_covers(cover_sender);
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

pub(super) fn lock_state(state: &Mutex<AppState>) -> MutexGuard<'_, AppState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
