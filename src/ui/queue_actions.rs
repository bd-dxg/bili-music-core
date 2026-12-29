use bili_music_core::playback::{PlaybackCommand, PlaybackItem};

use crate::ui::model::{ConfirmAction, ConfirmDialogState, UiSong};
use crate::ui::state::AppState;

pub(crate) fn item_from_song(song: &UiSong) -> PlaybackItem {
    PlaybackItem {
        song_id: song.id,
        bvid: song.bvid.clone(),
        cid: song.cid,
        title: song.title.clone(),
        artist: song.artist.clone(),
        duration: song.duration,
        favorite: song.favorite,
        accent: song.accent,
        cover: song.cover.clone(),
    }
}

impl AppState {
    /// 按歌曲 id 构造播放队列项：优先复用队列中的元数据，其次从当前视图/当前歌曲取。
    pub(crate) fn playback_item_for(&self, song_id: i64) -> Option<PlaybackItem> {
        if let Some(item) = self
            .playback_queue
            .iter()
            .find(|item| item.song_id == song_id)
        {
            return Some(item.clone());
        }
        let song = self
            .songs
            .iter()
            .find(|song| song.id == song_id)
            .or_else(|| {
                self.current_song
                    .as_ref()
                    .filter(|song| song.id == song_id)
            })?;
        Some(item_from_song(song))
    }

    pub(crate) fn remove_queue_item_command(&mut self, index: usize) -> Option<PlaybackCommand> {
        if index >= self.playback_queue.len() {
            return None;
        }
        Some(PlaybackCommand::QueueRemove { index })
    }

    pub(crate) fn move_queue_item_command(
        &mut self,
        from: usize,
        to: usize,
    ) -> Option<PlaybackCommand> {
        if from >= self.playback_queue.len() || to >= self.playback_queue.len() || from == to {
            return None;
        }
        Some(PlaybackCommand::QueueMove { from, to })
    }

    pub(crate) fn request_clear_queue(&mut self) {
        if self.blocked_by_fatal() || self.playback_queue.is_empty() {
            return;
        }
        self.confirm_dialog = Some(ConfirmDialogState {
            action: ConfirmAction::ClearQueue,
            title: "清空播放队列".to_string(),
            message: "确定要清空播放队列吗？当前播放也会停止。".to_string(),
            confirm_label: "清空队列".to_string(),
        });
    }

    pub(crate) fn enqueue_from_actions(&mut self) -> Option<PlaybackCommand> {
        let actions = self.song_actions.take()?;
        let item = self.playback_item_for(actions.song_id)?;
        Some(PlaybackCommand::QueueEnqueue { items: vec![item] })
    }

    pub(crate) fn play_next_from_actions(&mut self) -> Option<PlaybackCommand> {
        let actions = self.song_actions.take()?;
        let item = self.playback_item_for(actions.song_id)?;
        Some(PlaybackCommand::QueueInsertNext {
            items: vec![item],
        })
    }
}
