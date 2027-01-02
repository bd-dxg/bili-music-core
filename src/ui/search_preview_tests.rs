use bili_music_core::bilibili::VideoCard;
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};
use bili_music_core::queue::PlayMode as AudioPlayMode;

use crate::ui::model::{PreviewState, SearchEvent, WorkerCommand};
use crate::ui::test_support::{Harness, collection_card, search_card, set_platform_playing, start_search};

fn header_card(bvid: &str, cid: i64, title: &str) -> VideoCard {
    VideoCard {
        page_count: 2,
        ..search_card(bvid, cid, title)
    }
}

/// 搜索结果：一个两 P 合集（首行 + 一个分 P）和一首单视频，返回首行与单视频的行标识。
fn seed_search(harness: &mut Harness) -> (String, String) {
    let (token, _) = start_search(harness, "夜航星");
    let commands = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![
            header_card("BVcol000001", 10, "合集视频"),
            collection_card("BVcol000001", 10, "合集视频 P1", 2, 1),
            search_card("BVsolo00001", 20, "试听歌曲"),
        ]),
    });
    harness.drive(commands);
    let snapshot = harness.snapshot();
    (
        snapshot.search_results[0].key.to_string(),
        snapshot.search_results[1].key.to_string(),
    )
}

fn preview_item_for(card: &VideoCard) -> PlaybackItem {
    PlaybackItem {
        song_id: 0,
        bvid: card.bvid.clone(),
        cid: card.cid,
        title: card.title.clone(),
        artist: card.artist.clone(),
        duration: card.duration,
        favorite: false,
        accent: 0,
        cover: card.cover.clone(),
    }
}

fn snapshot_with(preview: Option<PlaybackItem>, status: PlaybackStatus) -> PlaybackEvent {
    PlaybackEvent::Queue(QueueSnapshot {
        items: Vec::new(),
        current_index: None,
        preview,
        status,
        mode: AudioPlayMode::RepeatAll,
        volume: 0.7,
    })
}

#[test]
fn preview_request_builds_temp_item_and_toggles_stop() {
    let mut harness = Harness::in_memory();
    harness.refresh_library();
    let (header_key, single_key) = seed_search(&mut harness);
    assert_eq!(header_key, "BVcol000001:collection");

    // 合集首行不是一首歌，不能试听。
    assert!(harness.state.preview_search_result(&header_key).is_none());
    // 首行与第一 P 的 cid 相同：按 BV 号与分 P 对回的是分 P 行，不是首行。
    assert_eq!(
        harness.state.search_key_of("BVcol000001", 10).as_deref(),
        Some("BVcol000001:10:p1")
    );

    harness.state.restored_playback = Some(crate::ui::model::RestoredPlayback {
        items: Vec::new(),
        current_index: 0,
        position_secs: 0.0,
    });
    let command = harness.state.preview_search_result(&single_key);
    let PlaybackCommand::Preview { item } = command.expect("应发出试听命令") else {
        panic!("应是试听命令");
    };
    assert_eq!(item.song_id, 0);
    assert_eq!(item.bvid, "BVsolo00001");
    assert_eq!(item.cid, 20);
    assert_eq!(item.title, "试听歌曲");
    assert_eq!(item.duration, 200);
    assert_eq!(harness.state.preview.as_ref().map(|p| p.key.as_str()), Some(single_key.as_str()));
    assert!(harness.state.restored_playback.is_none());

    let snapshot = harness.snapshot();
    assert!(!snapshot.search_results[0].previewing);
    assert!(snapshot.search_results[1].previewing);
    assert!(snapshot.current_previewing);

    // 再点同一首：停止试听。
    let command = harness.state.preview_search_result(&single_key);
    assert!(matches!(command, Some(PlaybackCommand::StopPreview)));
    assert!(harness.state.preview.is_none());
    assert!(!harness.snapshot().search_results[1].previewing);
}

#[test]
fn preview_snapshot_skips_history_and_session_and_tracks_worker() {
    let mut harness = crate::ui::test_support::platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
    harness.state.take_pending_worker();
    let queue = harness.state.playback_queue.clone();
    assert_eq!(queue.len(), 3);
    let (_, single_key) = seed_search(&mut harness);
    let card = search_card("BVsolo00001", 20, "试听歌曲");
    let item = preview_item_for(&card);

    harness
        .state
        .handle_playback_event(snapshot_with(Some(item.clone()), PlaybackStatus::Playing));
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 30.0,
            duration_secs: 200.0,
        });
    for command in harness.state.take_pending_worker() {
        assert!(
            !matches!(
                command,
                WorkerCommand::RecordPlayed { .. } | WorkerCommand::SavePlaybackSession { .. }
            ),
            "试听不应记历史或写播放会话: {command:?}"
        );
    }
    assert_eq!(harness.state.current_song.as_ref().map(|s| s.title.as_str()), Some("试听歌曲"));
    assert!(harness.state.playing);
    assert!(harness.snapshot().current_previewing);

    // 界面还没记下试听（如先收到播放核心回报）：按 BV 号与分 P 对回结果行。
    harness.state.preview = None;
    harness
        .state
        .handle_playback_event(snapshot_with(Some(item.clone()), PlaybackStatus::Playing));
    assert_eq!(harness.state.preview.as_ref().map(|p| p.key.as_str()), Some(single_key.as_str()));

    // 播放核心结束试听：界面清掉试听，底栏回到队列当前曲，恢复正常保存会话。
    harness.state.handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
        items: queue.clone(),
        current_index: Some(0),
        preview: None,
        status: PlaybackStatus::Stopped,
        mode: AudioPlayMode::RepeatAll,
        volume: 0.7,
    }));
    assert!(harness.state.preview.is_none());
    assert_eq!(
        harness.state.current_song.as_ref().map(|s| s.title.as_str()),
        Some(queue[0].title.as_str())
    );
    assert!(!harness.snapshot().current_previewing);
    assert!(harness.state.take_pending_worker().iter().any(|command| {
        matches!(command, WorkerCommand::SavePlaybackSession { queue_song_ids, .. } if queue_song_ids.len() == queue.len())
    }));
}

#[test]
fn stopped_preview_keeps_bottom_bar_and_play_button_replays_preview() {
    let mut harness = crate::ui::test_support::platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
    harness.state.take_pending_worker();
    let second_id = harness.state.songs[1].id;
    let card = search_card("BVsolo00001", 20, "试听歌曲");
    let item = preview_item_for(&card);
    harness.state.preview = Some(PreviewState {
        key: card.key(),
        item: item.clone(),
    });
    harness
        .state
        .handle_playback_event(snapshot_with(Some(item), PlaybackStatus::Stopped));

    // 停止状态下选中列表歌曲不替换底栏的试听歌曲。
    harness.state.select_song(second_id);
    assert_eq!(harness.state.selected_id, Some(second_id));
    assert_eq!(harness.state.current_song.as_ref().map(|s| s.title.as_str()), Some("试听歌曲"));
    assert_eq!(harness.state.current_song.as_ref().map(|s| s.id), Some(0));

    // 播放键重播试听，不是从选中歌曲重建队列。
    harness.state.restored_playback = Some(crate::ui::model::RestoredPlayback {
        items: Vec::new(),
        current_index: 0,
        position_secs: 0.0,
    });
    let command = harness.state.toggle_play_command();
    assert!(matches!(command, Some(PlaybackCommand::TogglePlay)));
    assert!(harness.state.restored_playback.is_none());
}
