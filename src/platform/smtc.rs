use std::sync::Arc;

use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, factory};

use super::types::{MediaButton, PlatformCommand, PlatformEvent, PlatformPlaybackState};

pub(super) fn init(
    hwnd: HWND,
    on_event: Arc<dyn Fn(PlatformEvent) + Send + Sync>,
) -> Result<SystemMediaTransportControls, String> {
    let interop: ISystemMediaTransportControlsInterop =
        factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()
            .map_err(|err| format!("获取 SMTC 工厂失败: {err}"))?;
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd) }
        .map_err(|err| format!("获取 SMTC 实例失败: {err}"))?;
    setup_controls(&controls).map_err(|err| format!("配置 SMTC 失败: {err}"))?;

    let handler = TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_sender, args| {
        let args = args.ok()?;
        let button = args.Button()?;
        let media = if button == SystemMediaTransportControlsButton::Play {
            Some(MediaButton::Play)
        } else if button == SystemMediaTransportControlsButton::Pause {
            Some(MediaButton::Pause)
        } else if button == SystemMediaTransportControlsButton::Next {
            Some(MediaButton::Next)
        } else if button == SystemMediaTransportControlsButton::Previous {
            Some(MediaButton::Previous)
        } else {
            None
        };
        if let Some(button) = media {
            on_event(PlatformEvent::MediaButton(button));
        }
        Ok(())
    });
    controls
        .ButtonPressed(&handler)
        .map_err(|err| format!("注册 SMTC 按钮事件失败: {err}"))?;
    Ok(controls)
}

fn setup_controls(controls: &SystemMediaTransportControls) -> windows::core::Result<()> {
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetIsStopEnabled(false)
}

pub(super) fn apply(controls: Option<&SystemMediaTransportControls>, command: &PlatformCommand) {
    let Some(controls) = controls else {
        return;
    };
    let result = match command {
        PlatformCommand::NowPlaying {
            title,
            artist,
            state,
        } => update_now_playing(controls, title, artist, *state),
        PlatformCommand::Progress {
            position_secs,
            duration_secs,
        } => update_timeline(controls, *position_secs, *duration_secs),
        PlatformCommand::Shutdown => Ok(()),
    };
    if let Err(err) = result {
        eprintln!("[bili-music] 更新系统媒体控制失败: {err}");
    }
}

fn update_now_playing(
    controls: &SystemMediaTransportControls,
    title: &str,
    artist: &str,
    state: PlatformPlaybackState,
) -> windows::core::Result<()> {
    let status = match state {
        PlatformPlaybackState::Playing => MediaPlaybackStatus::Playing,
        PlatformPlaybackState::Paused => MediaPlaybackStatus::Paused,
        PlatformPlaybackState::Stopped => MediaPlaybackStatus::Stopped,
    };
    controls.SetPlaybackStatus(status)?;
    let updater = controls.DisplayUpdater()?;
    updater.SetType(MediaPlaybackType::Music)?;
    let properties = updater.MusicProperties()?;
    properties.SetTitle(&HSTRING::from(title))?;
    properties.SetArtist(&HSTRING::from(artist))?;
    updater.Update()
}

fn update_timeline(
    controls: &SystemMediaTransportControls,
    position_secs: f64,
    duration_secs: f64,
) -> windows::core::Result<()> {
    let duration_secs = if duration_secs.is_finite() {
        duration_secs.max(0.0)
    } else {
        0.0
    };
    let position_secs = if position_secs.is_finite() {
        position_secs.clamp(0.0, duration_secs)
    } else {
        0.0
    };
    let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
    let zero = TimeSpan { Duration: 0 };
    let end = TimeSpan {
        Duration: (duration_secs * 10_000_000.0).round() as i64,
    };
    let position = TimeSpan {
        Duration: (position_secs * 10_000_000.0).round() as i64,
    };
    timeline.SetStartTime(zero)?;
    timeline.SetMinSeekTime(zero)?;
    timeline.SetMaxSeekTime(end)?;
    timeline.SetEndTime(end)?;
    timeline.SetPosition(position)?;
    controls.UpdateTimelineProperties(&timeline)
}
