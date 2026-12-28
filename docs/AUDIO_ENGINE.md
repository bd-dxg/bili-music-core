# 音频引擎设计说明（Phase 1B / 1C）

## 1. 总体架构

```
Bilibili API (BilibiliClient)
        │  bvid → view → cid；bvid+cid → playurl
        ▼
TrackSource（可刷新解析器，BilibiliTrack / 测试注入源）
        │  ResolvedAudio { urls, headers }
        ▼
网络任务（Tokio async，独立运行时线程 audio-net）
        │  有界字节 channel（≤ 8 × 32KB）
        ▼
解码线程（std::thread "audio-decode"）
        │  Symphonia ISO/MP4 demux + AAC-LC decoder + 重采样/声道映射
        ▼
有界 PCM 环形缓冲（PcmRing，立体声 f32，约 2 秒 / 48kHz 时 1MB）
        ▼
CPAL 输出流（WASAPI 实时回调，无锁、无分配、无网络/磁盘 IO）
        ▼
Windows 默认音频设备
```

Phase 0 的 `src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint` 均未改动，仍可独立运行并播放本地测试 WAV。Phase 1 新代码以库模块形式加入，后续 Phase 3 接入 UI 时再替换/组合。

## 2. 模块划分

| 文件 | 职责 |
| --- | --- |
| `src/bilibili/client.rs` | B 站 HTTP 客户端：view / playurl 请求，音轨筛选（仅 AAC-LC），构造 `BilibiliTrack` 解析器；可选 Cookie 只附加到 API 请求，不写日志 |
| `src/bilibili/models.rs` | B 站响应反序列化模型（QName 同时兼容 camelCase/snake_case，过滤 null 音轨） |
| `src/audio_core/source.rs` | `TrackSource` 抽象、`ResolvedAudio`（可携带本地文件与流式写盘旁路 `StreamSink`）、`StaticSource`、`FnSource` |
| `src/audio_core/net.rs` | 网络下载任务：顺序流式读取、有界字节 channel、备用 URL、URL 过期重解析、断线 Range 续传、错误脱敏；支持本地缓存文件直接流式输出与旁路写缓存 sink |
| `src/audio_core/decoder.rs` | 非 seekable 字节流 `StreamSource`；Symphonia 探测/解复用/解码；流式重采样与声道映射；写入 PCM 环形缓冲 |
| `src/audio_core/resampler.rs` | 立体声映射 + 线性插值重采样（解码线程内复用缓冲） |
| `src/audio_core/buffer.rs` | 有界 SPSC `PcmRing`（立体声 f32），原子索引，固定内存 |
| `src/audio_core/output.rs` | CPAL 设备打开、采样格式分派、实时回调渲染、设备错误回调上报 |
| `src/audio_core/engine.rs` | `AudioEngine`：控制线程、会话生命周期、切歌/停止/取消/资源释放、统计快照 |
| `src/audio_core/shared.rs` | 跨线程共享状态：原子播放状态/取消/代次/统计 + 错误槽 |
| `src/queue.rs` | 独立播放队列：增删清空、上/下一首、顺序/单曲循环/列表循环/随机播放（不依赖 Slint） |
| `src/bilibili/{input,search}.rs` | Phase 3D 搜索与链接/BV 解析（关键词搜索、`view` 详情补齐、短链白名单、访客 Cookie 内存握手与输入分类），详见 `docs/PHASE3D_VERIFICATION.md` |
| `src/cache/` | Phase 5A 本地音频缓存：不透明哈希文件名与 `.part` 原子提交、SQLite 元数据（`audio_cache`/`settings`）、并发写入锁、5GB LRU 清理、后台缓存 worker（Range 续传/重试/失败原因）、边下边播 `CacheSink`；详见 `docs/PHASE5A_VERIFICATION.md` |

## 3. 线程模型与隔离

| 线程 | 运行内容 | 是否可阻塞 | 约束 |
| --- | --- | --- | --- |
| 主线程 / Slint UI（Phase 0） | 应用窗口、托盘 | 是 | Phase 1 未接入新引擎 |
| `audio-control` | 接收 `Play` / `Stop` / `Shutdown` 命令，取消旧任务、join 解码线程、重置环形缓冲、启动新会话 | 是（仅控制流程，短时等待） | 不执行网络/解码 |
| `audio-net`（Tokio worker） | 运行 `stream_audio` 异步任务：HTTP 拉流、重试、刷新 URL | 否（异步 await） | 通过有界 channel 背压 |
| `audio-decode` | Symphonia 解复用/解码、重采样、写入环形缓冲 | 是（等待网络字节或缓冲空间） | 与音频回调完全隔离 |
| CPAL / WASAPI 回调线程 | `render_frames`：从环形缓冲取帧、转成设备采样格式 | **否** | 仅原子操作 + 无锁环形缓冲读取；不分配内存、不获取互斥锁、不做网络/磁盘 IO |

### 3.1 音频回调安全约束

- 实时回调只执行：`callback_tick()` 原子自增、读取原子状态、`PcmRing::pop_frame()`（原子索引 + 预分配数据读取）、`f32 → T` 采样格式转换、写零。
- 回调内没有 `Mutex` / `RwLock` / channel / `alloc` / 文件 / 网络调用。
- 暂停/停止时回调直接输出静音，不消费缓冲数据；恢复后继续消费。
- 设备错误回调（非实时数据路径、仅在错误发生时触发）才更新错误槽并取消会话。

### 3.2 切歌与资源释放时序

1. `AudioEngine::play(source)` 非阻塞发送命令（带命令序号 epoch）。
2. 控制线程 `stop_current`：设置取消标记 → `abort()` 旧网络任务 → join 旧解码线程 → 状态置为 `Stopped` → 等待 CPAL 回调计数器前进（确认回调已观察到 Stopped，不再访问环形缓冲）→ `ring.reset()`。
3. 若命令到达时已有更新的 Play/Stop（epoch 不匹配），直接跳过该过期 Play，避免快速切歌/立即停止时的无效会话启动。
4. `begin_session()` 递增代次、清除错误与统计、重置取消标记。
5. 创建新的有界字节 channel，启动新网络任务和解码线程，状态置为 `Playing`。
6. 旧代次任务即使延迟报错也会被代次检查忽略，不会污染新会话。

等待回调计数器只在控制线程进行，最多等待 120ms；不阻塞 UI，也不在音频回调中等待。

## 4. 缓冲区与内存预算

| 缓冲 | 大小 | 说明 |
| --- | --- | --- |
| PCM 环形缓冲 `PcmRing` | 48kHz 时 131,072 帧 × 2 声道 × 4B = **1.0 MiB** | 容量 `min(sample_rate × 2, 262144)` 帧后向上取 2 的幂；最大 2MiB |
| 网络字节 channel | 容量 8 条消息，每条拆分 ≤32KB → **≤256KB** + 当前 HTTP chunk | Tokio mpsc 有界 channel，下游慢时网络任务在 `send().await` 等待形成背压 |
| Symphonia `MediaSourceStream` 预读 | ≤32KB（库内默认） | 非 seekable 流顺序读取 |
| 解码临时缓冲 | 每个 packet 复用 `packet_samples` / `stereo_out` | 典型 AAC 包 1024 帧，约 8~16KB；仅在首包/大包时扩容一次 |
| 单会话线程栈等 | 2 个线程（控制、解码） | 线程栈为系统预留虚拟内存，按需提交 |

播放过程中下载速度受 PCM 缓冲和字节 channel 背压限制：实测播放 32 秒仅下载约 1.0MB（约 32KB/s），而非整首预下载（212 秒音轨约 2.7MB）。

## 5. 核心流程与状态机

### 5.1 播放状态

`PlaybackState`：`Stopped` / `Playing` / `Paused` / `Error`。

- `play(source)`：开始新会话，状态 `Playing`；缓冲未就绪时输出静音，解码开始后出声。
- `pause()`：`Playing → Paused`；回调输出静音但不消费缓冲。
- `resume()`：`Paused → Playing`；继续消费。
- `stop()`：状态置 `Stopped`，取消当前会话并等待资源释放，重置缓冲。
- 自然播完：解码线程写完所有数据后 `ring.mark_producer_finished()`；音频回调在缓冲耗尽后把状态切为 `Stopped` 并递增 `completed`。
- 错误：网络/解码/设备错误写入 `last_error`，状态切为 `Error`，取消当前会话。

### 5.2 网络层策略

- 音频 HTTP 客户端配置 8 秒连接超时与 8 秒读取超时：单次读取超过 8 秒无数据视为网络中断，触发 Range 续传/重试，避免连接完全停滞时无限等待。
- 每个会话先通过 `TrackSource::resolve()` 解析出候选 URL 列表与请求头；B 站客户端把 `baseUrl` 与 `backupUrl` 去重后全部保留（签名 URL 原样使用，不替换域名）。
- URL 校验仅允许 `http`/`https`（B 站 API 仅接受 HTTPS，无用户名密码）；HTTP 测试源允许本地 `127.0.0.1`。
- URL 过期/403/404/410：依次尝试备份 URL；全部不可用时最多重新解析 1 次（`url_refreshes` 计数）；仍失败则报 `Http(status)`。
- 网络中断：同一 URL 最多重试 2 次（退避 120ms），带 `Range: bytes={已接收字节}-` 续传；服务端返回 206 且偏移正确则无缝续写解复用器；若返回 200 则无法续传，按重试/刷新逻辑处理。
- 总尝试次数上限 10，避免无限循环。
- 错误信息使用 `reqwest::Error::without_url()` 脱敏，不记录带签名的播放 URL。

### 5.3 解复用与解码

- B 站 m4s 是 fragmented MP4（`ftyp` + `moov` + `sidx` + `moof` + `mdat`），非裸 AAC；使用 Symphonia `isomp4` 解复用 + `aac` 解码。
- 非 seekable `StreamSource` 实现 `Read`（阻塞等待 channel 字节）和 `Seek`（返回 Unsupported），`MediaSource::is_seekable() = false`；已验证可顺序播放。
- 音轨选择只接受 `mp4a.40.2`（AAC-LC），按 `bandwidth` 选最高；跳过 `mp4a.40.5`（HE-AAC，Symphonia 0.6 不支持）。
- 解码线程对源采样率与输出采样率不一致时做流式线性插值重采样，声道映射为立体声（单声道复制到双声道，多声道取前两声道）。
- 单个 packet 解码失败会计数并跳过，连续 64 次失败或致命错误则上报 `Decode` 错误。

## 6. 错误处理矩阵

| 场景 | 行为 |
| --- | --- |
| 音源解析失败 / B 站 API 错误 | `PlaybackError::Source` / `Http` / `AccessRestricted` / `NoSupportedAudio`，状态 `Error` |
| 持续 HTTP 403/404（URL 过期且刷新失败） | 尝试备份 URL 与一次刷新后 `PlaybackError::Http(status)` |
| 网络中途断线 | Range 续传；重试耗尽后 `PlaybackError::Network`，不崩溃 |
| 非音频/非 MP4 数据 | `PlaybackError::Unsupported` 或 `Decode`，状态 `Error` |
| AAC 连续解码失败 | `PlaybackError::Decode` |
| 输出设备打开失败 | `AudioEngine::new()` 返回 `PlaybackError::Device` |
| 播放中音频设备异常 | 设备错误回调设置 `PlaybackError::Device` 与 `Error` 状态、取消会话，并标记设备失效；后续 `play()` 直接返回设备错误，需重新创建 `AudioEngine`（当前不自动热重建流） |
| 快速连续切歌 | 旧任务 abort + 解码线程 join + 旧代次错误忽略，仅最新会话生效 |
| 停止/退出 | 取消任务、join 解码线程、释放音频流；`Drop` 阻塞 join 控制线程，确保无残留 |

## 7. 播放队列（Phase 1C）

`src/queue.rs` 提供泛型 `PlaybackQueue<T>`，不依赖 Slint 或音频引擎：

- 容量操作：`add`、`remove(index)`、`clear`、`set_current`、`len/items/current`。
- 播放模式：`Sequential`（两端停止）、`RepeatOne`（`next/previous` 保持当前曲目）、`RepeatAll`（两端回绕）、`Shuffle`（Fisher-Yates 洗牌，固定种子可复现；一轮内不重复，轮末重新洗牌且不立即重复上一首）。
- 移除当前曲目时当前指针顺延到下一首（或末尾）；移除当前之前的曲目时当前下标自动减一；随机模式下增删会保持当前曲目一致。
- 随机数使用内置 xorshift64*，无额外依赖。

## 8. 已知限制与后续工作

1. 音频设备热拔插未自动重建 CPAL 流：设备异常会进入 `Error` 状态并标记设备失效，后续 `play()` 直接报设备错误，需要重新创建 `AudioEngine`；Phase 4 实现完整设备恢复与系统集成。
2. 重采样为线性插值，音质评估留待 Phase 5；可替换为 Sinc/高质量重采样。
3. Seek/音量/进度回调/自动下一首：Phase 3C 已实现（见第 9 节），其中 Seek 采用重新解析 URL 并从起始帧跳帧解码的方式，对超长合集远距离 Seek 有额外网络/解码耗时。
4. Hi-Res FLAC（`30251`，需大会员）与 Dolby 未纳入解码范围；匿名公开音源仅验证了 AAC-LC 与 HE-AAC（后者不支持）。
5. `fnval=1040` 匿名返回的当前音轨最高 192K AAC；更高码率/FLAC 需要合法登录权限，未绕过。
6. Phase 0 的本地测试 WAV 模块（`src/audio.rs`）仍保留 `#[allow(dead_code)]` 但不参与正式播放；正式播放路径为 Slint UI → UiController → PlaybackController → AudioEngine。

## 9. Phase 3C 增量扩展

- `EngineShared` 新增原子 `volume`（0.0..=1.0）与 `start_frame`；CPAL 回调在每帧输出时乘以音量，无额外分配/锁。
- `AudioEngine::play_from(source, start_frame)`：`begin_session` 先清零会话计数再发布新的 generation，保证外部观察到新 generation 时 `completed` 已归零；解码线程 `run_decoder(..., start_frame)` 在写环形缓冲前跳过指定输出帧。
- `AudioEngine::stats()` 新增 `position_frames`（`start_frame + ring.frames_read()`），UI 侧 `PlaybackController` 按输出采样率换算秒数并约 200ms 通过事件推送进度。
- `PlaybackController`（`src/playback/`）持有 `PlaybackQueue` 与引擎，实现：PlayQueue/PlayIndex/TogglePlay/Next/Previous/Seek/SetVolume/SetMode/Stop/Shutdown 命令；自然结束自动下一首；错误事件映射与设备错误后丢弃引擎重创建；B 站 URL 每次播放/刷新由 `BilibiliTrack` 解析。
- 线程隔离、事件模型与验证数据见 `docs/PHASE3C_VERIFICATION.md`。

## 10. Phase 5A 本地缓存扩展

- `ResolvedAudio` 新增 `local_file` 与 `sink`：`local_file` 存在时 `stream_audio` 直接从本地 `.m4s` 文件按 32KB 块喂入原有字节 channel（不访问网络），解码/Seek/取消/完成语义不变；`sink` 存在时网络收到的字节在送解码前旁路写入 `CacheSink`，仅整首流完整结束时原子提交，取消/失败保留 `.part` 供后续 Range 续传。
- `BilibiliProvider` 持有可选 `CacheRuntime`：缓存启用且歌曲已缓存时直接返回本地文件源；未缓存时解析 URL 后附带写缓存 sink（若后台缓存 worker 正在写同一首则不重复写）；`source_for` 同时更新 `last_played_at` 供 LRU 排序。
- 后台缓存 worker 独立线程 + 每任务独立 Tokio 运行时，最多 2 个并发下载，按 `(bvid, cid)` 去重、Range 续传、URL 过期重解析与单调重试，失败写入脱敏原因；播放中切歌中断的 `.part` 会被重新排入后台续传；任务完成后执行 5GB LRU 清理。
- 音频设备恢复（休眠唤醒）重建引擎时由 `PlaybackController` 重新解析源，已缓存歌曲仍优先本地文件。
