mod render;
mod stream;

pub use stream::OutputInfo;

use crate::audio_core::buffer::PcmRing;
use crate::audio_core::shared::{EngineShared, PlaybackError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use stream::open_stream;

/// 输出流守卫：持有 CPAL 流并负责在设备切换后按新默认设备重建。
pub struct AudioOutput {
    stream: Mutex<cpal::Stream>,
    /// 音频回调报错时置位，由引擎轮询触发按新默认设备重建输出流。
    rebuild_pending: Arc<AtomicBool>,
    shared: Arc<EngineShared>,
    pub info: OutputInfo,
}

impl AudioOutput {
    /// 打开默认输出设备并创建流，返回输出句柄与有界 PCM 环形缓冲（约 2 秒，最大 2MB）。
    pub fn open(shared: Arc<EngineShared>) -> Result<(Self, Arc<PcmRing>), PlaybackError> {
        let rebuild_pending = Arc::new(AtomicBool::new(false));
        let opened = open_stream(Arc::clone(&shared), &rebuild_pending)?;
        Ok((
            Self {
                stream: Mutex::new(opened.stream),
                rebuild_pending,
                shared,
                info: opened.info,
            },
            opened.ring,
        ))
    }

    /// 音频回调报错后按当前默认输出设备重建流；重建失败返回错误并保留重建标记，
    /// 由调用方下次轮询重试（如蓝牙音响尚未就绪）。环形缓冲与播放位置保持不变。
    pub fn rebuild(&self) -> Result<u32, PlaybackError> {
        self.rebuild_with(|shared, pending| open_stream(shared.clone(), pending))
    }

    /// 重建实现，可注入打开流的函数以便测试失败分支。
    fn rebuild_with(
        &self,
        open: impl FnOnce(
            &Arc<EngineShared>,
            &Arc<AtomicBool>,
        ) -> Result<stream::OpenedStream, PlaybackError>,
    ) -> Result<u32, PlaybackError> {
        debug_assert!(self.needs_rebuild(), "未失效时不应重建输出流");
        self.rebuild_pending.store(false, Ordering::SeqCst);
        let opened = match open(&self.shared, &self.rebuild_pending) {
            Ok(opened) => opened,
            Err(err) => {
                // 重建失败不丢弃重试机会：置回标记，让引擎下一次轮询继续尝试。
                self.rebuild_pending.store(true, Ordering::SeqCst);
                return Err(err);
            }
        };
        let mut slot = self
            .stream
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // 先替换再释放旧流：旧流失效后不应再被回调，Drop 不会阻塞音频路径。
        *slot = opened.stream;
        eprintln!(
            "[bili-music] 已切换到输出设备 {}（{}Hz {} 声道）",
            opened.info.device_desc, opened.info.sample_rate, opened.info.channels
        );
        Ok(opened.info.sample_rate)
    }

    /// 回调是否报告过流失效（需要重建）。
    pub fn needs_rebuild(&self) -> bool {
        self.rebuild_pending.load(Ordering::SeqCst)
    }

    /// 当前输出采样率（重建后可能变化，解码器据此重采样）。
    pub fn sample_rate(&self) -> u32 {
        self.info.sample_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<EngineShared> {
        Arc::new(EngineShared::new())
    }

    #[test]
    fn failed_rebuild_keeps_pending_flag_for_next_retry() {
        let pending = Arc::new(AtomicBool::new(true));
        let output = AudioOutput {
            stream: Mutex::new(fake_stream()),
            rebuild_pending: Arc::clone(&pending),
            shared: shared(),
            info: fake_info(),
        };
        let result = output.rebuild_with(|_, _| Err(PlaybackError::Device("蓝牙未就绪".into())));
        assert!(matches!(result, Err(PlaybackError::Device(_))));
        // 关键不变量：重建失败后标记必须重新置位，否则引擎不会再次重试。
        assert!(output.needs_rebuild());
    }

    /// 测试用最小输出设备：默认设备总是存在，用于构造真实 cpal 流。
    fn fake_stream() -> cpal::Stream {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .expect("测试需要可用的输出设备");
        let config = device
            .default_output_config()
            .expect("需要默认输出配置")
            .config();
        let stream = device
            .build_output_stream(config, |_: &mut [f32], _| {}, |_: cpal::Error| {}, None)
            .expect("构造测试流失败");
        let _ = stream.play();
        stream
    }

    fn fake_info() -> OutputInfo {
        OutputInfo {
            device_desc: "测试设备".into(),
            sample_rate: 48_000,
            channels: 2,
            sample_format: "F32".into(),
        }
    }
}
