//! 分 P 展开：把 `view` 返回的视频信息拆成可添加的歌曲卡片列表。

use crate::bilibili::error::BilibiliError;
use crate::bilibili::models::{VideoCard, VideoInfo};
use crate::bilibili::search::video_card_from_info;

/// 分 P 歌名：优先用清理后的分 P 标题；part 为空或与视频标题重复时回退视频标题。
pub(super) fn page_title(part: &str, video_title: &str) -> String {
    let cleaned = crate::bilibili::input::clean_page_title(part);
    if cleaned.is_empty() || cleaned == video_title {
        video_title.to_string()
    } else {
        cleaned
    }
}

fn card_for_page(base: &VideoCard, page: &crate::bilibili::models::VideoPage) -> VideoCard {
    VideoCard {
        bvid: base.bvid.clone(),
        cid: page.cid,
        title: page_title(&page.part, &base.title),
        artist: base.artist.clone(),
        cover: base.cover.clone(),
        duration: i64::try_from(page.duration).unwrap_or(i64::MAX),
        views: base.views,
        page_count: base.page_count,
        page_number: Some(page.page),
    }
}

/// 把视频展开为可添加的歌曲列表：多 P 视频逐个分 P 展开，单 P 只返回一条。
pub(super) fn expand_cards(info: &VideoInfo, requested_bvid: &str) -> Vec<VideoCard> {
    let base = video_card_from_info(info.clone(), requested_bvid);
    if info.pages.len() <= 1 {
        return vec![base];
    }
    let cards: Vec<VideoCard> = info
        .pages
        .iter()
        .map(|page| card_for_page(&base, page))
        .collect();
    if cards.is_empty() {
        return vec![base];
    }
    cards
}

/// 按分 P 序号取出对应歌曲卡片；找不到该分 P 时报可读的中文错误。
pub(super) fn card_at_page(
    info: &VideoInfo,
    requested_bvid: &str,
    page: u32,
) -> Result<VideoCard, BilibiliError> {
    let base = video_card_from_info(info.clone(), requested_bvid);
    let Some(target) = info.pages.iter().find(|item| item.page == page) else {
        return Err(BilibiliError::InvalidInput(format!(
            "该视频没有第 {page} 个分 P"
        )));
    };
    Ok(card_for_page(&base, target))
}

#[cfg(test)]
mod tests {
    use super::page_title;

    #[test]
    fn prefers_cleaned_part_and_falls_back_to_video_title() {
        assert_eq!(page_title("7.年少有为", "深夜emo144首"), "年少有为");
        // part 与视频标题重复时回退，避免多 P 里出现同名。
        assert_eq!(page_title("深夜emo144首", "深夜emo144首"), "深夜emo144首");
        // part 为空时用视频标题。
        assert_eq!(page_title("", "某视频"), "某视频");
        assert_eq!(page_title("   ", "某视频"), "某视频");
    }
}
