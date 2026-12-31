use crate::bilibili::models::{ApiEnvelope, PlayData, VideoInfo};
use crate::bilibili::pages::{card_at_page, expand_cards};

use super::*;

#[test]
fn bvid_validation() {
    assert!(valid_bvid("BV1GJ411x7h7"));
    assert!(!valid_bvid("av123"));
    assert!(!valid_bvid("BV1GJ411x7h"));
    assert!(!valid_bvid("BV1GJ411x7h!"));
}

#[test]
fn parses_dash_audio_with_snake_and_camel_fields() {
    let json = r#"{
            "dash": {
                "audio": [
                    {"id": 30280, "codecs": "mp4a.40.2", "bandwidth": 200000,
                     "base_url": "https://c.example/snake.m4s", "backup_url": ["https://d.example/b.m4s"],
                     "mime_type": "audio/mp4"},
                    null
                ]
            },
            "is_preview": 0,
            "timelength": 212000
        }"#;
    let play: PlayData = serde_json::from_str(json).unwrap();
    assert!(!play.is_preview());
    let dash = play.dash.unwrap();
    assert_eq!(dash.audio.len(), 1);
    assert_eq!(dash.audio[0].main_url(), "https://c.example/snake.m4s");
    assert_eq!(dash.audio[0].mime(), "audio/mp4");
}

#[test]
fn parses_video_info_and_rejects_preview() {
    let view = r#"{"code":0,"message":"OK","data":{"bvid":"BV1GJ411x7h7","cid":137649199,"title":"t","duration":213,"pages":[{"cid":137649199,"page":1,"part":"p1","duration":213}]}}"#;
    let envelope: ApiEnvelope<VideoInfo> = serde_json::from_str(view).unwrap();
    assert_eq!(envelope.code, 0);
    assert_eq!(envelope.data.unwrap().cid, 137649199);

    let preview = r#"{"dash":{"audio":[]},"is_preview":true}"#;
    let play: PlayData = serde_json::from_str(preview).unwrap();
    assert!(play.is_preview());
}

#[test]
fn parses_multi_page_view_response() {
    let view = r#"{"code":0,"message":"OK","data":{"bvid":"BV1fXbi6CEYv","cid":40998469664,"title":"深夜emo144首 | 我真的爱你 句句不轻易","duration":33452,"pages":[
        {"cid":40998469664,"page":1,"part":"深夜emo144首 | 我真的爱你 句句不轻易","duration":33452},
        {"cid":40999126059,"page":8,"part":"7.年少有为","duration":281}
    ]}}"#;
    let envelope: ApiEnvelope<VideoInfo> = serde_json::from_str(view).unwrap();
    let info = envelope.data.unwrap();
    assert_eq!(info.pages.len(), 2);
    // 默认 cid 是第一 P，带 p= 的链接要靠 pages 定位。
    assert_eq!(info.cid, 40998469664);
    let target = info.pages.iter().find(|item| item.page == 8).unwrap();
    assert_eq!(target.cid, 40999126059);
    assert_eq!(target.duration, 281);

    let cards = expand_cards(&info, "BV1fXbi6CEYv");
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[1].cid, 40999126059);
    assert_eq!(cards[1].title, "年少有为");
    assert_eq!(cards[1].duration, 281);
    assert_eq!(card_at_page(&info, "BV1fXbi6CEYv", 8).unwrap().title, "年少有为");
    assert!(card_at_page(&info, "BV1fXbi6CEYv", 99).is_err());
}
