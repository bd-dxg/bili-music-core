use crate::platform::{MediaButton, PlatformEvent};
use crate::ui::test_support::{Harness, platform_harness_with_songs, set_platform_playing};
use bili_music_core::playback::{PlaybackCommand, PlaybackEvent, PlaybackStatus};

#[test]
fn suspend_while_playing_pauses_and_resume_recovers_at_position() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 1);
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
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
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
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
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
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);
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
fn theme_changed_event_updates_state_and_has_no_playback_commands() {
    let mut harness = Harness::in_memory();
    assert!(!harness.state.light_theme);
    assert!(!crate::ui::render::snapshot(&harness.state).light_theme);
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::ThemeChanged(true)),
        Vec::new()
    );
    assert!(harness.state.light_theme);
    assert!(crate::ui::render::snapshot(&harness.state).light_theme);
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::ThemeChanged(false)),
        Vec::new()
    );
    assert!(!harness.state.light_theme);
}

#[test]
fn platform_now_playing_reflects_current_track_and_state() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 1);
    let (title, artist, state, cover) = harness.state.platform_now_playing();
    assert_eq!(title, "Lemon");
    assert_eq!(artist, "米津玄師");
    assert_eq!(state, crate::platform::PlatformPlaybackState::Playing);
    assert!(cover.is_none());

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Paused));
    let (_, _, state, _) = harness.state.platform_now_playing();
    assert_eq!(state, crate::platform::PlatformPlaybackState::Paused);

    harness
        .state
        .handle_playback_event(PlaybackEvent::State(PlaybackStatus::Error));
    let (_, _, state, _) = harness.state.platform_now_playing();
    assert_eq!(state, crate::platform::PlatformPlaybackState::Stopped);

    let idle = Harness::in_memory();
    let (title, artist, state, cover) = idle.state.platform_now_playing();
    assert!(title.is_empty());
    assert!(artist.is_empty());
    assert_eq!(state, crate::platform::PlatformPlaybackState::Stopped);
    assert!(cover.is_none());
}
