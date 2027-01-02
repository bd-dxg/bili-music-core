//! 用系统默认浏览器打开外部链接。

use bili_music_core::bilibili::error::valid_bvid;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

const VIDEO_PREFIX: &str = "https://www.bilibili.com/video/";

/// 只允许 B 站视频页地址（可带合法的 `?p=N`），避免把任意 URL 交给系统 shell。
fn is_bilibili_video_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(VIDEO_PREFIX) else {
        return false;
    };
    let (bvid, query) = match rest.split_once('?') {
        Some((bvid, query)) => (bvid, Some(query)),
        None => (rest, None),
    };
    if !valid_bvid(bvid) {
        return false;
    }
    match query {
        None => true,
        Some(query) => query.strip_prefix("p=").is_some_and(|page| {
            !page.is_empty()
                && page.chars().all(|c| c.is_ascii_digit())
                && page.parse::<u32>().is_ok_and(|page| page > 0)
        }),
    }
}

/// 允许交给系统 shell 打开的外部地址：B 站视频页（可带合法 `?p=N`）与官网下载页。
fn is_allowed_url(url: &str) -> bool {
    url == bili_music_core::test_build::DOWNLOAD_URL || is_bilibili_video_url(url)
}

/// 用系统默认浏览器打开 B 站视频页或官网下载页。返回值小于等于 32 视为失败。
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if !is_allowed_url(url) {
        return Err("仅支持打开 B 站视频链接或官网下载页".to_string());
    }
    let verb = HSTRING::from("open");
    let file = HSTRING::from(url);
    let result = unsafe {
        ShellExecuteW(
            None,
            &verb,
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err("无法打开默认浏览器".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_url, is_bilibili_video_url};
    use bili_music_core::bilibili::watch_url;

    /// 链接生成方与白名单校验方必须保持契约，任一边改动都让测试失败。
    #[test]
    fn watch_url_output_always_passes_whitelist() {
        for (bvid, page) in [
            ("BV1GJ411x7h7", None),
            ("BV1GJ411x7h7", Some(1)),
            ("BV1ng4y1g7ZS", Some(65535)),
        ] {
            let url = watch_url(bvid, page).expect("合法 BV 号应能生成链接");
            assert!(is_bilibili_video_url(&url), "white-list rejected: {url}");
        }
    }

    #[test]
    fn allows_only_the_official_download_page_as_non_video() {
        assert!(is_allowed_url(bili_music_core::test_build::DOWNLOAD_URL));
        assert!(!is_allowed_url("https://music.bddxg.top/"));
        assert!(!is_allowed_url("https://evil.example/"));
    }

    #[test]
    fn accepts_only_bilibili_video_urls() {
        assert!(is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7"
        ));
        assert!(is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7?p=3"
        ));
        assert!(!is_bilibili_video_url(
            "https://evil.example/video/BV1GJ411x7h7"
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/read/BV1GJ411x7h7"
        ));
        assert!(!is_bilibili_video_url(
            "http://www.bilibili.com/video/BV1GJ411x7h7"
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7/../x"
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7?foo=bar"
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7?p="
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7?p=0"
        ));
        assert!(!is_bilibili_video_url(
            "https://www.bilibili.com/video/BV1GJ411x7h7?p=99999999999999999999"
        ));
    }
}
