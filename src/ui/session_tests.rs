use bili_music_core::music::MusicService;
use bili_music_core::music::preferences::PlaybackSession;
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};
use bili_music_core::queue::PlayMode as AudioPlayMode;

use crate::ui::model::{ActiveView, WorkerCommand};
use crate::ui::test_support::{Harness, TempDir, add_song};

fn item_from_harness(harness: &Harness) -> Vec<PlaybackItem> {
    harness
        .state
        .songs
        .iter()
        .map(|song| PlaybackItem {
            song_id: song.id,
            bvid: song.bvid.clone(),
            cid: song.cid,
            title: song.title.clone(),
            artist: song.artist.clone(),
            duration: song.duration,
            favorite: song.favorite,
            accent: song.accent,
            cover: song.cover.clone(),
        })
        .collect()
}

fn push_queue(harness: &mut Harness, index: usize, status: PlaybackStatus) {
    let items = item_from_harness(harness);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
            items,
            current_index: Some(index),
            preview: None,
            status,
            mode: AudioPlayMode::RepeatAll,
            volume: 0.7,
        }));
}

#[test]
fn startup_restores_song_position_volume_and_mode_paused() {
    let dir = TempDir::new("restore");
    let path = dir.path().join("library.db");
    let ids;
    {
        let service = MusicService::open(&path).unwrap();
        let first = add_song(&service, "BVrest00001", "第一首", "作者", 200);
        let second = add_song(&service, "BVrest00002", "第二首", "作者", 100);
        ids = [first, second];
        let prefs = service.preferences();
        prefs.set_volume(0.42).unwrap();
        prefs.set_play_mode(AudioPlayMode::Shuffle).unwrap();
        prefs
            .save_session(&PlaybackSession {
                queue_song_ids: vec![first, second],
                current_index: 1,
                position_secs: 30.0,
            })
            .unwrap();
    }
    let mut harness = Harness::open(&path);
    assert_eq!(harness.state.active_view, ActiveView::Library);
    assert!((harness.state.volume - 0.42).abs() < 0.001);
    assert_eq!(harness.state.mode.label(), "随机播放");
    assert!((harness.state.progress - 0.3).abs() < 0.01);
    assert_eq!(
        harness.state.current_song.as_ref().map(|song| song.id),
        Some(ids[1])
    );
    assert_eq!(harness.state.playback_status, PlaybackStatus::Stopped);
    assert!(harness.state.playback_queue.is_empty());
    assert!(harness.state.restored_playback.is_some());

    let command = harness.state.toggle_play_command().unwrap();
    match command {
        PlaybackCommand::PlayQueueAt {
            items,
            start_index,
            position_secs,
        } => {
            assert_eq!(start_index, 1);
            assert_eq!(items.len(), 2);
            assert_eq!(items[1].song_id, ids[1]);
            assert!((position_secs - 30.0).abs() < 0.001);
        }
        other => panic!("应发出 PlayQueueAt，实际: {other:?}"),
    }
    assert!(harness.state.restored_playback.is_none());
}

#[test]
fn restore_skips_deleted_songs_and_resets_finished_position() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVskip00001", "第一首", "作者", 100);
    let second = add_song(&service, "BVskip00002", "第二首", "作者", 100);
    service
        .preferences()
        .save_session(&PlaybackSession {
            queue_song_ids: vec![first, second],
            current_index: 1,
            position_secs: 150.0,
        })
        .unwrap();
    service.library().delete_song(second).unwrap();
    // current 指向的歌曲被删后，剩余队列里没有可恢复的当前项时回到首项。
    let restore = crate::ui::service_history::load_restore_session(&service);
    // 删除 second 后 current_song_id=second 不在队列中，返回 None。
    assert!(restore.unwrap().is_none());

    service
        .preferences()
        .save_session(&PlaybackSession {
            queue_song_ids: vec![first],
            current_index: 0,
            position_secs: 999.0,
        })
        .unwrap();
    let restore = crate::ui::service_history::load_restore_session(&service)
        .unwrap()
        .unwrap();
    assert_eq!(restore.items.len(), 1);
    assert_eq!(restore.position_secs, 0.0);
}

#[test]
fn restore_keeps_current_index_with_duplicate_queue_songs() {
    let service = MusicService::in_memory().unwrap();
    let first = add_song(&service, "BVdupq00001", "重复", "作者", 100);
    service
        .preferences()
        .save_session(&PlaybackSession {
            queue_song_ids: vec![first, first],
            current_index: 1,
            position_secs: 10.0,
        })
        .unwrap();
    let restore = crate::ui::service_history::load_restore_session(&service)
        .unwrap()
        .unwrap();
    assert_eq!(restore.items.len(), 2);
    assert_eq!(restore.current_index, 1);
    assert!((restore.position_secs - 10.0).abs() < 0.001);
}

#[test]
fn volume_and_mode_commands_persist_preferences() {
    let mut harness = Harness::in_memory();
    let command = harness.state.set_volume_command(0.35);
    assert!(matches!(command, Some(PlaybackCommand::SetVolume(_))));
    let pending = harness.state.take_pending_worker();
    assert!(matches!(
        pending.as_slice(),
        [WorkerCommand::SavePreferences {
            volume: Some(_),
            ..
        }]
    ));
    harness.drive(pending);
    assert!((harness.service.preferences().load().unwrap().volume - 0.35).abs() < 0.001);

    let command = harness.state.cycle_mode_command();
    assert!(matches!(command, Some(PlaybackCommand::SetMode(_))));
    let pending = harness.state.take_pending_worker();
    harness.drive(pending);
    let prefs = harness.service.preferences().load().unwrap();
    // 默认列表循环 → 循环到随机播放（下一个为 Shuffle）。
    assert_eq!(prefs.play_mode, AudioPlayMode::Shuffle);
}

#[test]
fn playback_events_record_history_and_throttle_session_saves() {
    let mut harness = Harness::in_memory();
    add_song(&harness.service, "BVhistev001", "一", "作者", 100);
    add_song(&harness.service, "BVhistev002", "二", "作者", 100);
    harness.bootstrap();
    let queue_ids: Vec<i64> = harness.state.songs.iter().map(|s| s.id).collect();
    let played_id = queue_ids[1];

    push_queue(&mut harness, 1, PlaybackStatus::Playing);
    let pending = harness.state.take_pending_worker();
    assert!(pending.iter().any(|command| matches!(
        command,
        WorkerCommand::RecordPlayed { song_id } if *song_id == played_id
    )));
    assert!(pending.iter().any(|command| matches!(
        command,
        WorkerCommand::SavePlaybackSession {
            current_index: 1,
            ..
        }
    )));
    harness.drive(pending);
    let history = harness.service.history().list_all().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].song.id, played_id);
    let session = harness.service.preferences().load_session().unwrap().unwrap();
    assert_eq!(session.queue_song_ids, queue_ids);
    assert_eq!(session.current_index, 1);

    // 进度差不足 5 秒不写库。
    harness.state.handle_playback_event(PlaybackEvent::Progress {
        position_secs: 2.0,
        duration_secs: 100.0,
    });
    assert!(harness.state.take_pending_worker().is_empty());
    // 超过 5 秒触发保存。
    harness.state.handle_playback_event(PlaybackEvent::Progress {
        position_secs: 6.0,
        duration_secs: 100.0,
    });
    let pending = harness.state.take_pending_worker();
    assert!(pending.iter().any(|command| matches!(
        command,
        WorkerCommand::SavePlaybackSession { position_secs, .. } if (*position_secs - 6.0).abs() < 0.001
    )));

    // 暂停时立即保存当前进度。
    harness.state.handle_playback_event(PlaybackEvent::Progress {
        position_secs: 7.0,
        duration_secs: 100.0,
    });
    assert!(harness.state.take_pending_worker().is_empty());
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    let pending = harness.state.take_pending_worker();
    assert!(pending.iter().any(|command| matches!(
        command,
        WorkerCommand::SavePlaybackSession { position_secs, .. } if (*position_secs - 7.0).abs() < 0.001
    )));
}
