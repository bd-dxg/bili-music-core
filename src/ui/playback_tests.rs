use std::time::{Duration, Instant};

use crate::ui::render_text::format_time;
use crate::ui::test_support::{Harness, add_song};
use bili_music_core::music::MusicService;
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};
use bili_music_core::queue::PlayMode as AudioPlayMode;

fn harness_with_songs() -> Harness {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVplay00001", "晴天", "周杰伦", 200);
    add_song(&service, "BVplay00002", "Lemon", "米津玄師", 100);
    add_song(&service, "BVplay00003", "夜航星", "不才", 150);
    Harness::from_service(service)
}

fn items(harness: &Harness) -> Vec<PlaybackItem> {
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

fn playing_snapshot(harness: &Harness, current_index: usize) -> QueueSnapshot {
    QueueSnapshot {
        items: items(harness),
        current_index: Some(current_index),
        preview: None,
        status: PlaybackStatus::Playing,
        mode: AudioPlayMode::RepeatAll,
        volume: 0.7,
    }
}

#[test]
fn play_queue_command_carries_bvid_cid_and_respects_selected_song() {
    let mut harness = harness_with_songs();
    let songs: Vec<_> = harness.state.songs.clone();
    let target_index = 1;
    harness.state.select_song(songs[target_index].id);

    let command = harness.state.toggle_play_command();
    let Some(PlaybackCommand::PlayQueue { items, start_index }) = command else {
        panic!("应构建当前视图播放队列");
    };
    assert_eq!(items.len(), 3);
    assert_eq!(items[start_index].song_id, songs[target_index].id);
    assert_eq!(items[start_index].bvid, songs[target_index].bvid);
    assert_eq!(items[start_index].cid, songs[target_index].cid);

    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
            items,
            current_index: Some(start_index),
            preview: None,
            status: PlaybackStatus::Playing,
            mode: AudioPlayMode::RepeatAll,
            volume: 0.7,
        }));
    let rendered = harness.snapshot();
    assert!(rendered.playing);
    assert_eq!(rendered.current_title, songs[target_index].title);
    assert_eq!(rendered.queue_items.len(), 3);
    assert!(rendered.queue_items[start_index].current);
}

#[test]
fn queue_snapshot_syncs_queue_panel_and_current_song() {
    let mut harness = harness_with_songs();
    let snapshot = playing_snapshot(&harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(snapshot));
    let rendered = harness.snapshot();
    assert_eq!(rendered.queue_items.len(), 3);
    assert_eq!(rendered.queue_items[0].index_text, "1");
    assert_eq!(
        rendered.queue_items[0].title,
        harness.state.current_song.as_ref().unwrap().title
    );
    assert_eq!(
        rendered.current_title,
        rendered.queue_items[0].title.to_string()
    );

    // 自动下一首：队列当前项跟随事件快照。
    let next = playing_snapshot(&harness, 1);
    let expected_title = next.items[1].title.clone();
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(next));
    let rendered = harness.snapshot();
    assert_eq!(rendered.current_title, expected_title);
    assert!(rendered.queue_items[1].current);
    assert!(!rendered.queue_items[0].current);
}

#[test]
fn progress_pause_stop_and_error_events_update_player_fields() {
    let mut harness = harness_with_songs();
    let snapshot = playing_snapshot(&harness, 0);
    let duration = snapshot.items[0].duration;
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(snapshot));
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 25.0,
            duration_secs: duration as f64,
        });
    let rendered = harness.snapshot();
    assert_eq!(rendered.current_time, format_time(25));
    assert!((rendered.progress_ratio - (25.0 / duration as f32)).abs() < 0.001);

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    let rendered = harness.snapshot();
    assert!(!rendered.playing);
    assert!(rendered.progress_ratio > 0.0);

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Stopped));
    let rendered = harness.snapshot();
    assert_eq!(rendered.progress_ratio, 0.0);
    assert_eq!(rendered.current_time, "0:00");

    harness.state.handle_playback_event(PlaybackEvent::Error {
        message: "播放地址已失效，请重试".to_string(),
    });
    let rendered = harness.snapshot();
    assert!(rendered.notice_error);
    assert!(rendered.notice_text.contains("播放地址已失效"));
}

#[test]
fn playback_controls_emit_expected_commands() {
    let mut harness = harness_with_songs();
    // 队列为空时上一首/下一首从当前视图构建队列。
    let first_id = harness.state.songs[0].id;
    harness.state.select_song(first_id);
    assert!(matches!(
        harness.state.play_next_command(),
        Some(PlaybackCommand::PlayQueue { start_index: 0, .. })
    ));
    assert!(matches!(
        harness.state.play_prev_command(),
        Some(PlaybackCommand::PlayQueue { start_index: 0, .. })
    ));

    let snapshot = playing_snapshot(&harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(snapshot));
    assert_eq!(
        harness.state.play_next_command(),
        Some(PlaybackCommand::Next)
    );
    assert_eq!(
        harness.state.play_prev_command(),
        Some(PlaybackCommand::Previous)
    );
    let second_id = harness.state.songs[1].id;
    assert_eq!(
        harness.state.select_queue_song_command(second_id),
        Some(PlaybackCommand::PlayIndex(1))
    );

    // 播放中未选中其他歌曲 → 播放按钮是暂停/恢复。
    harness.state.selected_id = None;
    assert_eq!(
        harness.state.toggle_play_command(),
        Some(PlaybackCommand::TogglePlay)
    );

    let duration = harness.state.songs[0].duration;
    assert_eq!(
        harness.state.seek_command(0.5),
        Some(PlaybackCommand::Seek {
            secs: duration as f64 * 0.5
        })
    );
    assert_eq!(
        harness.state.set_volume_command(0.4),
        Some(PlaybackCommand::SetVolume(0.4))
    );
    assert_eq!(harness.state.volume, 0.4);
    assert_eq!(harness.state.set_volume_command(f32::NAN), None);

    let before = harness.state.mode.label();
    let command = harness.state.cycle_mode_command();
    assert!(matches!(command, Some(PlaybackCommand::SetMode(_))));
    assert_ne!(harness.state.mode.label(), before);
}

#[test]
fn double_clicking_song_within_window_starts_play_queue() {
    let mut harness = harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    assert_eq!(harness.state.clicked_song(ids[1]), None);
    let command = harness.state.clicked_song(ids[1]);
    assert!(matches!(
        command,
        Some(PlaybackCommand::PlayQueue { start_index: 1, .. })
    ));
    assert_eq!(harness.state.clicked_song(ids[2]), None);
    // 双击窗口过期后回归单击语义。
    harness.state.last_song_click = Some((ids[2], Instant::now() - Duration::from_secs(1)));
    assert_eq!(harness.state.clicked_song(ids[2]), None);
}

#[test]
fn unknown_song_click_does_not_disturb_double_click_window() {
    let mut harness = harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    assert_eq!(harness.state.clicked_song(ids[1]), None);
    assert_eq!(harness.state.clicked_song(99999), None);
    let command = harness.state.clicked_song(ids[1]);
    assert!(matches!(
        command,
        Some(PlaybackCommand::PlayQueue { start_index: 1, .. })
    ));
}

#[test]
fn switching_view_resets_double_click_window() {
    let mut harness = harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    assert_eq!(harness.state.clicked_song(ids[1]), None);
    harness.refresh_library();
    assert_eq!(harness.state.clicked_song(ids[1]), None);
    let command = harness.state.clicked_song(ids[1]);
    assert!(matches!(
        command,
        Some(PlaybackCommand::PlayQueue { start_index: 1, .. })
    ));
}

#[test]
fn error_state_toggle_retries_current_queue_item() {
    let mut harness = harness_with_songs();
    let snapshot = playing_snapshot(&harness, 1);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(snapshot));
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Error));
    assert_eq!(
        harness.state.toggle_play_command(),
        Some(PlaybackCommand::TogglePlay)
    );
}

#[test]
fn selecting_song_while_playing_does_not_replace_current_display() {
    let mut harness = harness_with_songs();
    let ids: Vec<i64> = harness.state.songs.iter().map(|song| song.id).collect();
    let snapshot = playing_snapshot(&harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(snapshot));
    harness.state.select_song(ids[2]);
    assert_eq!(harness.state.selected_id, Some(ids[2]));
    assert_eq!(
        harness.state.current_song.as_ref().map(|s| s.id),
        Some(ids[0])
    );

    // 播放中再点播放按钮：仍然是暂停/恢复。
    assert_eq!(
        harness.state.toggle_play_command(),
        Some(PlaybackCommand::TogglePlay)
    );
    // 双击播放指定歌曲：以当前视图重建队列并从该歌曲开始。
    assert!(matches!(
        harness.state.play_song_command(ids[2]),
        Some(PlaybackCommand::PlayQueue { start_index: 2, .. })
    ));
}
