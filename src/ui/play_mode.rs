#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayMode {
    Sequential,
    RepeatOne,
    RepeatAll,
    Shuffle,
}

impl PlayMode {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Sequential => Self::RepeatOne,
            Self::RepeatOne => Self::RepeatAll,
            Self::RepeatAll => Self::Shuffle,
            Self::Shuffle => Self::Sequential,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sequential => "顺序播放",
            Self::RepeatOne => "单曲循环",
            Self::RepeatAll => "列表循环",
            Self::Shuffle => "随机播放",
        }
    }

    pub(crate) fn to_audio(self) -> bili_music_core::queue::PlayMode {
        match self {
            Self::Sequential => bili_music_core::queue::PlayMode::Sequential,
            Self::RepeatOne => bili_music_core::queue::PlayMode::RepeatOne,
            Self::RepeatAll => bili_music_core::queue::PlayMode::RepeatAll,
            Self::Shuffle => bili_music_core::queue::PlayMode::Shuffle,
        }
    }

    pub(crate) fn from_audio(mode: bili_music_core::queue::PlayMode) -> Self {
        match mode {
            bili_music_core::queue::PlayMode::Sequential => Self::Sequential,
            bili_music_core::queue::PlayMode::RepeatOne => Self::RepeatOne,
            bili_music_core::queue::PlayMode::RepeatAll => Self::RepeatAll,
            bili_music_core::queue::PlayMode::Shuffle => Self::Shuffle,
        }
    }
}
