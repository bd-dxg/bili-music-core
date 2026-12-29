# Phase 7 验证记录：内存优化与 1 小时快速浸泡

## 范围与用户决策（2026-12-29）

- 按 ROADMAP 最后一项“内存优化与 8 小时稳定性/性能测试”推进。
- 用户决策 1：保留 SMTC 启动即初始化，不采用“首次播放前不初始化 SMTC”方案（实测可让空闲 Working Set 降约 8MB，但首次播放前键盘媒体键/系统媒体卡片不可用）。
- 用户决策 2：稳定性测试先执行 1 小时快速浸泡，8 小时长测留待后续另行执行（复用 `scripts/soak.ps1` / Dagu 工作流 `bili-soak`）。

## 优化内容

1. **release 构建配置**（`Cargo.toml` 新增 `[profile.release]`）：`lto = true`、`codegen-units = 1`、`strip = true`。可执行文件由 `23,926,272` 字节降至 `20,678,656` 字节（-3.25MB）；首次全量 release 构建约 7 分 37 秒，后续单文件增量构建约 3～4 分钟。
2. **后台 worker 懒初始化**：
   - `src/ui/search_worker.rs`：首次搜索时才创建 Tokio current-thread runtime 与 `BilibiliClient`。
   - `src/ui/cover_worker.rs`：首次封面请求时才创建 Tokio runtime、reqwest Client 与封面缓存目录。
   - `src/cache/worker.rs` / `src/cache/worker_state.rs`：B 站解析客户端改用 `OnceLock` 懒初始化；缓存下载用的 reqwest Client 在 `start_jobs` 遇到非空下载队列时才创建（本地缓存默认关闭时不再启动相关客户端）。
3. **消除空闲/暂停定时轮询**：
   - `src/playback/worker.rs`：仅“播放中”或存在恢复任务（`pending_recovery` / `recovery_watch`）时使用 100ms `recv_timeout` 驱动 tick；空闲与暂停时阻塞 `recv()` 等待命令，命令处理后仍立即调用 `poll()`。
   - `src/cache/worker.rs`：没有排队或进行中的下载任务时阻塞 `recv()`，有任务时保持 100ms tick 回收/启动下载。
4. **封面缓存收敛**：`src/ui/cover.rs` 的 UI 线程 `IMAGE_CACHE` 上限由 `MAX_COVER_IMAGES * 2`（600 张）收敛为 `MAX_COVER_IMAGES`（300 张），与解码像素缓存（300 张）一致；最坏两处合计由约 90MB 降至约 60MB（单张 160×160 RGBA 约 100KB），同时不降低超过 128 首已加载歌曲时的既有阈值，避免频繁淘汰/重新请求封面。
5. **文件拆分**：`src/playback/worker.rs` 超 300 行，按职责拆出 `src/playback/worker_control.rs`（幂等播放/暂停/切换、停止、Seek），`worker.rs` 217 行、`worker_control.rs` 91 行，全部 `.rs`/`.slint` 文件 ≤300 行。
6. **浸泡测试脚本**：新增 `scripts/soak.ps1`（约 240 行）：复制临时 `LOCALAPPDATA`、启动 release、用 cua-driver 点击音量条最左端静音并校验 `0%`、全局热键 `Ctrl+Alt+P` 开始播放并校验 `暂停`、按间隔采样 WS/Private/Commit/线程/句柄/CPU 到 CSV、结束时核对仍在播放并保存截图、仅停止本脚本启动且路径匹配的进程、默认清理临时配置目录。配套 Dagu 工作流 `bili-soak`（参数 `duration_minutes` / `interval_seconds` / `out_csv` / `profile_root`）。

## 内存与性能测量（release，临时 LOCALAPPDATA，窗口打开）

测量方式：复制本机 `%LOCALAPPDATA%\BiliMusicNative` 到临时目录；`GetProcessMemoryInfo` / `Get-Process` 读取 Working Set、Private Bytes、线程数。Working Set 包含 Windows 共享系统 DLL 页；Private 为进程私有提交。

| 场景 | 优化前（`e20f68f`，23,926,272 字节） | 优化后（20,678,656 字节） |
| --- | --- | --- |
| 启动后空闲 | WS 49.44MB / Private 9.95MB / 线程 20 | WS 47.94MB / Private 9.80MB / 线程 20（启动期，随后回落） |
| 空闲稳定（窗口打开） | WS 49.4～50.8MB / Private 9.9～10.1MB / 线程 12 | WS 约 47～49MB / Private 约 9.8MB（其中 `Working Set Private` 约 8.3～8.9MB） |
| 播放中（真实 B 站流） | WS 59.44～59.54MB / Private 13.92～13.96MB / 线程 24～28 | WS 58.08MB / Private 14.21MB / 线程 30 |
| 暂停 / 隐藏空闲 CPU | 播放 worker 100ms 轮询常驻 | 阻塞等待命令；隐藏暂停后线程 CPU 增量接近 0 |
| 封面缓存最坏占用 | 像素 300 张 + UI 图像 600 张（约 90MB） | 像素 300 张 + UI 图像 300 张（约 60MB） |

说明与对照：
- 空闲 WS 中约 39MB 为 Windows 共享系统模块页（含 Smtc/WinRT/系统媒体、Slint accessibility 的 `uiautomationcore`、字体渲染等），不是 Rust 堆增长；应用 Private 约 9.8MB，低于 PRD “空闲 20MB 左右”的私有内存目标。
- 实验（未采用）：临时跳过 `smtc::init` 后空闲 WS 41.2MB / Private 9.12MB / 加载模块 61 个（原 80 个，`OneCoreUAPCommonProxyStub` 等不再加载）；因用户选择保留首次播放前媒体键能力而未采用。
- 播放时新增约 12 个线程来自首次 `AudioEngine::new()`（CPAL/WASAPI 输出线程、`audio-control`、Tokio runtime、解码/网络等），暂停后保留；播放 CPU 采样约 1.5～3%（按单核占比计），主要来自解码/网络/音频回调。
- Working Set 仍高于 PRD“30MB 左右 / 播放 30～50MB”的初步软目标，主要原因是 Windows 共享模块页与 SMTC；按用户决定不以牺牲功能换取该指标。

## 1 小时快速浸泡测试

执行方式：Dagu 工作流 `bili-soak`（run `035NAklGYG9yVYg8Axhkkb`），临时配置、0% 静音、循环播放真实 B 站音源（9:24 歌曲，列表循环约 6 次切歌重解析），每 60 秒采样一次，时长 60 分钟；结束后脚本核对仍在播放并保存截图，自动停止实例并清理临时配置目录。

结果（CSV：`.planning/2026-12-29-memory-stability/soak-1h.csv`，60 个样本，覆盖 0～3541 秒）：

| 指标 | 最小值 | 最大值 | 平均值 | 首 5 样本均值 | 末 5 样本均值 | 变化 |
| --- | --- | --- | --- | --- | --- | --- |
| Working Set | 57.777MB | 59.262MB | 58.67MB | 58.02MB | 59.12MB | +1.10MB |
| Private | 13.684MB | 15.168MB | 14.50MB | 13.90MB | 15.10MB | +1.19MB |
| 线程 | 19 | 30（启动瞬间） | 20.6 | - | - | 稳定后 19～24 |
| CPU（每分钟单核占比） | 1.172% | 3.202% | 2.276% | - | - | - |

分析：
- 1 小时内总波动范围约 1.5MB（WS 57.78～59.26MB，Private 13.68～15.17MB），期间在 15/25/29/49 分钟出现回落，无切歌边界阶跃式增长；属于小幅波动/缓慢上漂，未见快速或持续性泄漏。
- 未观察到崩溃、播放中断或句柄/线程持续增长；结束时仍处于播放状态（`暂停` 校验通过）。
- 该次 1 小时浸泡运行在审查前构建的同一优化 release 上；审查后仅调整封面缓存上限 300 与职责拆分，逻辑等价，另用最终 release（01:02:45 构建，20,678,656 字节）重跑 1 分钟冒烟测试（见下）。
- 由于本轮只按用户选择执行了 1 小时快速浸泡，**8 小时连续播放“无明显内存增长”验收项尚未完成**，需后续使用同一脚本执行：
  `pwsh -NoProfile -File scripts/soak.ps1 -DurationMinutes 480 -IntervalSeconds 300 -OutCsv .planning/2026-12-29-memory-stability/soak-8h.csv`
  或通过 Dagu `bili-soak` 参数 `duration_minutes=480 interval_seconds=300` 执行。

## 最终 release 冒烟复验

- 构建：`cargo build --release` 通过，20,678,656 字节，2026-12-30 01:02:45。
- Dagu 1 分钟冒烟（run `035NCQwDeqrYXeQKvMWntm`，间隔 15 秒，输出 `.planning/2026-12-29-memory-stability/soak-final-smoke.csv`）：`muted=True`、`playing=True`；4 个样本 WS 58.730～58.836MB（均值 58.79）、Private 14.078～14.328MB（均值 14.23）、线程 32→24；结束仍在播放（结束 WS 58.703MB / Private 14.039MB / 线程 24），实例 pid=8980 已停止、临时配置目录已清理（详见 CSV 与 Dagu 日志）。

## 自动化验证与 code-review-expert

- `cargo test`：lib 117 passed、bin 109 passed，集成测试全部通过。
- `cargo clippy --all-targets -- -D warnings` 通过；改动文件 rustfmt 检查通过；全部 `.rs`/`.slint` 文件 ≤300 行。
- `code-review-expert` 审查：
  - P2：`cover.rs` 上限 128 会令已加载超过 128 首歌曲时在事件触发下反复淘汰/重新请求封面；已改为像素/UI 统一 300 张（原 300/600），保留既有阈值并去掉 UI 双倍缓存。
  - P3：`scripts/soak.ps1` 缺少 cua-driver 预检；已加启动前检查，缺失即报错终止。
  - 其余检查无 P0/P1：`OnceLock` 懒初始化线程安全、缓存队列错误路径只清空队列、播放 worker 阻塞后命令处理结束仍调用 `poll()`、SQL 参数化、无新增敏感日志/路径。
  - 最终复审 `worker.rs` / `worker_control.rs` / `cover.rs`：无新增问题；已记录残留风险（暂停时设备拔插错误延后到下次用户操作上报；UI 图像缓存淘汰边界无独立单测）。

## 修改文件列表

- `Cargo.toml`：新增 `[profile.release]`（LTO / codegen-units=1 / strip）。
- `src/ui/cover.rs`：UI 图像缓存上限由 600 收敛为 300，更新注释。
- `src/ui/cover_worker.rs`：封面 Loader 懒初始化。
- `src/ui/search_worker.rs`：搜索 Source 懒初始化。
- `src/cache/worker.rs`：懒解析器 + 空闲阻塞等待 + 移除启动期下载客户端创建。
- `src/cache/worker_state.rs`：下载客户端懒创建、`has_pending_work`。
- `src/playback/worker.rs`：空闲/暂停阻塞等待、`needs_tick`、拆出控制模块引用。
- `src/playback/worker_control.rs`（新增）：播放/暂停/切换、停止、Seek。
- `scripts/soak.ps1`（新增）：浸泡测试启动、静音、播放、采样、汇总与清理。
- 文档：`docs/PHASE7_VERIFICATION.md`（本文件）、`docs/ROADMAP.md`。

## 待办与限制

- **8 小时长测未执行**（用户要求后续另行执行）；1 小时浸泡存在约 +1.1MB 的缓慢上漂（波动范围约 1.5MB），需 8 小时数据确认是否进入平台期。
- 空闲 Working Set 约 47～49MB、播放约 58～59MB，高于 PRD 的 30MB / 30～50MB 初步软目标；Private 约 9.8MB（空闲）/14MB（播放），满足 PRD 私有内存目标；差距主要来自系统共享模块页（SMTC/WinRT/accessibility 等）。
- 暂停期间不轮询引擎状态，若暂停时音频设备被拔插，错误在下一次用户操作（恢复/切歌等）后的 `poll()` 中上报。
- 封面实际是像素缓存 + `slint::Image` 缓存双份（上限各 300 张，最坏约 60MB）；当前未做单份化重构。
- 本地缓存默认关闭场景下已不创建缓存下载客户端；开启缓存后的长期浸泡未单独长测。
- 已提交 `170496f` 并快进合并到 `main`（本仓库无远端，未 push/PR）。
