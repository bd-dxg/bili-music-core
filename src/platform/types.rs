#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaButton {
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformEvent {
    MediaButton(MediaButton),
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
    },
    Progress {
        position_secs: f64,
        duration_secs: f64,
    },
    Shutdown,
}
