use super::*;

#[test]
fn parses_page_param_from_video_link() {
    let link = "https://www.bilibili.com/video/BV1fXbi6CEYv?spm_id_from=333.788&vd_source=abc&p=8";
    assert_eq!(
        parse_video_input(link),
        VideoInput::BvidPage {
            bvid: "BV1fXbi6CEYv".to_string(),
            page: 8
        }
    );
    assert_eq!(page_from_url(link), Some(8));

    // 不带 p 参数的链接仍走裸 BV 号（多 P 需要展开）。
    let plain = "https://www.bilibili.com/video/BV1fXbi6CEYv";
    assert_eq!(
        parse_video_input(plain),
        VideoInput::Bvid("BV1fXbi6CEYv".to_string())
    );
    assert_eq!(page_from_url(plain), None);
}

#[test]
fn rejects_invalid_page_param() {
    for raw in [
        "https://www.bilibili.com/video/BV1fXbi6CEYv?p=0",
        "https://www.bilibili.com/video/BV1fXbi6CEYv?p=-1",
        "https://www.bilibili.com/video/BV1fXbi6CEYv?p=abc",
        "https://www.bilibili.com/video/BV1fXbi6CEYv?p=",
    ] {
        assert_eq!(page_from_url(raw), None, "url: {raw}");
        assert_eq!(
            parse_video_input(raw),
            VideoInput::Bvid("BV1fXbi6CEYv".to_string()),
            "url: {raw}"
        );
    }
}

#[test]
fn strips_page_number_prefix_from_part_title() {
    assert_eq!(clean_page_title("7.年少有为"), "年少有为");
    assert_eq!(clean_page_title("07、年少有为"), "年少有为");
    assert_eq!(clean_page_title("12 年少有为"), "年少有为");
    assert_eq!(clean_page_title("3) 罗生门"), "罗生门");
    assert_eq!(clean_page_title("  8. 罗生门  "), "罗生门");
}

#[test]
fn keeps_titles_that_start_with_digits() {
    // 数字后紧跟文字时不剥离，避免误伤真实标题。
    assert_eq!(clean_page_title("2002年的第一场雪"), "2002年的第一场雪");
    assert_eq!(clean_page_title("7"), "7");
    assert_eq!(clean_page_title("年少有为"), "年少有为");
    assert_eq!(clean_page_title(""), "");
    // 只有序号没有标题时保留原文，避免清成空串。
    assert_eq!(clean_page_title("7."), "7.");
}
