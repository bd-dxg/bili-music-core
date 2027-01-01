use bili_music_core::cache::{CacheCommand, CacheEntryStatus, CacheEvent, CacheKey, CacheSummary};

use crate::ui::model::{ConfirmAction, UiSong};
use crate::ui::state::AppState;

fn cache_key() -> CacheKey {
    CacheKey::new("BVcache00001", 1)
}

fn song() -> UiSong {
    UiSong {
        id: 1,
        bvid: "BVcache00001".to_string(),
        cid: 1,
        title: "缓存测试歌曲".to_string(),
        artist: "测试UP主".to_string(),
        duration: 180,
        favorite: false,
        accent: 0,
        cover: String::new(),
        cache_status: None,
        page: None,
    }
}

fn summary(enabled: bool, consent_seen: bool) -> CacheSummary {
    CacheSummary {
        enabled,
        consent_seen,
        used_bytes: 0,
        limit_bytes: 5 * 1024 * 1024 * 1024,
        ready_count: 0,
        failed_count: 0,
    }
}

#[test]
fn first_run_consent_prompt_toggles_and_persists_command() {
    let mut state = AppState::new();
    state.handle_cache_event(CacheEvent::Summary(summary(false, false)));
    let rendered = crate::ui::render::snapshot(&state);
    assert!(rendered.cache_consent_open);
    assert!(!rendered.cache_enabled);
    assert_eq!(rendered.cache_toggle_label, "启用缓存");

    let command = state.accept_cache_consent();
    assert_eq!(command, Some(CacheCommand::Enable));
    let rendered = crate::ui::render::snapshot(&state);
    assert!(!rendered.cache_consent_open);
    assert!(rendered.cache_enabled);

    state.handle_cache_event(CacheEvent::Summary(summary(true, true)));
    assert_eq!(state.toggle_cache_command(), Some(CacheCommand::Disable));
    state.handle_cache_event(CacheEvent::Summary(summary(false, true)));
    let rendered = crate::ui::render::snapshot(&state);
    assert!(!rendered.cache_consent_open);
    assert_eq!(rendered.cache_toggle_label, "启用缓存");
}

#[test]
fn declining_consent_keeps_cache_disabled_and_hides_prompt() {
    let mut state = AppState::new();
    state.handle_cache_event(CacheEvent::Summary(summary(false, false)));
    let command = state.decline_cache_consent();
    assert_eq!(command, Some(CacheCommand::DeclineConsent));
    let rendered = crate::ui::render::snapshot(&state);
    assert!(!rendered.cache_consent_open);
    assert!(!rendered.cache_enabled);
}

#[test]
fn entry_events_update_song_and_queue_status_text() {
    let mut state = AppState::new();
    state.seed_songs_for_tests(vec![song()]);
    let key = cache_key();

    state.handle_cache_event(CacheEvent::EntryChanged {
        key: key.clone(),
        status: CacheEntryStatus::Caching,
        size: 0,
        error: String::new(),
    });
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.songs[0].cache_text, "缓存中");
    assert_eq!(rendered.songs[0].cache_state, 2);

    state.handle_cache_event(CacheEvent::EntryChanged {
        key: key.clone(),
        status: CacheEntryStatus::Ready,
        size: 1024,
        error: String::new(),
    });
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.songs[0].cache_text, "已缓存");

    state.handle_cache_event(CacheEvent::EntryChanged {
        key: key.clone(),
        status: CacheEntryStatus::Failed,
        size: 0,
        error: "网络连接失败".to_string(),
    });
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.songs[0].cache_text, "缓存失败");
    assert_eq!(rendered.songs[0].cache_state, 4);

    state.handle_cache_event(CacheEvent::EntryRemoved { key: key.clone() });
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.songs[0].cache_text, "");

    state.handle_cache_event(CacheEvent::EntryChanged {
        key: key.clone(),
        status: CacheEntryStatus::Ready,
        size: 1024,
        error: String::new(),
    });
    state.handle_cache_event(CacheEvent::Cleared);
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.songs[0].cache_text, "");
    assert!(!state.cache_status_map.contains_key(&key));
}

#[test]
fn summary_updates_usage_failed_retry_and_clear_confirmation() {
    let mut state = AppState::new();
    state.handle_cache_event(CacheEvent::Summary(CacheSummary {
        enabled: true,
        consent_seen: true,
        used_bytes: 1024 * 1024 * 1024,
        limit_bytes: 5 * 1024 * 1024 * 1024,
        ready_count: 3,
        failed_count: 1,
    }));
    let rendered = crate::ui::render::snapshot(&state);
    assert_eq!(rendered.cache_usage_text, "1.00 GB / 5.00 GB");
    assert_eq!(rendered.cache_count_text, "已缓存 3 首 · 失败 1 首");
    assert!(rendered.cache_has_failed);
    assert_eq!(
        state.retry_failed_cache_command(),
        Some(CacheCommand::RetryFailed)
    );

    state.open_cache_dialog();
    assert!(crate::ui::render::snapshot(&state).cache_dialog_open);
    state.request_clear_cache();
    let rendered = crate::ui::render::snapshot(&state);
    assert!(!rendered.cache_dialog_open);
    assert!(rendered.confirm_open);
    assert!(matches!(
        state.confirm_dialog.as_ref().map(|dialog| &dialog.action),
        Some(ConfirmAction::ClearCache)
    ));
    let worker_commands = state.accept_confirm_dialog();
    assert!(worker_commands.is_empty());
    assert_eq!(state.take_pending_cache(), vec![CacheCommand::Clear]);
}

#[test]
fn accepted_song_add_queues_cache_enqueue_command() {
    let mut state = AppState::new();
    let commands = state.handle_library_songs_added(
        1,
        crate::ui::model::AddSongsSummary {
            added: 2,
            duplicates: 0,
            error: None,
            added_song_ids: vec![11, 12],
        },
    );
    assert!(!commands.is_empty());
    assert_eq!(
        state.take_pending_cache(),
        vec![CacheCommand::EnqueueSongIds(vec![11, 12])]
    );
}
