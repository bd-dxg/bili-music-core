use crate::platform::{GlobalHotKey, MediaButton, PlatformEvent};
use crate::ui::test_support::{Harness, platform_harness_with_songs, set_platform_playing};
use bili_music_core::playback::{PlaybackCommand, PlaybackEvent, PlaybackStatus};

#[test]
fn media_buttons_map_to_expected_playback_commands() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);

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
    let mut harness = platform_harness_with_songs();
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
fn global_hotkeys_reuse_playback_commands() {
    let mut harness = platform_harness_with_songs();
    set_platform_playing(&mut harness, 0);

    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::PlayPause)),
        vec![PlaybackCommand::TogglePlay]
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::Next)),
        vec![PlaybackCommand::Next]
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::Previous)),
        vec![PlaybackCommand::Previous]
    );
    assert_eq!(
        harness
            .state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::ToggleWindow)),
        Vec::new()
    );
}

#[test]
fn global_hotkeys_on_empty_state_are_noop() {
    let mut idle = Harness::in_memory();
    assert_eq!(
        idle.state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::PlayPause)),
        Vec::new()
    );
    assert_eq!(
        idle.state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::Next)),
        Vec::new()
    );
    assert_eq!(
        idle.state
            .handle_platform_event(PlatformEvent::GlobalHotKey(GlobalHotKey::Previous)),
        Vec::new()
    );
}
