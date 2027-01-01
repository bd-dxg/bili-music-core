use crate::audio_core::buffer::PcmRing;
use crate::audio_core::decoder::run_decoder;
use crate::audio_core::net::stream_audio;
use crate::audio_core::output::{AudioOutput, OutputInfo};
use crate::audio_core::shared::{EngineShared, PlaybackError, PlaybackState};
use crate::audio_core::source::TrackSource;
use crate::audio_core::stats::EngineStats;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

enum Command {
    Play {
        source: Arc<dyn TrackSource>,
        epoch: u64,
        start_frame: u64,
    },
    Stop,
    Shutdown,
}

/// 流式音频引擎：网络下载（Tokio）、解码（独立线程）、CPAL 输出（实时回调）三者隔离。
/// 所有控制方法非阻塞；音频回调只访问原子量与有界环形缓冲。
pub struct AudioEngine {
    cmd_tx: Sender<Command>,
    controller: Option<std::thread::JoinHandle<()>>,
    shared: Arc<EngineShared>,
    ring: Arc<PcmRing>,
    _output: AudioOutput,
    info: OutputInfo,
}

impl AudioEngine {
    pub fn new() -> Result<Self, PlaybackError> {
        let shared = Arc::new(EngineShared::new());
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(8))
            .build()
            .map_err(|e| PlaybackError::Network(e.without_url().to_string()))?;
        let (output, ring) = AudioOutput::open(shared.clone())?;
        let info = output.info.clone();
        let out_rate = info.sample_rate;
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();

        let shared_for_thread = shared.clone();
        let ring_for_thread = ring.clone();
        let controller = std::thread::Builder::new()
            .name("audio-control".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .thread_name("audio-net")
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let generation = shared_for_thread.generation();
                        shared_for_thread.fail(
                            generation,
                            PlaybackError::Network(format!("创建异步运行时失败: {err}")),
                        );
                        return;
                    }
                };
                controller_loop(
                    cmd_rx,
                    runtime,
                    client,
                    shared_for_thread,
                    ring_for_thread,
                    out_rate,
                );
            })
            .map_err(|e| PlaybackError::Device(format!("创建控制线程失败: {e}")))?;

        Ok(Self {
            cmd_tx,
            controller: Some(controller),
            shared,
            ring,
            _output: output,
            info,
        })
    }

    pub fn play(&self, source: Arc<dyn TrackSource>) {
        self.play_from(source, 0);
    }

    /// 从指定输出帧开始播放（Seek 实现：重新拉流并跳读起始帧）。
    pub fn play_from(&self, source: Arc<dyn TrackSource>, start_frame: u64) {
        if self.shared.device_failed() {
            let generation = self.shared.generation();
            self.shared.fail(
                generation,
                PlaybackError::Device("音频输出设备已失效，请重新初始化音频引擎".into()),
            );
            return;
        }
        let epoch = self.shared.next_command_epoch();
        let _ = self.cmd_tx.send(Command::Play {
            source,
            epoch,
            start_frame,
        });
    }

    pub fn pause(&self) {
        let _ = self
            .shared
            .compare_exchange_state(PlaybackState::Playing, PlaybackState::Paused);
    }

    pub fn resume(&self) {
        let _ = self
            .shared
            .compare_exchange_state(PlaybackState::Paused, PlaybackState::Playing);
    }

    pub fn stop(&self) {
        self.shared.set_state(PlaybackState::Stopped);
        self.shared.cancel();
        self.shared.next_command_epoch();
        let _ = self.cmd_tx.send(Command::Stop);
    }

    pub fn state(&self) -> PlaybackState {
        self.shared.state()
    }

    pub fn last_error(&self) -> Option<PlaybackError> {
        self.shared.last_error()
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared.set_volume(volume);
    }

    pub fn volume(&self) -> f32 {
        self.shared.volume()
    }

    pub fn device_failed(&self) -> bool {
        self.shared.device_failed()
    }

    /// 音频输出流失效（默认设备切换/被移除）后是否需要重建输出流。
    pub fn needs_output_rebuild(&self) -> bool {
        self._output.needs_rebuild()
    }

    /// 按当前默认输出设备重建输出流；成功后返回新的输出采样率，环形缓冲与位置保持不变。
    /// 失败时返回错误且保留重建标记，供调用方定时重试。
    pub fn rebuild_output(&self) -> Result<u32, PlaybackError> {
        let rate = self._output.rebuild()?;
        self.shared.clear_device_failed();
        Ok(rate)
    }

    pub fn output_info(&self) -> &OutputInfo {
        &self.info
    }

    pub fn stats(&self) -> EngineStats {
        EngineStats {
            state: self.shared.state(),
            generation: self.shared.generation(),
            ring_capacity_frames: self.ring.capacity_frames(),
            buffered_frames: self.ring.buffered_frames(),
            frames_written: self.ring.frames_written(),
            frames_read: self.ring.frames_read(),
            position_frames: self.shared.start_frame() + self.ring.frames_read(),
            underrun_frames: self.ring.underrun_frames(),
            bytes_received: self
                .shared
                .bytes_received
                .load(std::sync::atomic::Ordering::Relaxed),
            chunks_received: self
                .shared
                .chunks_received
                .load(std::sync::atomic::Ordering::Relaxed),
            packets_decoded: self
                .shared
                .packets_decoded
                .load(std::sync::atomic::Ordering::Relaxed),
            frames_decoded: self
                .shared
                .frames_decoded
                .load(std::sync::atomic::Ordering::Relaxed),
            frames_emitted: self
                .shared
                .frames_emitted
                .load(std::sync::atomic::Ordering::Relaxed),
            decode_errors: self
                .shared
                .decode_errors
                .load(std::sync::atomic::Ordering::Relaxed),
            network_retries: self
                .shared
                .network_retries
                .load(std::sync::atomic::Ordering::Relaxed),
            url_refreshes: self
                .shared
                .url_refreshes
                .load(std::sync::atomic::Ordering::Relaxed),
            completed: self.shared.completed(),
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.cancel();
        self.shared.next_command_epoch();
        let _ = self.cmd_tx.send(Command::Shutdown);
        if let Some(handle) = self.controller.take() {
            let _ = handle.join();
        }
    }
}

fn wait_callback_after_stop(shared: &EngineShared) {
    let before = shared.callback_counter();
    let deadline = Instant::now() + Duration::from_millis(120);
    while shared.callback_counter() == before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn stop_current(
    net: &mut Option<tokio::task::JoinHandle<()>>,
    decoder: &mut Option<std::thread::JoinHandle<()>>,
    shared: &Arc<EngineShared>,
    ring: &Arc<PcmRing>,
) {
    shared.cancel();
    if let Some(handle) = net.take() {
        handle.abort();
    }
    if let Some(handle) = decoder.take() {
        let _ = handle.join();
    }
    shared.set_state(PlaybackState::Stopped);
    // 等待音频回调观察到 Stopped 后再重置环形缓冲，保证无并发读写。
    wait_callback_after_stop(shared);
    ring.reset();
}

fn controller_loop(
    cmd_rx: mpsc::Receiver<Command>,
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    shared: Arc<EngineShared>,
    ring: Arc<PcmRing>,
    out_rate: u32,
) {
    let mut net_handle: Option<tokio::task::JoinHandle<()>> = None;
    let mut decoder_handle: Option<std::thread::JoinHandle<()>> = None;

    while let Ok(command) = cmd_rx.recv() {
        match command {
            Command::Play {
                source,
                epoch,
                start_frame,
            } => {
                if shared.command_epoch() != epoch {
                    continue;
                }
                stop_current(&mut net_handle, &mut decoder_handle, &shared, &ring);
                if shared.command_epoch() != epoch {
                    continue;
                }
                let generation = shared.begin_session();
                shared.set_start_frame(start_frame);
                shared.set_state(PlaybackState::Playing);
                let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
                let task_source = source;
                let task_shared = shared.clone();
                let task_client = client.clone();
                net_handle = Some(runtime.spawn(async move {
                    stream_audio(task_client, task_source, tx, task_shared, generation).await;
                }));
                let dec_ring = ring.clone();
                let dec_shared = shared.clone();
                match std::thread::Builder::new()
                    .name("audio-decode".into())
                    .spawn(move || {
                        run_decoder(rx, dec_ring, dec_shared, generation, out_rate, start_frame);
                    }) {
                    Ok(handle) => decoder_handle = Some(handle),
                    Err(err) => {
                        shared.fail(
                            generation,
                            PlaybackError::Decode(format!("创建解码线程失败: {err}")),
                        );
                    }
                }
            }
            Command::Stop => {
                stop_current(&mut net_handle, &mut decoder_handle, &shared, &ring);
            }
            Command::Shutdown => {
                stop_current(&mut net_handle, &mut decoder_handle, &shared, &ring);
                break;
            }
        }
    }
}
