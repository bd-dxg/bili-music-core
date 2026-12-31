use super::*;

#[test]
fn recognizes_direct_bvid_and_text_bvid() {
    assert_eq!(
        parse_video_input(" BV1GJ411x7h7 "),
        VideoInput::Bvid("BV1GJ411x7h7".to_string())
    );
    assert_eq!(
        parse_video_input("【官方 MV】BV1GJ411x7h7 分享"),
        VideoInput::Bvid("BV1GJ411x7h7".to_string())
    );
}

#[test]
fn recognizes_bilibili_video_links() {
    for raw in [
        "https://www.bilibili.com/video/BV1GJ411x7h7",
        "https://bilibili.com/video/BV1GJ411x7h7/?spm_id_from=333",
        "分享【标题】 https://www.bilibili.com/video/BV1GJ411x7h7?vd_source=123 快来听",
    ] {
        assert_eq!(
            parse_video_input(raw),
            VideoInput::Bvid("BV1GJ411x7h7".to_string()),
            "input: {raw}"
        );
    }
    // 带 p 参数时保留分 P 序号，供直接定位到该分 P。
    assert_eq!(
        parse_video_input("https://m.bilibili.com/video/BV1GJ411x7h7?p=1&share_source=copy"),
        VideoInput::BvidPage {
            bvid: "BV1GJ411x7h7".to_string(),
            page: 1
        }
    );
}

#[test]
fn recognizes_short_links() {
    assert_eq!(
        parse_video_input("https://b23.tv/abcXYZ"),
        VideoInput::ShortLink("https://b23.tv/abcXYZ".to_string())
    );
    assert_eq!(
        parse_video_input("【分享】https://b23.tv/abcXYZ"),
        VideoInput::ShortLink("https://b23.tv/abcXYZ".to_string())
    );
    assert!(matches!(
        parse_video_input("http://b23.tv/abcXYZ"),
        VideoInput::ShortLink(_)
    ));
}

#[test]
fn rejects_invalid_bvid_and_foreign_links() {
    assert!(matches!(
        parse_video_input("BV123"),
        VideoInput::Invalid(message) if message == "无效的 BV 号"
    ));
    assert!(matches!(
        parse_video_input("BV1GJ411x7h!"),
        VideoInput::Invalid(message) if message == "无效的 BV 号"
    ));
    assert!(matches!(
        parse_video_input("https://example.com/video/BV1GJ411x7h7"),
        VideoInput::Invalid(message) if message.contains("B 站视频链接")
    ));
    assert!(matches!(
        parse_video_input("https://www.bilibili.com/bangumi/play/ep123"),
        VideoInput::Invalid(message) if message.contains("BV 号")
    ));
    assert!(matches!(parse_video_input("   "), VideoInput::Invalid(_)));
}

#[test]
fn keeps_keywords_and_handles_multibyte_text_safely() {
    assert_eq!(
        parse_video_input("夜航星 中文歌曲"),
        VideoInput::Keyword("夜航星 中文歌曲".to_string())
    );
    assert_eq!(
        parse_video_input("中文 BV123 后缀"),
        VideoInput::Keyword("中文 BV123 后缀".to_string())
    );
    assert!(extract_bvid_from_text("中文字符很长很长很长很长的文本").is_none());
}

#[test]
fn extracts_bvid_only_from_bilibili_video_hosts() {
    assert_eq!(
        bvid_from_url("https://www.bilibili.com/video/BV1GJ411x7h7?p=1"),
        Some("BV1GJ411x7h7".to_string())
    );
    assert_eq!(bvid_from_url("https://b23.tv/abc"), None);
    assert_eq!(
        bvid_from_url("https://example.com/video/BV1GJ411x7h7"),
        None
    );
}

#[test]
fn cleans_search_titles_and_cover_urls() {
    assert_eq!(
        clean_title("在百万录音棚听《<em class=\"keyword\">夜航星</em>》&amp; Hi-res"),
        "在百万录音棚听《夜航星》& Hi-res"
    );
    assert_eq!(clean_title("  <em>  标题 </em> "), "标题");
    assert_eq!(clean_title("1+1<3 且无标签"), "1+1<3 且无标签");
    assert_eq!(clean_title("a<b>c"), "ac");
    assert_eq!(
        normalize_cover("//i0.hdslb.com/bfs/archive/a.jpg"),
        "https://i0.hdslb.com/bfs/archive/a.jpg"
    );
    assert_eq!(
        normalize_cover("http://i1.hdslb.com/bfs/archive/b.jpg"),
        "https://i1.hdslb.com/bfs/archive/b.jpg"
    );
    assert_eq!(normalize_cover("javascript:alert(1)"), "");
    assert_eq!(normalize_cover("https://user:pass@example.com/a.jpg"), "");
    assert_eq!(normalize_cover(""), "");
}

#[test]
fn parses_duration_text_variants() {
    assert_eq!(parse_duration_text("5:7"), 307);
    assert_eq!(parse_duration_text("0:07"), 7);
    assert_eq!(parse_duration_text("1:02:03"), 3723);
    assert_eq!(parse_duration_text("213"), 213);
    assert_eq!(parse_duration_text(""), 0);
    assert_eq!(parse_duration_text("oops"), 0);
}

#[test]
fn validates_allowed_redirect_targets() {
    let ok = reqwest::Url::parse("https://www.bilibili.com/video/BV1GJ411x7h7").unwrap();
    assert!(is_allowed_bilibili_link(&ok));
    let short = reqwest::Url::parse("https://b23.tv/abc").unwrap();
    assert!(is_allowed_bilibili_link(&short));
    for raw in [
        "http://www.bilibili.com/video/BV1GJ411x7h7",
        "https://evil.example/video/BV1GJ411x7h7",
        "https://user:pass@www.bilibili.com/video/BV1GJ411x7h7",
        "ftp://www.bilibili.com/video/BV1GJ411x7h7",
    ] {
        let url = reqwest::Url::parse(raw).unwrap();
        assert!(!is_allowed_bilibili_link(&url), "url: {raw}");
    }
}
