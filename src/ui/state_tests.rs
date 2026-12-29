use crate::ui::model::{ActiveView, UiError, UiSong};
use crate::ui::render_text::format_time;
use crate::ui::state::AppState;
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};

fn song(id: i64, title: &str) -> UiSong {
    UiSong {
        id,
        bvid: format!("BVtest00000{id}"),
        cid: 1,
        title: title.to_string(),
        artist: "测试作者".to_string(),
        duration: 180,
        favorite: false,
        accent: ((id - 1).rem_euclid(6)) as i32,
        cover: String::new(),
        cache_status: None,
    }
}

fn state_with_songs(count: i64) -> AppState {
    let mut state = AppState::new();
    state.seed_songs_for_tests(
        (1..=count)
            .map(|id| song(id, &format!("歌曲{id}")))
            .collect(),
    );
    state
}

#[test]
fn new_state_starts_in_loading_library_empty_state() {
    let state = AppState::new();
    assert_eq!(state.active_view, ActiveView::Library);
    assert!(state.view_loading);
    assert!(state.songs.is_empty());
    assert!(state.playlists.is_empty());
    assert!(state.current_song.is_none());
    assert!(!state.playing);
    assert_eq!(state.volume, 0.7);
    assert_eq!(state.mode.label(), "列表循环");
    assert!(state.playback_queue.is_empty());
    assert_eq!(state.playback_status, PlaybackStatus::Stopped);
}

#[test]
fn fatal_error_clears_data_and_blocks_actions() {
    let mut state = AppState::new();
    state.load_fatal(UiError {
        message: "无法打开音乐库：测试错误".to_string(),
    });
    assert!(!state.view_loading);
    assert!(state.fatal_error.is_some());
    assert!(state.songs.is_empty());
    assert_eq!(
        state.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("无法打开音乐库：测试错误")
    );
    assert!(state.navigate_library().is_empty());
    assert!(state.request_search_refresh().is_empty());
    assert!(state.request_toggle_favorite(1).is_empty());
    assert!(state.open_add_songs_dialog().is_empty());
}

#[test]
fn search_editing_only_updates_text_until_refresh_requested() {
    let mut state = state_with_songs(3);
    state.edit_search("  Lemon  ");
    assert_eq!(state.search_text, "  Lemon  ");
    let commands = state.request_search_refresh();
    assert_eq!(commands.len(), 1);
    assert!(state.view_loading);
}

#[test]
fn playback_commands_and_events_drive_ui_state() {
    let mut state = state_with_songs(3);
    state.select_song(2);
    let command = state.toggle_play_command();
    let Some(PlaybackCommand::PlayQueue { items, start_index }) = command else {
        panic!("停止状态下点播放应构建当前视图队列");
    };
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].bvid, "BVtest000001");
    assert_eq!(items[start_index].song_id, 2);

    let queue = QueueSnapshot {
        items,
        current_index: Some(start_index),
        status: PlaybackStatus::Playing,
        mode: bili_music_core::queue::PlayMode::RepeatAll,
        volume: 0.7,
    };
    state.handle_playback_event(PlaybackEvent::Queue(queue));
    assert!(state.playing);
    assert_eq!(state.playback_queue.len(), 3);
    assert_eq!(state.current_song.as_ref().map(|s| s.id), Some(2));

    // 播放中选中另一首后，播放按钮仍是暂停/恢复；双击/显式播放才切歌。
    state.select_song(1);
    assert_eq!(state.current_song.as_ref().map(|s| s.id), Some(2));
    assert_eq!(
        state.toggle_play_command(),
        Some(PlaybackCommand::TogglePlay)
    );
    assert!(matches!(
        state.play_song_command(1),
        Some(PlaybackCommand::PlayQueue { start_index: 0, .. })
    ));

    // 下一首/上一首与队列点击转为命令。
    assert_eq!(state.play_next_command(), Some(PlaybackCommand::Next));
    assert_eq!(state.play_prev_command(), Some(PlaybackCommand::Previous));
    assert_eq!(
        state.select_queue_song_command(3),
        Some(PlaybackCommand::PlayIndex(2))
    );

    // Seek 按当前曲目时长换算秒数，停止状态忽略。
    assert_eq!(
        state.seek_command(0.5),
        Some(PlaybackCommand::Seek { secs: 90.0 })
    );
    assert!((state.progress - 0.5).abs() < f32::EPSILON);

    // 音量与模式命令。
    assert_eq!(
        state.set_volume_command(1.5),
        Some(PlaybackCommand::SetVolume(1.0))
    );
    assert_eq!(state.volume, 1.0);
    assert_eq!(state.set_volume_command(f32::NAN), None);
    assert_eq!(state.mode.label(), "列表循环");
    let command = state.cycle_mode_command();
    assert_eq!(
        command,
        Some(PlaybackCommand::SetMode(
            bili_music_core::queue::PlayMode::Shuffle
        ))
    );
    assert_eq!(state.mode.label(), "随机播放");

    // 进度/状态/错误事件。
    state.handle_playback_event(PlaybackEvent::Progress {
        position_secs: 45.0,
        duration_secs: 180.0,
    });
    assert!((state.progress - 0.25).abs() < 0.001);
    state.handle_playback_event(PlaybackEvent::State(PlaybackStatus::Stopped));
    assert!(!state.playing);
    assert_eq!(state.progress, 0.0);
    assert_eq!(state.seek_command(0.5), None);
    state.handle_playback_event(PlaybackEvent::Error {
        message: "播放地址已失效，请重试".to_string(),
    });
    assert!(
        state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error && notice.text.contains("播放地址已失效"))
    );
}

#[test]
fn empty_library_has_no_playback_command() {
    let mut state = AppState::new();
    state.seed_songs_for_tests(Vec::new());
    assert_eq!(state.toggle_play_command(), None);
    assert_eq!(state.play_next_command(), None);
    assert_eq!(state.play_prev_command(), None);
}

#[test]
fn current_song_context_keeps_favorite_from_known_song() {
    let mut state = state_with_songs(1);
    state.songs[0].favorite = true;
    let item = PlaybackItem {
        song_id: 1,
        bvid: "BVtest000001".to_string(),
        cid: 1,
        title: "歌曲1".to_string(),
        artist: "测试作者".to_string(),
        duration: 180,
        favorite: false,
        accent: 0,
        cover: String::new(),
    };
    state.handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
        items: vec![item],
        current_index: Some(0),
        status: PlaybackStatus::Playing,
        mode: bili_music_core::queue::PlayMode::RepeatAll,
        volume: 0.7,
    }));
    assert!(
        state
            .current_song
            .as_ref()
            .is_some_and(|song| song.favorite)
    );
}

#[test]
fn format_time_handles_normal_and_negative_values() {
    assert_eq!(format_time(0), "0:00");
    assert_eq!(format_time(213), "3:33");
    assert_eq!(format_time(-1), "0:00");
}
