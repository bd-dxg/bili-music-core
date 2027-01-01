use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
    Error,
}

impl PlaybackState {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Playing,
            2 => Self::Paused,
            3 => Self::Error,
            _ => Self::Stopped,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Stopped => STATE_STOPPED,
            Self::Playing => STATE_PLAYING,
            Self::Paused => STATE_PAUSED,
            Self::Error => STATE_ERROR,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackError {
    Source(String),
    Network(String),
    Http(u16),
    Unsupported(String),
    Decode(String),
    Device(String),
}

impl std::fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(msg) => write!(f, "音源解析失败: {msg}"),
            Self::Network(msg) => write!(f, "网络流错误: {msg}"),
            Self::Http(status) => write!(f, "音频请求返回 HTTP {status}"),
            Self::Unsupported(msg) => write!(f, "音频格式不受支持: {msg}"),
            Self::Decode(msg) => write!(f, "音频解码失败: {msg}"),
            Self::Device(msg) => write!(f, "音频设备异常: {msg}"),
        }
    }
}

pub const STATE_STOPPED: u8 = 0;
pub const STATE_PLAYING: u8 = 1;
pub const STATE_PAUSED: u8 = 2;
pub const STATE_ERROR: u8 = 3;

/// 音频引擎跨线程共享状态：音频回调只访问原子量，不获取互斥锁。
pub struct EngineShared {
    state: AtomicU8,
    cancel: AtomicBool,
    device_failed: AtomicBool,
    generation: AtomicU64,
    command_epoch: AtomicU64,
    start_frame: AtomicU64,
    volume: AtomicU32,
    callback_counter: AtomicU64,
    completed: AtomicU64,
    error: Mutex<Option<PlaybackError>>,
    // 统计量（Relaxed 即可，用于测试/诊断）
    pub bytes_received: AtomicU64,
    pub chunks_received: AtomicU64,
    pub packets_decoded: AtomicU64,
    pub frames_decoded: AtomicU64,
    pub frames_emitted: AtomicU64,
    pub decode_errors: AtomicU64,
    pub network_retries: AtomicU64,
    pub url_refreshes: AtomicU64,
}

impl Default for EngineShared {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineShared {
    pub fn new() -> Self {
        Self {
            state: AtomicU8::new(STATE_STOPPED),
            cancel: AtomicBool::new(false),
            device_failed: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            command_epoch: AtomicU64::new(0),
            start_frame: AtomicU64::new(0),
            volume: AtomicU32::new(1.0f32.to_bits()),
            callback_counter: AtomicU64::new(0),
            completed: AtomicU64::new(0),
            error: Mutex::new(None),
            bytes_received: AtomicU64::new(0),
            chunks_received: AtomicU64::new(0),
            packets_decoded: AtomicU64::new(0),
            frames_decoded: AtomicU64::new(0),
            frames_emitted: AtomicU64::new(0),
            decode_errors: AtomicU64::new(0),
            network_retries: AtomicU64::new(0),
            url_refreshes: AtomicU64::new(0),
        }
    }

    pub fn state(&self) -> PlaybackState {
        PlaybackState::from_u8(self.state.load(Ordering::SeqCst))
    }

    pub fn raw_state(&self) -> u8 {
        self.state.load(Ordering::SeqCst)
    }

    pub fn set_state(&self, state: PlaybackState) {
        self.state.store(state.as_u8(), Ordering::SeqCst);
    }

    pub fn compare_exchange_state(&self, from: PlaybackState, to: PlaybackState) -> bool {
        self.state
            .compare_exchange(from.as_u8(), to.as_u8(), Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// 递增控制命令序号；控制线程用它跳过快切/停止后已过期的 Play 命令。
    pub fn next_command_epoch(&self) -> u64 {
        self.command_epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn command_epoch(&self) -> u64 {
        self.command_epoch.load(Ordering::SeqCst)
    }

    /// 当前会话的起始帧偏移（Seek 定位时由引擎设置）。
    pub fn set_start_frame(&self, frame: u64) {
        self.start_frame.store(frame, Ordering::SeqCst);
    }

    pub fn start_frame(&self) -> u64 {
        self.start_frame.load(Ordering::SeqCst)
    }

    /// 输出音量（0.0..=1.0）；非有限值忽略，保持上一次有效值。
    pub fn set_volume(&self, volume: f32) {
        if volume.is_finite() {
            self.volume
                .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    /// 开始新会话：清除取消与错误标记、重置会话统计，最后递增 generation，
    /// 保证外部观察到新 generation 时会话计数器已经清零。
    pub fn begin_session(&self) -> u64 {
        self.cancel.store(false, Ordering::SeqCst);
        self.start_frame.store(0, Ordering::SeqCst);
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.completed.store(0, Ordering::SeqCst);
        self.bytes_received.store(0, Ordering::Relaxed);
        self.chunks_received.store(0, Ordering::Relaxed);
        self.packets_decoded.store(0, Ordering::Relaxed);
        self.frames_decoded.store(0, Ordering::Relaxed);
        self.frames_emitted.store(0, Ordering::Relaxed);
        self.decode_errors.store(0, Ordering::Relaxed);
        self.network_retries.store(0, Ordering::Relaxed);
        self.url_refreshes.store(0, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 设备错误不可通过下一首自动恢复，必须由调用方重新创建 AudioEngine。
    pub fn mark_device_failed(&self, generation: u64, message: String) {
        self.device_failed.store(true, Ordering::SeqCst);
        self.fail(generation, PlaybackError::Device(message));
    }

    pub fn device_failed(&self) -> bool {
        self.device_failed.load(Ordering::SeqCst)
    }

    /// 输出流重建成功后清除设备失败标记，允许后续播放继续使用该引擎。
    pub fn clear_device_failed(&self) {
        self.device_failed.store(false, Ordering::SeqCst);
    }

    /// 记录错误并使会话进入 Error 状态；旧 generation 的错误会被忽略。
    pub fn fail(&self, generation: u64, error: PlaybackError) {
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let mut slot = self.error.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(error);
        }
        self.state.store(STATE_ERROR, Ordering::SeqCst);
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn has_error_for(&self, generation: u64) -> bool {
        if self.generation.load(Ordering::SeqCst) != generation {
            return false;
        }
        self.error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    pub fn last_error(&self) -> Option<PlaybackError> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn callback_tick(&self) {
        self.callback_counter.fetch_add(1, Ordering::SeqCst);
    }

    pub fn callback_counter(&self) -> u64 {
        self.callback_counter.load(Ordering::SeqCst)
    }

    pub fn increment_completed(&self) {
        self.completed.fetch_add(1, Ordering::SeqCst);
    }

    pub fn completed(&self) -> u64 {
        self.completed.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_session_resets_session_scoped_state() {
        let shared = EngineShared::new();
        let first = shared.begin_session();
        shared.increment_completed();
        shared.cancel();
        shared.fail(first, PlaybackError::Source("boom".into()));
        let second = shared.begin_session();
        assert!(second > first);
        assert_eq!(shared.completed(), 0);
        assert!(!shared.is_cancelled());
        assert_eq!(shared.last_error(), None);
        assert_eq!(shared.command_epoch(), 0);
    }
}
