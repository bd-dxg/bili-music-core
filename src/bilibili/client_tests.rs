
use super::*;

fn audio_json(id: u32, codecs: &str, bw: u64, base: &str, backups: &[&str]) -> DashAudio {
    DashAudio {
        id,
        codecs: codecs.into(),
        mime_type: "audio/mp4".into(),
        mime_type_snake: String::new(),
        bandwidth: bw,
        base_url: base.into(),
        base_url_snake: String::new(),
        backup_url: backups.iter().map(|s| s.to_string()).collect(),
        backup_url_snake: Vec::new(),
    }
}

#[test]
fn bvid_validation() {
    assert!(valid_bvid("BV1GJ411x7h7"));
    assert!(!valid_bvid("av123"));
    assert!(!valid_bvid("BV1GJ411x7h"));
    assert!(!valid_bvid("BV1GJ411x7h!"));
}

#[test]
fn selects_highest_bandwidth_aac_lc_and_skips_he_aac() {
    let tracks = vec![
        audio_json(30216, "mp4a.40.5", 43_962, "https://a.example/64.m4s", &[]),
        audio_json(
            30232,
            "mp4a.40.2",
            102_931,
            "https://b.example/132.m4s",
            &[],
        ),
        audio_json(
            30280,
            "mp4a.40.2",
            203_786,
            "https://c.example/192.m4s?sig=1",
            &[
                "https://d.example/192.m4s?sig=2",
                "https://c.example/192.m4s?sig=1",
            ],
        ),
    ];
    let resolved = select_aac_lc(&tracks).unwrap();
    assert_eq!(
        resolved.urls,
        vec![
            "https://c.example/192.m4s?sig=1".to_string(),
            "https://d.example/192.m4s?sig=2".to_string()
        ]
    );
    assert!(
        resolved
            .headers
            .iter()
            .any(|(k, v)| k == "Referer" && v.contains("bilibili"))
    );
    assert_eq!(resolved.urls[0], "https://c.example/192.m4s?sig=1");
}

#[test]
fn rejects_only_he_aac_or_unsafe_urls() {
    let he = vec![audio_json(
        30216,
        "mp4a.40.5",
        43_962,
        "https://a.example/64.m4s",
        &[],
    )];
    assert!(matches!(
        select_aac_lc(&he),
        Err(BilibiliError::NoSupportedAudio(_))
    ));
    let http = vec![audio_json(
        30280,
        "mp4a.40.2",
        203_786,
        "http://c.example/a.m4s",
        &[],
    )];
    assert!(matches!(
        select_aac_lc(&http),
        Err(BilibiliError::NoSupportedAudio(_))
    ));
    let cred = vec![audio_json(
        30280,
        "mp4a.40.2",
        203_786,
        "https://user:pass@c.example/a.m4s",
        &[],
    )];
    assert!(matches!(
        select_aac_lc(&cred),
        Err(BilibiliError::NoSupportedAudio(_))
    ));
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
    let resolved = select_aac_lc(&dash.audio).unwrap();
    assert_eq!(resolved.urls.len(), 2);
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
