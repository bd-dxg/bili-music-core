#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaButton {
    Play,
    Pause,
    Next,
    Previous,
}

/// 全局快捷键：应用隐藏/托盘/未聚焦时由平台线程触发。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalHotKey {
    PlayPause,
    Previous,
    Next,
    ToggleWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformEvent {
    MediaButton(MediaButton),
    GlobalHotKey(GlobalHotKey),
    Suspend,
    Resume,
    ThemeChanged(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformPlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PlatformCommand {
    NowPlaying {
        title: String,
        artist: String,
        state: PlatformPlaybackState,
        cover: Option<std::path::PathBuf>,
    },
    Progress {
        position_secs: f64,
        duration_secs: f64,
    },
    Shutdown,
}
