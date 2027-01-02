use bili_music_core::playback::PlaybackCommand;

use crate::ui::model::{ConfirmAction, SongActionsState};
use crate::ui::model::WorkerCommand;
use crate::ui::test_support::{add_song, platform_harness_with_songs, set_platform_playing, Harness};
use bili_music_core::playback::{PlaybackEvent, QueueSnapshot};

#[test]
fn empty_queue_snapshot_clears_persisted_session() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
    harness.state.take_pending_worker();

    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
            items: Vec::new(),
            current_index: None,
            preview: None,
            status: bili_music_core::playback::PlaybackStatus::Stopped,
            mode: bili_music_core::queue::PlayMode::RepeatAll,
            volume: 0.7,
        }));
    let commands = harness.state.take_pending_worker();
    assert!(matches!(
        commands.as_slice(),
        [WorkerCommand::SavePlaybackSession { queue_song_ids, current_index: 0, .. }] if queue_song_ids.is_empty()
    ));
    harness.drive(commands);
    assert_eq!(harness.service.preferences().load_session().unwrap(), None);
}

#[test]
fn queue_remove_and_move_commands_validate_index() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
    assert_eq!(harness.state.playback_queue.len(), 3);

    let command = harness.state.remove_queue_item_command(1);
    assert!(matches!(command, Some(PlaybackCommand::QueueRemove { index: 1 })));
    assert!(harness.state.remove_queue_item_command(3).is_none());

    let command = harness.state.move_queue_item_command(0, 2);
    assert!(matches!(
        command,
        Some(PlaybackCommand::QueueMove { from: 0, to: 2 })
    ));
    assert!(harness.state.move_queue_item_command(1, 1).is_none());
    assert!(harness.state.move_queue_item_command(0, 9).is_none());
}

#[test]
fn clear_queue_requires_confirmation_and_queues_playback_command() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);

    harness.state.request_clear_queue();
    assert!(matches!(
        harness.state.confirm_dialog.as_ref().map(|d| &d.action),
        Some(ConfirmAction::ClearQueue)
    ));

    let commands = harness.state.accept_confirm_dialog();
    assert!(commands.is_empty());
    let pending = harness.state.take_pending_playback();
    assert_eq!(pending, vec![PlaybackCommand::QueueClear]);
    assert!(harness.state.confirm_dialog.is_none());
}

#[test]
fn clear_queue_request_ignored_when_queue_empty() {
    let mut harness = platform_harness_with_songs();
    harness.state.request_clear_queue();
    assert!(harness.state.confirm_dialog.is_none());
}

#[test]
fn song_actions_enqueue_and_play_next_build_queue_commands() {
    let service = bili_music_core::music::MusicService::in_memory().unwrap();
    let song_id = add_song(&service, "BVa00000001", "入队测试", "作者", 120);
    let mut harness = Harness::from_service(service);

    harness.state.open_song_actions(song_id);
    assert!(harness.state.song_actions.is_some());
    let command = harness.state.enqueue_from_actions();
    assert!(harness.state.song_actions.is_none());
    match command {
        Some(PlaybackCommand::QueueEnqueue { items }) => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].song_id, song_id);
            assert_eq!(items[0].title, "入队测试");
        }
        other => panic!("应发出 QueueEnqueue，实际 {other:?}"),
    }

    harness.state.song_actions = Some(SongActionsState {
        song_id,
        title: "入队测试".to_string(),
        playlist_id: None,
    });
    let command = harness.state.play_next_from_actions();
    match command {
        Some(PlaybackCommand::QueueInsertNext { items }) => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].song_id, song_id);
        }
        other => panic!("应发出 QueueInsertNext，实际 {other:?}"),
    }
    assert!(harness.state.enqueue_from_actions().is_none());
}
