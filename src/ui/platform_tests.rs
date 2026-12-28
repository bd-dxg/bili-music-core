use crate::platform::{MediaButton, PlatformEvent};
use crate::ui::test_support::{Harness, add_song};
use bili_music_core::music::MusicService;
use bili_music_core::playback::{
    PlaybackCommand, PlaybackEvent, PlaybackItem, PlaybackStatus, QueueSnapshot,
};
use bili_music_core::queue::PlayMode as AudioPlayMode;

fn harness_with_songs() -> Harness {
    let service = MusicService::in_memory().unwrap();
    add_song(&service, "BVplat00001", "晴天", "周杰伦", 200);
    add_song(&service, "BVplat00002", "Lemon", "米津玄師", 100);
    add_song(&service, "BVplat00003", "夜航星", "不才", 150);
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
        })
        .collect()
}

fn set_playing(harness: &mut Harness, current_index: usize) {
    harness
        .state
        .handle_playback_event(PlaybackEvent::Queue(QueueSnapshot {
            items: items(harness),
            current_index: Some(current_index),
            status: PlaybackStatus::Playing,
            mode: AudioPlayMode::RepeatAll,
            volume: 0.7,
        }));
}

#[test]
fn media_buttons_map_to_expected_playback_commands() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 0);

    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play)),
        Vec::new()
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Pause)),
        vec![PlaybackCommand::Pause]
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Next)),
        vec![PlaybackCommand::Next]
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Previous)),
        vec![PlaybackCommand::Previous]
    );

    // 暂停时 Play 恢复；停止但仍有当前队列项时 Play 重新开始当前曲目。
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play)),
        vec![PlaybackCommand::Play]
    );
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Stopped));
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play)),
        vec![PlaybackCommand::Play]
    );
}

#[test]
fn media_play_on_empty_state_is_noop() {
    let mut harness = Harness::in_memory();
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play)),
        Vec::new()
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Next)),
        Vec::new()
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Previous)),
        Vec::new()
    );
}

#[test]
fn media_play_without_queue_starts_selected_song() {
    let mut harness = harness_with_songs();
    let selected = harness.state.songs[1].id;
    harness.state.select_song(selected);
    let commands = harness
        .state
        .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play));
    assert!(matches!(
        commands.as_slice(),
        [PlaybackCommand::PlayQueue { start_index, .. }] if *start_index == 1
    ));
}

#[test]
fn suspend_while_playing_pauses_and_resume_recovers_at_position() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 1);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 40.0,
            duration_secs: 100.0,
        });

    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Suspend),
        vec![PlaybackCommand::Pause]
    );
    assert!(
        harness
            .state
            .suspend_resume_position
            .is_some_and(|position| (position - 40.0).abs() < 0.001)
    );

    let resume = harness.state.handle_platform_event(PlatformEvent::Resume);
    match resume.as_slice() {
        [PlaybackCommand::RecoverAfterSuspend { position_secs }] => {
            assert!((*position_secs - 40.0).abs() < 0.001);
        }
        other => panic!("应发出恢复播放命令，实际: {other:?}"),
    }
    assert_eq!(harness.state.suspend_resume_position, None);
    // 重复的 Resume 事件为空操作。
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Resume),
        Vec::new()
    );
}

#[test]
fn suspend_without_active_playback_does_not_recover() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 50.0,
            duration_secs: 200.0,
        });
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Suspend),
        Vec::new()
    );
    assert_eq!(harness.state.suspend_resume_position, None);
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Resume),
        Vec::new()
    );

    // 停止状态（含无队列）挂起与恢复均无操作。
    let mut idle = Harness::in_memory();
    assert_eq!(
        idle.state.handle_platform_event(PlatformEvent::Suspend),
        Vec::new()
    );
    assert_eq!(
        idle.state.handle_platform_event(PlatformEvent::Resume),
        Vec::new()
    );
}

#[test]
fn explicit_user_playback_command_clears_pending_suspend_position() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 30.0,
            duration_secs: 200.0,
        });
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Suspend),
        vec![PlaybackCommand::Pause]
    );
    assert!(harness.state.suspend_resume_position.is_some());

    // 挂起后用户显式切歌：丢弃旧位置，不再按旧位置恢复。
    assert_eq!(
        harness.state.play_next_command(),
        Some(PlaybackCommand::Next)
    );
    assert_eq!(harness.state.suspend_resume_position, None);
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Resume),
        Vec::new()
    );
}

#[test]
fn media_play_clears_pending_suspend_resume_position() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 0);
    harness
        .state
        .handle_playback_event(PlaybackEvent::Progress {
            position_secs: 25.0,
            duration_secs: 200.0,
        });
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Suspend),
        vec![PlaybackCommand::Pause]
    );
    // 挂起后的暂停事件到达，用户随后按了媒体键播放：不再按挂起位置自动恢复。
    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::MediaButton(MediaButton::Play)),
        vec![PlaybackCommand::Play]
    );
    assert_eq!(harness.state.suspend_resume_position, None);
    assert_eq!(
        harness.state.handle_platform_event(PlatformEvent::Resume),
        Vec::new()
    );
}

#[test]
fn platform_now_playing_reflects_current_track_and_state() {
    let mut harness = harness_with_songs();
    set_playing(&mut harness, 1);
    let (title, artist, state) = harness.state.platform_now_playing();
    assert_eq!(title, "Lemon");
    assert_eq!(artist, "米津玄師");
    assert_eq!(state, crate::platform::PlatformPlaybackState::Playing);

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    let (_, _, state) = harness.state.platform_now_playing();
    assert_eq!(state, crate::platform::PlatformPlaybackState::Paused);

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Error));
    let (_, _, state) = harness.state.platform_now_playing();
    assert_eq!(state, crate::platform::PlatformPlaybackState::Stopped);

    let idle = Harness::in_memory();
    let (title, artist, state) = idle.state.platform_now_playing();
    assert!(title.is_empty());
    assert!(artist.is_empty());
    assert_eq!(state, crate::platform::PlatformPlaybackState::Stopped);
}
