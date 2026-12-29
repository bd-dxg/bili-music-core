use crate::queue::PlayMode;

/// 播放队列中的一首歌曲：只保存 SQLite 元数据，不保存任何播放 URL。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackItem {
    pub song_id: i64,
    pub bvid: String,
    pub cid: i64,
    pub title: String,
    pub artist: String,
    pub duration: i64,
    pub favorite: bool,
    pub accent: i32,
    pub cover: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Playing,
    Paused,
    Error,
}

impl PlaybackStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Playing | Self::Paused)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueueSnapshot {
    pub items: Vec<PlaybackItem>,
    pub current_index: Option<usize>,
    pub status: PlaybackStatus,
    pub mode: PlayMode,
    pub volume: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackEvent {
    Queue(QueueSnapshot),
    State(PlaybackStatus),
    Progress {
        position_secs: f64,
        duration_secs: f64,
    },
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackCommand {
    PlayQueue {
        items: Vec<PlaybackItem>,
        start_index: usize,
    },
    PlayIndex(usize),
    Play,
    Pause,
    TogglePlay,
    Next,
    Previous,
    Seek {
        secs: f64,
    },
    /// 系统休眠恢复：丢弃旧音频引擎，重建后从指定位置继续播放当前队列项。
    RecoverAfterSuspend {
        position_secs: f64,
    },
    /// 用给定队列从指定歌曲与位置开始播放（启动恢复上次会话后点击播放）。
    PlayQueueAt {
        items: Vec<PlaybackItem>,
        start_index: usize,
        position_secs: f64,
    },
    /// 追加到队列末尾（不自动开始播放）。
    QueueEnqueue {
        items: Vec<PlaybackItem>,
    },
    /// 插入到当前曲目之后，作为下一首待播放（不自动切歌）。
    QueueInsertNext {
        items: Vec<PlaybackItem>,
    },
    /// 移除队列中指定下标的曲目；移除当前项时切到下一首或停止。
    QueueRemove {
        index: usize,
    },
    /// 调整队列顺序：把 `from` 移到 `to`。
    QueueMove {
        from: usize,
        to: usize,
    },
    /// 清空队列并停止播放。
    QueueClear,
    SetVolume(f32),
    SetMode(PlayMode),
    Stop,
    Shutdown,
}
