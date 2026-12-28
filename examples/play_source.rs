// Phase 1 远程播放验证工具（无 UI）：使用真实 CPAL 输出与 B 站公开音源。
// 运行示例：
//   cargo run --release --example play_source -- --bvid BV1GJ411x7h7 --seconds 20
//   cargo run --release --example play_source -- --bvid BV1GJ411x7h7 --seconds 0  # 播完整首

use bili_music_core::audio_core::{AudioEngine, PlaybackState};
use bili_music_core::bilibili::{BilibiliClient, BilibiliTrack};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bvid = arg_value(&args, "--bvid").unwrap_or_else(|| "BV1GJ411x7h7".into());
    let cid = arg_value(&args, "--cid").and_then(|v| v.parse::<i64>().ok());
    let seconds = arg_value(&args, "--seconds")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(20);

    let engine = match AudioEngine::new() {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("初始化音频引擎失败: {err}");
            std::process::exit(1);
        }
    };
    println!(
        "输出设备: {} | {} Hz {} 声道 {:?}",
        engine.output_info().device_desc,
        engine.output_info().sample_rate,
        engine.output_info().channels,
        engine.output_info().sample_format
    );
    let client = match BilibiliClient::new(None) {
        Ok(client) => Arc::new(client),
        Err(err) => {
            eprintln!("初始化 B 站客户端失败: {err}");
            std::process::exit(1);
        }
    };
    let track = Arc::new(BilibiliTrack::new(client, bvid.clone(), cid));
    engine.play(track);

    let started = Instant::now();
    let mut last_print = Instant::now();
    loop {
        let state = engine.state();
        if last_print.elapsed() >= Duration::from_secs(1) {
            let stats = engine.stats();
            println!(
                "t={:.1}s state={:?} buffered={} decoded_frames={} played_frames={} underrun_frames={} bytes={} retries={} refreshes={}",
                started.elapsed().as_secs_f64(),
                state,
                stats.buffered_frames,
                stats.frames_decoded,
                stats.frames_read,
                stats.underrun_frames,
                stats.bytes_received,
                stats.network_retries,
                stats.url_refreshes
            );
            last_print = Instant::now();
        }
        match state {
            PlaybackState::Error => {
                eprintln!("播放失败: {:?}", engine.last_error());
                std::process::exit(2);
            }
            PlaybackState::Stopped if engine.stats().completed > 0 => {
                let stats = engine.stats();
                println!(
                    "播放完成: decoded_frames={} played_frames={} underrun_frames={} bytes={}",
                    stats.frames_decoded, stats.frames_read, stats.underrun_frames, stats.bytes_received
                );
                break;
            }
            _ => {}
        }
        if seconds > 0 && started.elapsed() >= Duration::from_secs(seconds) {
            let stats = engine.stats();
            println!(
                "达到测试时长: state={:?} decoded_frames={} played_frames={} underrun_frames={} bytes={}",
                state, stats.frames_decoded, stats.frames_read, stats.underrun_frames, stats.bytes_received
            );
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    engine.stop();
    drop(engine);
}
