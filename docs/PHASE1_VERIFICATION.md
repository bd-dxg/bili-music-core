# Phase 1 验证报告

日期：2026-12-28
分支：`feat/phase0-tech-verification`（Phase 0/1 改动均未提交，等待用户确认）
测试环境：Windows 11 专业版 10.0.26200 x64，rustc/cargo 1.101.0，默认 WASAPI 输出（48000 Hz / 2 声道 / F32）。

## 1. 完成内容

- **Phase 1A**：研究 BiliMusic-Desktop，匿名实测 B 站搜索 / view / playurl 接口、DASH 音频响应头、fMP4 容器结构，验证 Symphonia 对真实音源的解复用与解码支持。输出 `docs/BILIBILI_AUDIO_RESEARCH.md`。
- **Phase 1B**：实现远程流式音频引擎（Tokio 网络 + 有界字节 channel + 独立解码线程 + Symphonia ISO/MP4 + AAC 解码 + 流式重采样 + 有界 PCM 环形缓冲 + CPAL 实时回调），支持播放/暂停/恢复/停止/切歌/取消、URL 过期刷新、断线 Range 续传、解码/网络/设备错误处理。详见 `docs/AUDIO_ENGINE.md`。
- **Phase 1C**：实现独立播放队列 `PlaybackQueue<T>`（增删清空、上一首/下一首、顺序/单曲循环/列表循环/随机播放），不依赖 Slint UI。
- Phase 0 的窗口、托盘、本地 WAV 播放实现（`src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint`）未改动，仍可独立运行。

## 2. 依赖变化

新增直接依赖（Slint 配置保持 Phase 0 原样：`default-features = false` + `backend-winit` + `renderer-software` + `accessibility`）：

| 依赖 | 版本 | 特性 | 用途 |
| --- | --- | --- | --- |
| tokio | 1.55.1 | rt-multi-thread, macros, sync, time | 网络异步运行时、有界 channel |
| reqwest | 0.13.5 | native-tls, stream, json, system-proxy | B 站 API 与音频流 HTTP 请求 |
| serde | 1.0.230 | derive | API 响应反序列化 |
| serde_json | 1.0.157 | - | JSON 响应解析与测试 |
| symphonia | 0.6.1 | isomp4, aac | ISO/MP4 (m4s) 解复用 + AAC-LC 解码 |

未引入 Tauri / Electron / WebView2 / Chromium / Node.js；`hound` 仍保留给 Phase 0 本地 WAV 验证。

## 3. B 站音频格式分析摘要

详见 `docs/BILIBILI_AUDIO_RESEARCH.md`。

- 公开视频 `BV1GJ411x7h7`（cid=137649199）匿名 playurl 返回 3 条 DASH 音轨：
  - 30280：`mp4a.40.2`（AAC-LC），bandwidth=203786，mime=`audio/mp4`
  - 30232：`mp4a.40.2`（AAC-LC），bandwidth=102931，mime=`audio/mp4`
  - 30216：`mp4a.40.5`（HE-AAC），bandwidth=43962，mime=`audio/mp4`
- 音轨为 **fragmented MP4 (m4s)**：`ftyp` + `free` + `moov` + `sidx` + `moof` + `mdat`；CDN 响应头 `Content-Type: application/octet-stream`、支持 `Range`（206 Partial Content）。
- Symphonia 0.6.1 完整解码 30280/30232：48kHz 2 声道，9952 packets，10,190,848 frames（212.3s），0 解码错误；非 seekable 流式读取同样成功。
- 30216（HE-AAC）容器可探测但解码器返回 `unsupported feature: aac: aac too complex`，因此引擎只选择 `mp4a.40.2` 中码率最高的音轨，跳过 30216。
- URL `deadline` 参数约 2 小时有效；签名 URL 不能改写，过期/403 时通过 `TrackSource` 重新调用 playurl 获取新地址（不绕过会员/付费限制，匿名未返回 FLAC/Dolby）。

## 4. 测试结果

### 4.1 单元测试

命令：`cargo test --lib`
结果：**32 passed, 0 failed**

覆盖：PCM 环形缓冲 FIFO/容量/下溢/重置/自然结束填充/SPSC 并发压力测试；重采样直通/单声道/多声道/恒定信号/包边界连续性/零与极端采样率防护；会话状态重置；网络 URL 校验；解码线程非 seekable 流与垃圾数据错误上报；音频回调静音/多声道渲染/下溢与自然完成/模拟设备异常；B 站 BVID 校验、音轨选择（跳过 HE-AAC、选最高码率 AAC-LC、去重备份地址、拒绝非 HTTPS/带凭证 URL）、API JSON 解析；播放队列顺序/单曲循环/列表循环/随机/增删清空/模式切换。

### 4.2 集成与真实设备测试

命令：`cargo test --test audio_engine --test audio_engine_errors -- --ignored --nocapture --test-threads=1`
结果：**8 passed, 0 failed**（依赖真实 Windows 音频设备；部分使用本地模拟 HTTP 服务 + 公开测试音轨 fixture）

| 测试项 | 用例 | 结果 |
| --- | --- | --- |
| 正常播放 | `normal_playback_pause_resume_stop_and_replay` | 通过：真实 CPAL 输出连续渲染，无解码错误 |
| 暂停 / 恢复 | 同上 | 通过：暂停后 `frames_read` 停止增长（≤1 个回调缓冲），恢复后继续增长 |
| 停止 / 重播 | 同上 | 通过：停止后不再消费帧；再次 play 可重新启动 |
| 快速连续切歌 | `rapid_switching_keeps_latest_track_and_releases_old_resources` | 通过：连续 13 次 play 后最终音源正常播放，无错误/崩溃；过期 Play 命令由命令序号跳过 |
| 立即停止 | `immediate_stop_after_play_settles_stopped` | 通过：play 后立即 stop，最终保持 Stopped 且不再消费帧 |
| 网络中断与恢复 | `network_interruption_recovers_with_range_resume` | 通过：首请求发送 150KB 后断开，自动执行 `Range: bytes=...` 续传并继续播放 |
| URL 过期 | `expired_url_is_refreshed_by_resolver` | 通过：首个 URL 返回 403，解析器刷新一次后播放成功，`url_refreshes=1` |
| 音频解码失败 | `decode_failure_sets_error_and_does_not_crash` | 通过：非 MP4 数据进入 `Error`，错误为 `Unsupported/Decode`，进程不崩溃 |
| 持续网络失败 | `persistent_http_failure_sets_error` | 通过：持续 403 后进入 `Error`，`last_error=Http(403)`，不无限重试 |
| 真实 B 站音源 | `live_bilibili_aac_stream_plays` | 通过：匿名解析 `BV1GJ411x7h7` 并播放超过 48,000 帧（1 秒） |

真实音源研究探针：`cargo test --test live_bilibili_probe -- --ignored --nocapture`（1 passed）——验证 3 条音轨下载、容器结构、Symphonia 解码与非 seekable 读取。

音频设备异常：通过 `simulated_device_error_sets_error_state_and_cancels` 单元测试验证错误回调路径（状态 `Error`、`PlaybackError::Device`、取消会话、设备失效标记）；真实设备热拔插未自动化（见已知问题）。

### 4.3 真实完整音轨长时间播放

工具：`cargo build --release --example play_source` 后运行
`target/release/examples/play_source.exe --bvid BV1GJ411x7h7 --seconds 0`
（真实 B 站 192K AAC 流，完整 212 秒，循环播放整首直至自然结束）

完整 212 秒音轨自然播放完成，日志摘要：

- `播放完成: decoded_frames=10190848 played_frames=10190848 underrun_frames=32 bytes=5408198`
- `decoded_frames` 与 `played_frames` 完全一致（10,190,848 帧，与离线全解结果一致），全部 5,408,198 字节下载完毕并播完。
- 中途出现 1 次 CDN 连接中断（`retries=1`），通过 Range 续传自动恢复，未中断播放。
- 全程无解码错误、无崩溃，`state` 自然从 `Playing` 切换到 `Stopped` 并退出程序。
- `underrun_frames=32` 是尾声最后一个回调缓冲区中不足 1 帧的静音填充（约 0.67ms）；后续已将“解码线程已完成”后的尾部填充排除出 underrun 统计（见 `buffer.rs` 单测）。
- 播放结束前 Working Set 约 20.7MB、Private Bytes 约 5.0MB，与起始持平。

播放过程特征：

- `buffered` 始终接近 PCM 环形缓冲容量 131,072 帧，未出现 underrun（`underrun_frames=0`）。
- 下载速度受有界缓冲背压约束：约 32 秒下载约 1.0MB，播放到 171 秒下载约 4.6MB（整首约 5.4MB），不是整首预下载。
- 音频会话峰值（Windows `IAudioMeterInformation`）在人声/音乐段为 0.38~0.60，确认真实出声。
- CPU 9.5 秒窗口采样均值约 1.31%（单进程占单核百分比），主要消耗在 AAC 解码与重采样链路；空闲（暂停/停止）无额外轮询线程。

## 5. 内存与 CPU 实测

测量对象为 release 版 `play_source.exe`（无 Slint UI），真实 B 站 AAC 流播放：

| 时间点 | Working Set | Private Bytes | Commit Size | 线程数 | 累计 CPU 时间 |
| --- | --- | --- | --- | --- | --- |
| 播放约 7s | 20.91 MB | 5.37 MB | 5.37 MB | 18 | 0.281 s |
| 播放约 70s | 20.72 MB | 5.07 MB | 5.07 MB | 12 | 0.938 s |
| 播放约 112s | 20.75 MB | 5.12 MB | 5.12 MB | 12 | 1.50 s |
| 播放约 171s | 20.72 MB | 5.03 MB | 5.03 MB | 12 | 2.38 s |

- 内存来源拆分（理论值）：PCM 环形缓冲 1.0 MiB（131,072 帧 × 2ch × 4B，48kHz 约 2.7 秒）；网络字节 channel ≤256KB（8 × 32KB）；Symphonia 预读 ≤32KB；解码临时缓冲约 8~16KB；其余为 Tokio/reqwest/Symphonia 代码与线程栈。
- 连续播放 171 秒期间 Private Bytes 从 5.37MB 降到 5.03MB，Working Set 稳定在 20.7~20.9MB，未见增长趋势。
- 目标对照：PRD 后台播放目标 30~50MB，本引擎无 UI 场景 Working Set 约 20.7MB、私有内存约 5MB，显著低于目标；后续接入 Slint UI 后在 Phase 1/3 继续测量整进程。
- 对比 Phase 0 本地 WAV 播放（含 Slint 窗口）：Working Set 29.07MB、Private 6.76MB；新引擎增加网络/解复用/解码能力但内存仍保持轻量。

## 6. 已知问题与限制

1. **音频设备热拔插未自动重建流**：设备错误回调会进入 `Error` 状态并取消当前会话，不崩溃；但恢复播放需要重新创建 `AudioEngine`（当前无自动重连设备逻辑）。
2. **重采样为线性插值**：保证流式与低开销，音质优化留待 Phase 5 评估（可换 Sinc/高质量重采样）。
3. **HE-AAC（30216）不支持**：Symphonia 0.6.1 AAC 解码器仅支持 AAC-LC；引擎已过滤 30216，选择 30232/30280。若某视频仅有 HE-AAC 音轨会返回 `NoSupportedAudio` 错误。
4. **Hi-Res FLAC / Dolby 未验证**：匿名公开音源不可用，且需要大会员权限，未绕过限制；后续在合法权限下验证 Symphonia `flac` + `isomp4`。
5. **未实现 seek、进度回调、音量、自动下一首**：属于后续应用层/UI 集成内容，PlaybackQueue 已独立可用。
6. **Phase 0 主窗口尚未接入新引擎**：Phase 1 按“不要过早做 UI”要求保持 Phase 0 实现不动，通过真实设备集成测试与 `examples/play_source` 验证；Phase 3 再接入 Slint UI。
7. **长时间测试时长**：完成了单首 212 秒完整播放与内存稳定性观察，8 小时连续播放稳定性属 Phase 1 验收长期项，需后续专项长跑。

## 7. 修改文件列表

新增：

- `src/lib.rs`
- `src/audio_core/`：`mod.rs`、`buffer.rs`、`resampler.rs`、`source.rs`、`shared.rs`、`net.rs`、`decoder.rs`、`output.rs`、`engine.rs`
- `src/bilibili/`：`mod.rs`、`models.rs`、`client.rs`、`client_tests.rs`
- `src/queue.rs`、`src/queue_tests.rs`
- `tests/live_bilibili_probe.rs`、`tests/audio_engine.rs`、`tests/audio_engine_errors.rs`、`tests/common/mod.rs`
- `examples/play_source.rs`
- `docs/BILIBILI_AUDIO_RESEARCH.md`、`docs/AUDIO_ENGINE.md`、`docs/PHASE1_VERIFICATION.md`

修改：

- `Cargo.toml`、`Cargo.lock`（新增依赖）
- `docs/ROADMAP.md`（Phase 1 状态更新）
- `.gitignore`（忽略 `/target` 之外的 `/.planning` 内部计划目录）

未修改 Phase 0 已实现文件：`src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint`、`build.rs`。
