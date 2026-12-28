# Phase 3C 验证报告：真实播放器集成

日期：2026-12-28
分支：`feat/phase3c-playback-integration`（改动未提交，等待用户确认）
环境：Windows 11 x64，rustc/cargo 1.101.0，Slint 1.19.1（backend-winit + renderer-software + accessibility），CPAL 0.18.2，SQLite bundled（rusqlite 0.44.0）。

## 1. 完成内容

- 增量扩展 Phase 1 `AudioEngine`：音量控制（原子音量，CPAL 回调逐帧相乘、零分配）、Seek 起始帧（`play_from` + 解码线程跳帧，不写入环形缓冲）、已播放帧进度（`position_frames = start_frame + ring.frames_read`）；保留原有 `play/stop/pause/resume/state/last_error/stats` 语义与既有 API。
- 新增 `src/playback/` 模块：`PlaybackController` 在独立控制线程中独占 `AudioEngine` 与 `PlaybackQueue`；对外只暴露 `PlaybackCommand` 与 `PlaybackEvent`；提供 `SourceProvider` / `AudioSink` 抽象，便于单元测试注入假后端。
- 播放时按歌曲 BVID/CID 通过 `BilibiliClient` / `BilibiliTrack` 解析有效音频 URL，不将 URL 写入数据库；URL 过期由 Phase 1 `net.rs` 的备用 URL + 重新解析逻辑处理。
- UI 接入真实播放：播放/暂停/恢复、上一首/下一首、Seek、音量、4 种播放模式、真实播放队列面板与队列点击切歌、进度事件同步、自动下一首、播放失败提示。
- 播放状态通过事件回到 UI：`Queue` / `State` / `Error` 触发完整界面同步，`Progress` 约 200ms 只更新 `playing` / `progress_ratio` / `current_time` 三个属性，不重建歌曲/歌单模型。
- 托盘沿用原有 `tray.rs` 未改动：菜单「播放 / 暂停」调用 `ui.invoke_toggle_play()`，与底部播放按钮走同一 `UiController` 回调。

## 2. 文件变更

新增：

- `src/playback/{mod,types,backend,controller,worker,worker_poll}.rs`
- `src/playback/{test_support,tests,tests_control}.rs`（单元测试与假后端）
- `src/audio_core/stats.rs`（从 engine.rs 拆出 `EngineStats`）
- `src/audio_core/decoder_tests.rs`（从 decoder.rs 拆出解码器单元测试）
- `src/ui/playback_state.rs`（播放命令构造与播放事件处理）
- `src/ui/playback_tests.rs`（UI 播放状态/命令/事件测试）
- `docs/PHASE3C_VERIFICATION.md`

修改：

- `src/audio_core/{mod,shared,output,decoder,engine}.rs`
- `src/ui/{model,service_query,state,render,events,playlist_events,controller,bindings,actions,mod}.rs`
- `src/ui/{state_tests,library_tests}.rs`
- `ui/components/queue_panel.slint`（副标题改为“首歌曲 · 播放队列”）
- `docs/{ROADMAP,AUDIO_ENGINE,UI_DESIGN}.md`
- `.planning/2026-12-28-phase-3c-playback-integration/{task_plan,findings,progress}.md`

临时文件：`examples/seed_phase3c.rs`（仅用于临时数据库手工验证）已删除，未入库。

未修改：`src/storage/`、`src/music/`、`src/bilibili/`、`src/queue.rs`、`src/tray.rs`、`src/audio.rs`、`src/main.rs`；未新增依赖；未修改数据库表结构。

## 3. 架构与线程

```text
Slint UI（主线程）
   │ Slint 回调                 ▲ slint::invoke_from_event_loop
   ▼                            │ PlaybackEvent
UiController（UI 线程）
   │ PlaybackCommand            │
   ▼                            │
PlaybackController（playback-control 线程）
   │ 命令队列 / 状态机          │
   │ PlaybackCommand → AudioEngine
   ▼
AudioEngine（audio-control 线程）
   ├─ audio-net（Tokio worker）：BilibiliTrack::resolve → 有效 URL → 流式下载
   ├─ audio-decode（std::thread）：Symphonia 解复用/AAC-LC 解码/重采样/跳帧
   ├─ PcmRing（有界立体声 f32）
   └─ CPAL 实时回调：读取原子状态与音量、消费环形缓冲
```

- `PlaybackController` 通过事件回传状态，UI 不直接操作 `AudioEngine`，也不轮询引擎状态。
- 后台控制线程每 100ms 检查一次命令/引擎状态；进度事件约 200ms 一次（仅播放中）。
- CPAL 回调只做原子操作与无锁环形缓冲读取/音量相乘，不分配内存、不加锁、不访问网络/磁盘/数据库。
- `PlaybackController` 不访问 SQLite；播放队列项只携带歌曲 ID/BVID/CID/标题/作者/时长/收藏/配色元数据，不保存 URL。
- 音频设备懒初始化：空闲启动不打开 CPAL 流；音频设备错误时丢弃引擎并在下次播放时重新创建。

## 4. 已实现功能与行为

- 播放：点击歌曲行选中（未播放时底部显示预览）；底部播放按钮以当前视图歌曲顺序构建播放队列，并从选中歌曲（无选中时第一首）开始播放。
- 双击播放：同一歌曲在 450ms 内再次单击视为双击，以当前视图重建队列并从该歌曲开始播放（用 Rust 计时判断，兼容 Slint 单击事件）。
- 暂停/恢复：播放中点击底部按钮始终切换暂停/恢复；播放中选中其他歌曲不会打断当前播放。
- 上一首/下一首：按 `PlaybackQueue` 模式切换；单曲循环重播当前，列表循环两端回绕，顺序播放到边界不越界。
- 自动下一首：自然播放结束后按当前模式取下一首并继续播放；单曲循环重播；顺序播放到最后一首结束后停止。
- Seek：点击/拖动进度条按比例换算秒数，控制器重新拉流并从目标输出帧开始解码（不写前导帧），暂停中 Seek 保持暂停状态。
- 音量：点击/拖动音量条即时更新 UI 并写入引擎共享原子量，重启播放/切歌后保持当前音量。
- 播放模式：顺序播放 → 单曲循环 → 列表循环 → 随机播放循环切换，初始终为列表循环；模式事件同步回 UI。
- 播放队列：队列面板展示真实 `PlaybackQueue`；当前曲目高亮并显示“播放中”；点击队列项立即切换播放；自动下一首后队列当前项与列表当前标记同步。
- 播放失败与 URL 过期：引擎在 401/403/404/410 时依次尝试备用 URL 并最多重新解析一次；仍失败时上报 `Error`；控制器映射为简短中文提示（如“播放地址已失效，请重试”“音频输出设备不可用…”“网络连接中断…”），不暴露带签名 URL；失败后停止自动切歌，再次点击播放重试当前队列曲目。
- 托盘：左键点击图标显示主窗口（手工验证）；右键菜单包含「显示主窗口」「播放 / 暂停」「退出」，其中「播放 / 暂停」复用底部按钮的 `toggle_play` 回调。

## 5. 内存与性能观察（release 构建，临时数据库）

测量方式：`Get-Process -Id <pid>` 读取 `WorkingSet64` / `PrivateMemorySize64` / `Threads.Count`，以下为 MB（/1,048,576）。

| 场景 | Working Set | Private | 线程 |
| --- | --- | --- | --- |
| 空闲启动（3 首歌曲，未播放） | 31.3 MB | 7.3 MB | 12 |
| 首次点击播放后 | 40.6 MB | 10.7 MB | 20 |
| 暂停 | 41.8 MB | 11.3 MB | 20 |
| Seek 后播放 | 42.1 MB | 11.7 MB | 19 |
| 切歌后 | 42.3 MB | 11.6 MB | 18 |
| 自动下一首后 | 43.2 MB | 12.3 MB | 18 |
| 连续 30 次队列切歌 | 43.5 MB | 12.5 MB | 17 |
| 队列面板开合 10 次 | 43.6 MB | 12.5 MB | 17 |
| 数分钟连续播放后 | 43.9 MB | 13.0 MB | 13 |
| 失败提示状态（引擎保留） | 41.5 MB | 11.1 MB | 15 |

结论：

- 连续切歌、队列面板开合与连续播放期间内存处于平台区间，未观察到持续增长；切歌/播放结束后解码与网络相关线程数回落（20 → 13），旧会话资源有释放。
- 未达到“尽量控制在 30MB Working Set 左右”的目标：空闲基线已约 31.3 MB，播放时稳定在约 42–44 MB（Private 约 11–13 MB）。主要增量来自首次初始化音频设备/Tokio 运行时/网络与 TLS 缓冲、解码线程栈与 Slint 持续重绘，后续可继续优化（例如进一步降低缓冲与重绘频率、复用网络/解码资源）。
- 本次未做 10 分钟以上的长时浸泡测试，仅覆盖数分钟连续播放 + 多轮切歌/暂停/Seek/队列开合。

## 6. 自动化验证

| 命令 | 结果 |
| --- | --- |
| `cargo test` | 通过：库单元测试 53 + 二进制 UI/集成测试 38 + Phase 2 集成测试 16，共 107 passed，0 failed；9 项 Phase 1 设备/网络测试保持 ignored |
| `cargo clippy --all-targets -- -D warnings` | 通过，无警告 |
| `cargo build --release` | 通过；`target/release/bili-music-core.exe` 20,289,536 字节（约 19.35 MiB） |
| `cargo fmt` 检查 | 本阶段改动/新增的 30 个 Rust 文件已 rustfmt 干净；`cargo fmt --all -- --check` 仍因 Phase 0/1/2 既有基线文件未格式化而失败（未修改基线文件） |

新增测试覆盖（15 项库测试 + 11 项新增/改写 UI 测试）：

- `audio_core`：音量应用与非法值忽略、Seek 跳帧计数。
- `playback`：PlayQueue 起始曲目与元数据解析、播放/暂停/恢复、上一首/下一首与列表循环回绕、顺序播放结束自动下一首并终止、单曲循环重播、模式事件同步、Seek 重播定位并保持暂停、音量转发、播放错误中文映射与重试、进度事件、Stop 复位、空队列、音频设备初始化失败。
- `ui`：bvid/cid 随队列命令传递、队列快照同步面板与当前歌曲、进度/暂停/停止/错误事件驱动展示、播放控制命令生成、双击播放窗口检测、错误状态重试当前队列、播放中选中不替换当前显示、收藏状态保留。

## 7. 手工界面验证（cua-driver，临时 LOCALAPPDATA 数据库）

使用临时 `LOCALAPPDATA`（不触碰真实用户数据库）预置 2 首公开可播放 B 站歌曲（`BV1GJ411x7h7`、`BV1sX8A6bEPr`）与 1 首无效 BVID 测试歌曲，release 构建验证：

- 音乐库显示真实 3 首歌曲；选中歌曲后底部歌曲信息与时长同步。
- 点击播放后按钮变为“暂停”，进度从 0:00 前进，真实 B 站音频开始播放；暂停后按钮变为“播放”且进度停在 0:10，恢复后继续前进。
- 点击进度条约 50% 后从 1:51 继续播放（Seek 重新拉流并跳过前导帧成功）。
- 点击音量条 25% 后底部显示 25%；点击模式按钮切换为“随机播放”。
- 打开播放队列面板显示 2 首真实队列歌曲，当前项高亮“播放中”；点击队列另一首立即切换当前歌曲、进度归零、队列当前项与列表当前标记同步。
- 将进度拖到 Never Gonna Give You Up 结尾附近，播完后自动切换到队列下一首《百听不厌的120首纯音乐》，队列当前项与底部信息同步更新。
- 播放中单击其他歌曲行：仅选中高亮变化，底部仍显示当前播放歌曲；点击底部按钮执行暂停而不是切歌；再次点击恢复。
- 双击列表中的 Never Gonna Give You Up 行（450ms 内两次单击）可直接开始播放该歌曲。
- 双击无效 BVID 歌曲后显示顶部错误条“歌曲信息无效，无法播放”，播放按钮回到“播放”，不崩溃。
- 关闭主窗口按钮可隐藏窗口到托盘；左键点击托盘图标可重新显示主窗口；右键托盘图标可看到菜单「显示主窗口 / 播放 / 暂停 / 退出」。

未手工验证的部分：

- 托盘菜单「播放 / 暂停」的端到端点击未确认成功（面板为竖向任务栏，自动点击菜单项的坐标未点中；代码复用已验证的 `toggle_play` 回调）。托盘菜单「退出」曾意外触发一次，进程正常退出。
- 真实 URL 过期/403 刷新过程由 Phase 1 集成测试与 `PlaybackController` 注入错误测试覆盖，未手工制造线上过期 URL。
- 10 分钟以上长时播放浸泡、极小内存目标未验证（见第 5 节）。

## 8. 代码审查（code-review-expert）

已按 `code-review-expert` 流程加载 SOLID、安全可靠性、代码质量与移除计划检查表，审查 Phase 3C 全部当前改动（仓库尚无提交，`git diff` 为空，审查范围为 `src/playback/`、`src/audio_core/` 增量改动、`src/ui/` 与 `ui/` 相关文件）：

- **P0/P1（已修复）**：
  - 播放中选中其他歌曲时，底部“暂停”按钮会切歌而不是暂停（交互与按钮语义不一致）。修复为活跃会话下 `toggle_play_command` 始终返回 `TogglePlay`；新增同一歌曲 450ms 内再次单击视为双击播放的列表切歌入口，并在视图切换时重置计时。
  - 错误状态按播放会重建当前视图队列而不是重试失败曲目。修复为 `PlaybackStatus::Error` 且队列有当前曲目时返回 `TogglePlay` 重试当前队列曲目，并新增测试覆盖。
- **P2（已修复）**：
  - Seek 对时长为 0/未知的曲目可能传入极大跳帧数；`PlaybackWorker::seek` 现拒绝 `duration <= 0` 的 Seek。
  - 音频引擎首次创建失败时未发送队列快照，UI 队列面板与状态不一致；现在失败时也发送 `Queue` 快照。
  - 双击计时可能跨视图误触发；视图切换时清空 `last_song_click`。
  - `main.slint` 仍 408 行、部分 Phase 0/1/2 基线文件未格式化：均不在本阶段改动范围，记录为后续事项。
- **P3（已修复）**：`play_song_command` 无需可变借用改为 `&self`；整理 `playback_tests.rs` 导入分组。
- **第二轮针对本轮 4 个文件（`worker.rs` / `playback_state.rs` / `actions.rs` / `playback_tests.rs`）复查**：
  - **P2（已修复）**：`clicked_song` 原先在校验歌曲存在前就写入双击计时，未知/过期 `song_id` 会污染下一次有效点击的双击窗口。现先确认歌曲在当前视图存在再计时，并新增“未知歌曲点击不干扰双击窗口”测试。
  - **P3（已修复）**：补充“切视图清空双击计时”测试；确认 `worker.rs` 的 Seek 时长守卫、失败时队列快照、`actions.rs` 的视图切换计时复位无新问题。
  - **第三轮针对本轮 2 个文件（`playback_state.rs` / `playback_tests.rs`）复查**：`playback_current_item` 收窄为私有；`toggle_play_command` / `play_next_command` / `play_prev_command` 改为 `&self`；双击窗口测试补充过期 `Instant` 边界断言（不引入 sleep）；无新问题。
- **安全检查**：队列与数据库访问保持在既有 worker/Service 边界；播放 URL 不进入数据库、不进入错误提示/日志（`friendly_error` 与 `reqwest::Error::without_url`）；B 站 URL 仅允许 HTTPS、现有 `valid_url` 校验无凭据 URL；CPAL 回调无锁/无分配/无 IO。
- **未发现**：SQL 注入路径、明文凭据/密钥泄漏、UI 线程直接访问 SQLite、音频回调阻塞操作、无界队列/缓冲。

## 9. 已知问题与后续建议

Phase 3C 相关：

1. Seek 采用重新拉流并跳过解码帧：普通歌曲体验正常；对超长合集（如数小时）远距离 Seek 需要下载/解复用到目标位置，耗时与流量会增加。
2. Working Set 约 42–44 MB，未达到 30 MB 左右目标；空闲基线约 31 MB。后续可评估进一步降低缓冲、渲染刷新与网络/解码资源占用。
3. 托盘菜单「播放 / 暂停」未手工点通（左键显示窗口已验证）；代码路径与底部按钮共用 `on_toggle_play` 回调，建议人工点击确认一次。
4. 删除正在播放的歌曲不会从已建立的播放队列移除（音频可继续播放，重启后消失）；后续可在删除事件联动队列移除/切歌。
5. UI 暂无独立“停止”按钮（引擎 `Stop` 命令与测试已具备）；当前通过播放结束、暂停或切歌控制。
6. 播放队列由当前视图已加载歌曲构建（分页时只包含已加载页）；后续如需“播放全部”可按 Service 全量分页构建。
7. 设备热拔插：Device 错误时丢弃引擎并在下次播放重新创建，完整设备自动恢复留待 Phase 4。
8. 未做 10 分钟以上长时播放浸泡测试。

Phase 3B 遗留（本阶段按约定未扩大范围处理）：

1. 添加歌曲弹窗仅最近 500 首，无弹窗内搜索/分页。
2. 收藏页/歌单页搜索仍为 UI 适配层本地过滤。
3. 歌单歌曲排序调整 UI 未实现。
4. `main.slint` 408 行，建议后续按 header/notice/dialog layer 拆分。
5. 最小窗口真实拖拽限制待人工确认。
6. 全仓格式检查：本阶段 30 个 Rust 文件已 rustfmt 干净，基线文件统一格式另行安排。

## 10. 下一步建议（Phase 3D：B 站搜索与添加歌曲，尚未开始）

- Phase 3C 只完成播放器集成；普通用户还无法在界面中从 B 站搜索/解析并发歌曲入库，目前只能播放数据库中已有 BVID/CID 的歌曲。
- 按 PRD 3.1，下一阶段应实现：B 站关键词/BV 号/视频链接搜索或解析、展示搜索结果（标题/UP 主/封面/时长）、重复歌曲识别、单首/批量添加到音乐库、搜索/添加 UI 与错误状态；添加成功后在音乐库直接播放，播放 URL 仍在播放时解析。
- 详细范围与验收标准见 `docs/ROADMAP.md` 的 Phase 3D；完成后再进入 PRD Phase 4（Windows 集成）与 Phase 5（体验优化）。
- 当前仓库尚无 Git commit，Phase 0–3C 改动等待用户实际运行确认后再提交。
