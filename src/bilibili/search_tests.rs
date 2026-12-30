use super::*;
use crate::bilibili::models::{ApiEnvelope, SearchData, VideoInfo, VideoOwner, VideoStat};

fn set_cookie(value: &str) -> reqwest::header::HeaderValue {
    reqwest::header::HeaderValue::from_str(value).unwrap()
}

#[test]
fn extracts_only_whitelisted_guest_cookies() {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.append(
        reqwest::header::SET_COOKIE,
        set_cookie("buvid3=ABC123info; Path=/; Domain=.bilibili.com; HttpOnly"),
    );
    headers.append(
        reqwest::header::SET_COOKIE,
        set_cookie("b_nut=1700000000; Path=/"),
    );
    headers.append(
        reqwest::header::SET_COOKIE,
        set_cookie("SESSDATA=secret; Path=/; HttpOnly"),
    );
    headers.append(
        reqwest::header::SET_COOKIE,
        set_cookie("buvid4=bad value; Path=/"),
    );
    let header = extract_guest_cookie_header(&headers).unwrap();
    assert_eq!(header, "buvid3=ABC123info; b_nut=1700000000");
    assert!(!header.contains("SESSDATA"));
    assert!(!header.contains("secret"));
}

#[test]
fn guest_cookie_header_is_none_without_candidates() {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.append(reqwest::header::SET_COOKIE, set_cookie("foo=bar"));
    assert!(extract_guest_cookie_header(&headers).is_none());
}

#[test]
fn builds_video_card_from_view_info() {
    let info = VideoInfo {
        bvid: "BV1GJ411x7h7".into(),
        cid: 137649199,
        title: "【官方 MV】<em>Never</em> &amp; You".into(),
        duration: 213,
        pic: "//i0.hdslb.com/bfs/archive/a.jpg".into(),
        owner: VideoOwner {
            name: " 测试UP主 ".into(),
        },
        stat: VideoStat { view: 456_789 },
        pages: Vec::new(),
    };
    let card = video_card_from_info(info, "BV1GJ411x7h7");
    assert_eq!(card.bvid, "BV1GJ411x7h7");
    assert_eq!(card.cid, 137649199);
    assert_eq!(card.title, "【官方 MV】Never & You");
    assert_eq!(card.artist, "测试UP主");
    assert_eq!(card.cover, "https://i0.hdslb.com/bfs/archive/a.jpg");
    assert_eq!(card.duration, 213);
    assert_eq!(card.views, 456_789);
    assert_eq!(card.key(), "BV1GJ411x7h7:137649199");
}

#[test]
fn falls_back_for_empty_title_and_invalid_response_bvid() {
    let info = VideoInfo {
        bvid: String::new(),
        cid: 42,
        title: "  <em></em> ".into(),
        duration: 0,
        pic: "javascript:alert(1)".into(),
        owner: VideoOwner::default(),
        stat: Default::default(),
        pages: Vec::new(),
    };
    let card = video_card_from_info(info, "BV1GJ411x7h7");
    assert_eq!(card.bvid, "BV1GJ411x7h7");
    assert_eq!(card.title, "未命名视频");
    assert_eq!(card.cover, "");
    assert_eq!(card.artist, "");
    assert_eq!(card.views, 0);
}

#[test]
fn parses_search_response_with_string_and_numeric_duration() {
    let json = r#"{
        "code": 0,
        "message": "OK",
        "data": {
            "result": [
                {"type": "video", "bvid": "BV1GJ411x7h7", "title": "<em>歌曲</em>",
                 "author": "UP", "pic": "//i0.hdslb.com/a.jpg", "duration": "5:7"},
                {"type": "video", "bvid": "BV1ng4y1g7ZS", "title": "t2",
                 "author": "UP2", "pic": "", "duration": 213},
                null
            ]
        }
    }"#;
    let envelope: ApiEnvelope<SearchData> = serde_json::from_str(json).unwrap();
    assert_eq!(envelope.code, 0);
    let items = envelope.data.unwrap().result.unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].as_ref().unwrap().duration, 307);
    assert_eq!(items[1].as_ref().unwrap().duration, 213);
    assert!(items[2].is_none());
}

#[test]
fn parses_video_view_with_owner_and_missing_optional_fields() {
    let json = r#"{"code":0,"message":"OK","data":{"bvid":"BV1GJ411x7h7","cid":137649199,"title":"t","duration":213,"pic":"http://i1.hdslb.com/a.jpg","owner":{"mid":1,"name":"UP主"}}}"#;
    let envelope: ApiEnvelope<VideoInfo> = serde_json::from_str(json).unwrap();
    let info = envelope.data.unwrap();
    assert_eq!(info.owner.name, "UP主");
    assert_eq!(info.pic, "http://i1.hdslb.com/a.jpg");
    let minimal: ApiEnvelope<VideoInfo> = serde_json::from_str(
        r#"{"code":0,"message":"OK","data":{"bvid":"BV1GJ411x7h7","cid":1,"title":"t","duration":1}}"#,
    )
    .unwrap();
    let minimal = minimal.data.unwrap();
    assert_eq!(minimal.owner.name, "");
    assert_eq!(minimal.stat.view, 0);
}

#[test]
fn parses_video_view_play_count() {
    let json = r#"{"code":0,"message":"OK","data":{"bvid":"BV1GJ411x7h7","cid":1,"title":"t","duration":1,"owner":{"name":"UP"},"stat":{"view":123456,"danmaku":7}}}"#;
    let envelope: ApiEnvelope<VideoInfo> = serde_json::from_str(json).unwrap();
    let info = envelope.data.unwrap();
    assert_eq!(info.stat.view, 123_456);
    assert_eq!(video_card_from_info(info, "BV1GJ411x7h7").views, 123_456);
}
