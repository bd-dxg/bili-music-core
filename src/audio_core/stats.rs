// Phase 1 音频引擎统计快照（供测试/诊断与播放进度使用）。
#[derive(Clone, Debug)]
pub struct EngineStats {
    pub state: crate::audio_core::PlaybackState,
    pub generation: u64,
    pub ring_capacity_frames: usize,
    pub buffered_frames: usize,
    pub frames_written: u64,
    pub frames_read: u64,
    /// 当前会话已播放帧数（含 Seek 起始偏移）。
    pub position_frames: u64,
    pub underrun_frames: u64,
    pub bytes_received: u64,
    pub chunks_received: u64,
    pub packets_decoded: u64,
    pub frames_decoded: u64,
    pub frames_emitted: u64,
    pub decode_errors: u64,
    pub network_retries: u64,
    pub url_refreshes: u64,
    pub completed: u64,
}
