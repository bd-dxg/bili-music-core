use std::collections::HashMap;

use bili_music_core::music::models::Song;
use bili_music_core::music::ordering::ordered_ids;
use bili_music_core::music::{
    MusicError, MusicService, PageRequest, SETTING_FAVORITES_ORDER, SETTING_LIBRARY_ORDER,
    SongSort,
};

use crate::ui::cache::cache_statuses;
use crate::ui::error::music_error;
use crate::ui::model::{OrderView, PAGE_SIZE, ViewData, WorkerEvent};
use crate::ui::service_query::{all_favorites, favorite_ids, ui_song};

const ORDER_PAGE_LIMIT: u32 = 1000;

/// 可重排序视图的持久化设置键。
impl OrderView {
    pub(crate) fn setting_key(self) -> &'static str {
        match self {
            Self::Library => SETTING_LIBRARY_ORDER,
            Self::Favorites => SETTING_FAVORITES_ORDER,
        }
    }
}

/// 按默认顺序（添加时间倒序）分页读取整个音乐库。
pub(crate) fn all_library_songs(service: &MusicService) -> Result<Vec<Song>, MusicError> {
    let mut result = Vec::new();
    let mut offset = 0u32;
    loop {
        let page = service.library().list_songs(
            None,
            SongSort::CreatedAtDesc,
            PageRequest::new(ORDER_PAGE_LIMIT, offset),
        )?;
        let got = page.items.len() as u32;
        let total = page.total;
        result.extend(page.items);
        offset = offset.saturating_add(got);
        if got == 0 || u64::from(offset) >= total {
            break;
        }
    }
    Ok(result)
}

fn default_ordered_songs(
    service: &MusicService,
    view: OrderView,
) -> Result<Vec<Song>, MusicError> {
    match view {
        OrderView::Library => all_library_songs(service),
        OrderView::Favorites => all_favorites(service),
    }
}

/// 按保存的自定义顺序重排歌曲；未出现在自定义顺序中的新增歌曲按默认顺序排在最前。
pub(crate) fn apply_custom_order(songs: Vec<Song>, custom: &[i64]) -> Vec<Song> {
    let default_ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let order = ordered_ids(&default_ids, Some(custom));
    let mut by_id: HashMap<i64, Song> = songs.into_iter().map(|song| (song.id, song)).collect();
    order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

fn page_slice(songs: Vec<Song>, offset: u32, limit: u32) -> Vec<Song> {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    songs
        .into_iter()
        .skip(start)
        .take(limit as usize)
        .collect()
}

/// 已启用自定义顺序的列表视图：按持久化顺序分页并补齐收藏/缓存状态。
/// `all_favorite` 为真时（「我喜欢的」视图）所有歌曲直接标记为已收藏，无需再查收藏集合。
pub(crate) fn custom_ordered_view(
    service: &MusicService,
    songs: Vec<Song>,
    custom: &[i64],
    offset: u32,
    all_favorite: bool,
) -> Result<ViewData, MusicError> {
    let ordered = apply_custom_order(songs, custom);
    let total = ordered.len() as u64;
    let page = page_slice(ordered, offset, PAGE_SIZE);
    let favorites = if all_favorite {
        None
    } else {
        Some(favorite_ids(service)?)
    };
    let statuses = cache_statuses(service, &page);
    let items = page
        .iter()
        .map(|song| {
            let favorite = favorites
                .as_ref()
                .map(|set| set.contains(&song.id))
                .unwrap_or(true);
            ui_song(
                song,
                favorite,
                statuses.get(&(song.bvid.clone(), song.cid)).copied(),
            )
        })
        .collect();
    Ok(ViewData {
        items,
        total,
        playlist: None,
    })
}

pub(crate) fn move_view_song(
    service: &MusicService,
    view: OrderView,
    from: usize,
    to: usize,
) -> Result<(), MusicError> {
    if from == to {
        return Ok(());
    }
    let songs = default_ordered_songs(service, view)?;
    let default_ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let custom = service.preferences().load_custom_order(view.setting_key())?;
    let mut ids = ordered_ids(&default_ids, custom.as_deref());
    if from >= ids.len() || to >= ids.len() {
        return Err(MusicError::InvalidInput("歌曲顺序位置越界".to_string()));
    }
    let moved = ids.remove(from);
    ids.insert(to, moved);
    service
        .preferences()
        .save_custom_order(view.setting_key(), &ids)
}

pub(crate) fn handle_move_order(
    service: &MusicService,
    view: OrderView,
    from: usize,
    to: usize,
) -> WorkerEvent {
    let result =
        move_view_song(service, view, from, to).map_err(|err| music_error(err, "调整歌曲顺序"));
    WorkerEvent::ViewOrderMoved { view, result }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_support::add_song;

    fn ids(songs: &[Song]) -> Vec<i64> {
        songs.iter().map(|song| song.id).collect()
    }

    #[test]
    fn move_view_song_same_index_is_noop_and_out_of_bounds_keeps_setting() {
        let service = MusicService::in_memory().unwrap();
        for (index, title) in ["甲", "乙", "丙"].into_iter().enumerate() {
            add_song(
                &service,
                &format!("BVso000000{index}"),
                title,
                "作者",
                100,
            );
        }
        assert_eq!(OrderView::Library.setting_key(), SETTING_LIBRARY_ORDER);
        assert_eq!(OrderView::Favorites.setting_key(), SETTING_FAVORITES_ORDER);
        assert!(move_view_song(&service, OrderView::Library, 1, 1).is_ok());
        assert_eq!(
            service
                .preferences()
                .load_custom_order(SETTING_LIBRARY_ORDER)
                .unwrap(),
            None
        );
        assert!(move_view_song(&service, OrderView::Library, 0, 99).is_err());
        assert_eq!(
            service
                .preferences()
                .load_custom_order(SETTING_LIBRARY_ORDER)
                .unwrap(),
            None
        );
    }

    #[test]
    fn custom_ordered_view_paginates_with_new_song_first() {
        let service = MusicService::in_memory().unwrap();
        for (index, title) in ["甲", "乙", "丙"].into_iter().enumerate() {
            add_song(
                &service,
                &format!("BVsp000000{index}"),
                title,
                "作者",
                100,
            );
        }
        let default = ids(&all_library_songs(&service).unwrap());
        let (a, b, c) = (default[0], default[1], default[2]);

        move_view_song(&service, OrderView::Library, 0, 2).unwrap();
        let saved = service
            .preferences()
            .load_custom_order(SETTING_LIBRARY_ORDER)
            .unwrap()
            .unwrap();
        assert_eq!(saved, vec![b, c, a]);

        let new_id = add_song(&service, "BVsp0000099", "丁", "作者", 100);
        let songs = all_library_songs(&service).unwrap();
        let first = custom_ordered_view(&service, songs.clone(), &saved, 0, false).unwrap();
        assert_eq!(
            first.items.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![new_id, b, c, a]
        );
        assert_eq!(first.total, 4);
        let second = custom_ordered_view(&service, songs, &saved, 2, false).unwrap();
        assert_eq!(second.items.iter().map(|item| item.id).collect::<Vec<_>>(), vec![c, a]);
        assert_eq!(second.total, 4);
    }
}
