use crate::ui::model::{ActiveView, PlaylistDialogMode};
use crate::ui::state::AppState;

pub(crate) fn format_time(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn to_slint_id(id: i64) -> i32 {
    id.clamp(0, i64::from(i32::MAX)) as i32
}

/// 播放量文案：不足 1 万显示原数，万/亿保留 1 位小数（整数时省略小数）。
pub(crate) fn format_play_count(views: u64) -> String {
    const WAN: f64 = 10_000.0;
    const YI: f64 = 100_000_000.0;
    let trimmed = |value: f64| {
        let text = format!("{value:.1}");
        text.strip_suffix(".0").unwrap_or(&text).to_string()
    };
    let count = views as f64;
    if count >= YI {
        format!("{}亿播放", trimmed(count / YI))
    } else if count >= WAN {
        let wan = (count / WAN * 10.0).round() / 10.0;
        // 9999.96 万四舍五入后进位成 1 亿
        if wan >= 10_000.0 {
            format!("{}亿播放", trimmed(wan / 10_000.0))
        } else {
            format!("{}万播放", trimmed(wan))
        }
    } else {
        format!("{views}播放")
    }
}

pub(crate) fn page_header(state: &AppState) -> (String, String, String) {
    let loading = state.view_loading && state.songs.is_empty();
    match state.active_view {
        ActiveView::Library => (
            "搜索歌曲".to_string(),
            if state.fatal_error.is_some() {
                "数据库不可用".to_string()
            } else {
                "搜索 B 站音乐并添加到音乐库".to_string()
            },
            "library".to_string(),
        ),
        ActiveView::History => (
            "最近播放".to_string(),
            if loading {
                "正在加载播放历史…".to_string()
            } else {
                format!("{} 首历史记录", state.total_songs)
            },
            "history".to_string(),
        ),
        ActiveView::Playlist(id) => {
            let playlist = state.playlists.iter().find(|p| p.id == id);
            let is_favorites = playlist.is_some_and(|p| p.is_favorites);
            let title = playlist
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "歌单".to_string());
            let subtitle = if loading {
                if is_favorites {
                    "正在加载收藏…".to_string()
                } else {
                    "正在加载歌单…".to_string()
                }
            } else if is_favorites {
                format!("{} 首收藏歌曲", state.total_songs)
            } else {
                match playlist.map(|p| p.description.as_str()) {
                    Some(description) if !description.is_empty() => {
                        format!("{} 首歌曲 · {description}", state.total_songs)
                    }
                    _ => format!("{} 首歌曲", state.total_songs),
                }
            };
            (title, subtitle, "playlist".to_string())
        }
    }
}

pub(crate) fn empty_state(state: &AppState) -> (String, String) {
    if state.fatal_error.is_some() {
        return (
            "音乐库无法加载".to_string(),
            "请查看上方错误信息，修复后重新启动应用".to_string(),
        );
    }
    if state.view_loading && state.songs.is_empty() {
        return ("正在加载音乐库…".to_string(), "请稍候".to_string());
    }
    match state.active_view {
        ActiveView::Library => (
            "音乐库还是空的".to_string(),
            "歌曲加入本地音乐库后会显示在这里".to_string(),
        ),
        ActiveView::History => (
            "还没有播放历史".to_string(),
            "播放歌曲后会自动记录在这里".to_string(),
        ),
        ActiveView::Playlist(id) => {
            if state.is_favorites_playlist(id) {
                (
                    "还没有收藏歌曲".to_string(),
                    "在歌曲行点击红心即可收藏".to_string(),
                )
            } else {
                (
                    "这个歌单还没有歌曲".to_string(),
                    "点击「＋ 添加歌曲」从音乐库选择歌曲".to_string(),
                )
            }
        }
    }
}

pub(crate) fn player_fields(state: &AppState) -> (String, String, String, String, i32, bool) {
    let Some(song) = state.current_song.as_ref() else {
        return (
            "未选择歌曲".to_string(),
            "从音乐库选择一首歌曲".to_string(),
            "0:00".to_string(),
            "0:00".to_string(),
            0,
            false,
        );
    };
    let duration = song.duration.max(0);
    let elapsed = ((duration as f32) * state.progress)
        .round()
        .clamp(0.0, duration as f32) as i64;
    (
        song.title.clone(),
        if song.artist.is_empty() {
            "未知作者".to_string()
        } else {
            song.artist.clone()
        },
        format_time(duration),
        format_time(elapsed),
        song.accent,
        song.favorite,
    )
}

pub(crate) fn playlist_dialog_fields(state: &AppState) -> (bool, String, String, String, bool) {
    match state.playlist_dialog.as_ref().map(|d| &d.mode) {
        Some(PlaylistDialogMode::Create) => (
            true,
            "新建歌单".to_string(),
            "创建一个歌单来整理喜欢的音乐".to_string(),
            "创建歌单".to_string(),
            false,
        ),
        Some(PlaylistDialogMode::Edit { .. }) => (
            true,
            "编辑歌单".to_string(),
            "修改歌单名称或描述，也可以删除当前歌单".to_string(),
            "保存修改".to_string(),
            true,
        ),
        None => (
            false,
            "新建歌单".to_string(),
            "创建一个歌单来整理喜欢的音乐".to_string(),
            "创建歌单".to_string(),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::format_play_count;

    #[test]
    fn formats_play_count_by_magnitude() {
        assert_eq!(format_play_count(0), "0播放");
        assert_eq!(format_play_count(9999), "9999播放");
        assert_eq!(format_play_count(10_000), "1万播放");
        assert_eq!(format_play_count(12_345), "1.2万播放");
        assert_eq!(format_play_count(1_000_000), "100万播放");
        assert_eq!(format_play_count(99_999_999), "1亿播放");
        assert_eq!(format_play_count(123_456_789), "1.2亿播放");
    }
}
