use bili_music_core::bilibili::VideoCard;
use bili_music_core::bilibili::watch_url;
use bili_music_core::music::models::NewSong;
use bili_music_core::music::MusicService;

use crate::ui::model::SearchEvent;
use crate::ui::service_query::song_page;
use crate::ui::test_support::{Harness, collection_card, search_card, start_search};

#[test]
fn watch_url_builds_bilibili_links_only_for_valid_bvid() {
    assert_eq!(
        watch_url("BV1GJ411x7h7", None).as_deref(),
        Some("https://www.bilibili.com/video/BV1GJ411x7h7")
    );
    assert_eq!(
        watch_url("BV1GJ411x7h7", Some(3)).as_deref(),
        Some("https://www.bilibili.com/video/BV1GJ411x7h7?p=3")
    );
    assert_eq!(
        watch_url("BV1GJ411x7h7", Some(0)).as_deref(),
        Some("https://www.bilibili.com/video/BV1GJ411x7h7")
    );
    assert_eq!(watch_url("av123", None), None);
    assert_eq!(watch_url("https://evil.example/x", None), None);
}

#[test]
fn song_page_reads_page_from_extra_json_only_when_valid() {
    assert_eq!(song_page("{}"), None);
    assert_eq!(song_page("not json"), None);
    assert_eq!(song_page(r#"{"page":0}"#), None);
    assert_eq!(song_page(r#"{"page":-1}"#), None);
    assert_eq!(song_page(r#"{"page":"2"}"#), None);
    assert_eq!(song_page(r#"{"page":7}"#), Some(7));
}

#[test]
fn collection_member_and_header_search_urls_use_bvid_and_page() {
    let mut harness = Harness::in_memory();
    let (token, _) = start_search(&mut harness, "无损");
    let follow = harness.state.handle_search_event(SearchEvent::Results {
        token,
        result: Ok(vec![
            search_card("BV1single001", 10, "普通歌曲"),
            VideoCard {
                page_count: 150,
                page_number: None,
                ..search_card("BV1hE4Q6KEUg", 1, "经典老歌")
            },
            collection_card("BV1hE4Q6KEUg", 12, "02.值得", 150, 2),
        ]),
    });
    harness.drive(follow);
    harness
        .state
        .toggle_search_expand("BV1hE4Q6KEUg:collection");

    let key = harness.snapshot().search_results[0].key.to_string();
    assert_eq!(
        harness.state.search_video_url(&key).as_deref(),
        Some("https://www.bilibili.com/video/BV1single001")
    );
    let header_key = harness.snapshot().search_results[1].key.to_string();
    assert_eq!(
        harness.state.search_video_url(&header_key).as_deref(),
        Some("https://www.bilibili.com/video/BV1hE4Q6KEUg")
    );
    let member_key = harness.snapshot().search_results[2].key.to_string();
    assert_eq!(
        harness.state.search_video_url(&member_key).as_deref(),
        Some("https://www.bilibili.com/video/BV1hE4Q6KEUg?p=2")
    );
    assert_eq!(harness.state.search_video_url("missing:key"), None);
}

#[test]
fn song_url_uses_saved_page_and_stays_none_without_extra_metadata() {
    let service = MusicService::in_memory().unwrap();
    let mut with_page = NewSong::new("BV1GJ411x7h7", 2, "第一P");
    with_page.extra_json = Some(r#"{"page":1}"#.to_string());
    service.library().add_song(with_page).unwrap();
    let plain = service.library().add_song(NewSong::new("BV1ng4y1g7ZS", 1, "无分P")).unwrap();
    let harness = Harness::from_service(service);
    let paged_id = harness
        .state
        .songs
        .iter()
        .find(|song| song.page == Some(1))
        .unwrap()
        .id;
    assert_eq!(
        harness.state.song_video_url(paged_id).as_deref(),
        Some("https://www.bilibili.com/video/BV1GJ411x7h7?p=1")
    );
    let plain_song = harness
        .state
        .songs
        .iter()
        .find(|song| song.id == plain.id)
        .unwrap();
    assert_eq!(plain_song.page, None);
    assert_eq!(
        harness.state.song_video_url(plain_song.id).as_deref(),
        Some("https://www.bilibili.com/video/BV1ng4y1g7ZS")
    );
    assert_eq!(harness.state.song_video_url(i64::MAX), None);
}
