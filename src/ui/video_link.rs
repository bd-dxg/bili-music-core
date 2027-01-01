use bili_music_core::bilibili::watch_url;

use crate::ui::state::AppState;

impl AppState {
    /// 搜索结果里打开原视频：直接使用当前卡片携带的分 P 序号。
    pub(crate) fn song_video_url(&self, song_id: i64) -> Option<String> {
        let song = self.songs.iter().find(|song| song.id == song_id)?;
        watch_url(&song.bvid, song.page)
    }

    /// 搜索结果里打开原视频：BV 号 + 分 P 序号（合集首行不带分 P）。
    pub(crate) fn search_video_url(&self, key: &str) -> Option<String> {
        let dialog = self.search_dialog.as_ref()?;
        let candidate = dialog
            .results
            .iter()
            .find(|candidate| candidate.card.key() == key)?;
        watch_url(&candidate.card.bvid, candidate.card.page_number)
    }
}
