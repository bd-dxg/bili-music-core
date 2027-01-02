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
    /// 正在试听（或试听结束后停留）的临时歌曲：不属于队列，不进音乐库。
    pub preview: Option<PlaybackItem>,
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
    /// 试听一首不在队列里的歌：打断当前播放，结束后停留在试听歌曲；队列编辑不影响试听，
    /// 其他播放命令会结束试听。
    Preview { item: PlaybackItem },
    /// 停止试听并回到队列当前歌曲的停止状态。
    StopPreview,
    SetVolume(f32),
    SetMode(PlayMode),
    Stop,
    Shutdown,
}
