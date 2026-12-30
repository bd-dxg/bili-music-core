use std::time::Duration;

use bili_music_core::music::MusicService;

use crate::ui::model::{WorkerCommand, WorkerEvent};
use crate::ui::state::AppState;
use crate::ui::test_support::{TempDir, add_song};
use crate::ui::worker::LibraryWorker;

#[test]
fn database_open_failure_reports_fatal_error_without_mock_data() {
    let dir = TempDir::new("open-failure");
    let bad_path = dir.path().join("library.db");
    std::fs::create_dir_all(&bad_path).unwrap();
    let (command_tx, command_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let worker = LibraryWorker::spawn_path(bad_path, command_tx, command_rx, move |event| {
        let _ = event_tx.send(event);
    });
    let event = event_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("应返回打开失败事件");
    let mut state = AppState::new();
    state.handle_event(event);
    assert!(state.fatal_error.is_some());
    assert!(state.songs.is_empty());
    assert!(
        state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("无法打开音乐库"))
    );
    drop(worker);
}

#[test]
fn background_worker_processes_commands_on_thread() {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVwork00001", "线程测试", "作者", 100);
    let (command_tx, command_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let worker =
        LibraryWorker::spawn_service(service, command_tx.clone(), command_rx, move |event| {
            let _ = event_tx.send(event);
        });
    command_tx
        .send(WorkerCommand::LoadPlaylists { token: 42 })
        .unwrap();
    let event = event_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("后台线程应返回事件");
    match event {
        WorkerEvent::PlaylistsLoaded { token, result } => {
            assert_eq!(token, 42);
            let playlists = result.unwrap();
            assert_eq!(playlists.len(), 1);
            assert!(playlists[0].is_favorites);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    drop(worker);
}
