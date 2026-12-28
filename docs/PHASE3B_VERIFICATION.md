# Phase 3B 验证报告：真实音乐库集成

日期：2026-12-28
分支：`feat/phase3b-library-integration`（改动未提交，等待用户确认）
环境：Windows 11 x64，rustc/cargo 1.101.0，Slint 1.19.1（backend-winit + renderer-software + accessibility），SQLite bundled（rusqlite 0.44.0）。

## 1. 完成内容

- 将 Phase 3A 的模拟数据替换为真实 SQLite/MusicService 数据，正式运行不再包含模拟歌曲或模拟歌单。
- 新增单线程后台 Service worker：UI 线程只处理 Slint 状态与回调，数据库打开、迁移、查询、写入都在后台线程执行，结果通过 `slint::invoke_from_event_loop` 回到 UI 线程。
- 接入音乐库、收藏、歌单、歌单歌曲增删、歌曲删除及持久化；启动失败时展示清晰错误，不静默退回模拟数据。
- 新增歌单编辑/删除确认、歌曲操作、删除歌曲确认、添加歌曲多选弹窗，以及统一错误提示条和加载/空状态。
- 新增 UI Controller 到真实 Service 的集成测试（独立临时/内存数据库）。
- 未修改 `src/storage/`、`src/music/`、`src/audio_core/`、`src/bilibili/`、`src/queue.rs`、`src/tray.rs`；未接 AudioEngine/B 站搜索；未新增依赖；未提交 Git commit。

## 2. 文件变更

新增：

- `src/ui/model.rs`、`error.rs`、`service.rs`、`service_query.rs`、`worker.rs`
- `src/ui/actions.rs`、`dialogs.rs`、`events.rs`、`playlist_events.rs`
- `src/ui/render_text.rs`、`render_apply.rs`、`bindings.rs`、`dialog_bindings.rs`
- `src/ui/test_support.rs`、`library_tests.rs`、`favorite_tests.rs`、`playlist_tests.rs`、`playlist_song_tests.rs`、`persistence_tests.rs`、`error_tests.rs`
- `ui/components/confirm_dialog.slint`、`song_actions_dialog.slint`、`add_songs_dialog.slint`
- `docs/PHASE3B_VERIFICATION.md`
- `.planning/2026-12-28-phase-3b-library-integration/{task_plan,findings,progress}.md`

修改：

- `src/main.rs`：启动窗口与 loading 状态，事件循环启动后启动真实音乐库 worker。
- `src/ui/{mod,controller,state,render,state_tests}.rs`：接入真实数据、状态、渲染与测试。
- `ui/main.slint`、`ui/types.slint`
- `ui/components/{sidebar,song_list,song_row,playlist_dialog,queue_panel}.slint`
- `docs/UI_DESIGN.md`、`docs/ROADMAP.md`

删除：

- `src/ui/mock.rs`（模拟歌曲/歌单正式退役，测试全部改用真实 Service 独立数据库）。

## 3. 真实数据接入架构

```text
Slint UI
   ↓ user callbacks / in-out properties
UiController（UI 线程）
   ↓ WorkerCommand（mpsc）
LibraryWorker（单个后台线程，独占 MusicService）
   ↓ LibraryService / FavoriteService / PlaylistService
   ↓ Repository（参数化 SQL）
SQLite（%LOCALAPPDATA%\BiliMusicNative\library.db）
   ↑ WorkerEvent
slint::invoke_from_event_loop
   ↓
AppState → render::snapshot → MainWindow 属性/ModelRc
```

启动流程：

1. 创建 `MainWindow`、`UiController`，绑定回调并同步初始 loading 状态。
2. 显示主窗口与托盘；用一次性 Timer 在事件循环启动后调用 `UiController::start()`。
3. worker 线程调用 `MusicService::open_default()`（`%LOCALAPPDATA%\BiliMusicNative\library.db`，自动建目录、执行迁移，不覆盖已有数据库）。
4. 打开成功后加载初始音乐库与歌单，发送 `Initialized`；失败发送 `Fatal`。
5. UI 收到 `Fatal` 后展示“音乐库无法加载 + 明确中文原因”，并阻止后续数据库操作；不显示模拟数据。

Service/UI 边界：

- Slint 组件不接触 Repository、Database 或 MusicService。
- `AppState` 只保存当前视图/搜索/分页/歌单导航缓存及临时 UI 状态；持久化数据全部以 Service/数据库返回为准。
- 命令/事件携带递增 token；搜索、导航、弹窗候选等旧响应会被丢弃，避免过期结果覆盖新状态。
- 后台线程失败或数据库不可用时不会崩溃，UI 展示错误提示。

## 4. 已实现功能

- 音乐库：真实歌曲列表（标题/作者/时长/收藏/数量）、空状态、FTS5/LIKE 服务搜索、每页 100 首“加载更多”。
- 收藏：歌曲行/底部红心添加与取消收藏；以数据库为准；收藏页与当前视图同步；失败时重新加载真实状态并保留错误提示。
- 歌单：加载全部歌单与歌曲数量；新建（空名称拒绝并保持弹窗）、重命名（保留 ID）、删除确认（正在查看时自动回音乐库）；查看详情；多选添加歌曲（按候选显示顺序追加、重复歌曲由 Service 约束整批拒绝）；从歌单移除（不删歌曲、不影响收藏）；按 position 顺序展示。
- 歌曲删除：操作确认；Service 级联清理收藏/歌单关联并重排 position；界面刷新当前视图、收藏页、歌单计数与当前歌曲状态。
- 搜索：200ms 单次 Timer 防抖，清空恢复完整列表；音乐库直接调用 `LibraryService::list_songs(keyword, ...)`，不在 UI 重写 FTS5/LIKE。
- 误差处理：统一顶部提示条（错误/成功，可关闭）、弹窗内错误文本、加载/加载更多/空数据状态；日志保留详细 `MusicError`，界面只显示简短中文。

## 5. 数据刷新策略

| 操作 | 刷新内容 |
|---|---|
| 收藏/取消收藏 | 更新当前视图歌曲与播放器收藏状态；收藏页重新加载；失败重载当前视图 |
| 创建歌单 | 更新歌单导航并加载歌单列表；切换到新歌单并加载详情 |
| 重命名歌单 | 更新歌单导航与当前标题；重新加载歌单列表 |
| 删除歌单 | 重新加载歌单列表；若正在查看则回音乐库并加载 |
| 添加歌单歌曲 | 重新加载当前歌单详情与歌单计数 |
| 移除歌单歌曲 | 更新当前歌单详情与歌单计数；不触碰音乐库/收藏 |
| 删除歌曲 | 本地立即移除当前项并刷新当前视图；重新加载歌单计数；收藏页若打开则刷新 |
| 搜索/导航/加载更多 | 递增 token 重新加载当前视图；旧响应丢弃 |

## 6. 线程与性能

- 单个后台线程串行处理数据库命令；UI 线程只做状态转换与 Slint 属性更新，不在回调内直接访问 SQLite。
- 搜索使用 Slint 单次 Timer 防抖 200ms，无周期性轮询。
- 未接入音频引擎，不存在 CPAL 回调内数据库操作。
- 主列表/收藏每页 100 首；歌单在 worker 取回后按 position 顺序在 UI 适配层分页切片；避免一次向 Slint 推送超大模型。
- 加载收藏 ID / 歌单计数存在少量 worker 侧辅助查询（无 UI 阻塞）；大歌单/大收藏规模下的进一步优化记录在已知问题。

## 7. 错误处理

- 数据库无法打开/迁移失败：worker 发送 `Fatal`，UI 顶部错误条 + 空状态“音乐库无法加载”，不退回模拟数据。
- 数据库读写失败：记录完整错误日志，UI 映射为“音乐库读写失败/音乐库正忙，请稍后重试”等短中文。
- 歌曲/歌单不存在、重复添加、空歌单名、非法顺序等 `MusicError` 均映射为可理解中文提示。
- 新建/重命名失败时保持弹窗与用户输入；收藏失败后按 Service 实际状态重载当前视图；删除失败刷新真实列表。
- 后台线程创建失败与事件投递失败已显式处理/日志记录。

## 8. 自动化验证

| 命令 | 结果 |
|---|---|
| `cargo check` | 通过 |
| `cargo test` | 通过：库单元测试 38 + 二进制 UI/集成测试 27 + Phase 2 集成测试 16，共 81 passed，0 failed；Phase 1 9 项设备/网络测试保持 ignored |
| `cargo clippy --all-targets -- -D warnings` | 通过，无警告 |
| `cargo build --release` | 通过；`target/release/bili-music-core.exe` 17,695,232 字节（约 16.88 MiB） |
| `cargo fmt` 检查 | 本阶段 `src/ui/*.rs` 与 `src/main.rs` 已 rustfmt 干净；`cargo fmt --all -- --check` 仍因 Phase 0/1/2 既有基线文件未格式化而失败（未修改这些文件） |

新增 27 项 UI 集成/状态测试覆盖：

- 音乐库：空库展示、多首歌曲字段与收藏标记、搜索与清空恢复、分页加载更多、删除更新列表/收藏/歌单。
- 收藏：添加/取消、收藏页刷新、重新加载状态、删除歌曲后收藏页更新、写入失败保持真实状态。
- 歌单：创建、空名称拒绝并保持弹窗、重命名保持 ID、删除确认与回退、多选添加顺序、重复批量添加整批拒绝、移除仅解除关联、删除歌曲后顺序与计数。
- 持久化：临时文件数据库创建歌曲/收藏/歌单/歌曲顺序后重开验证。
- 错误处理：数据库打开失败、读/写失败、不存在歌曲/歌单、后台线程命令处理。

## 9. 手工界面验证（cua-driver，临时 LOCALAPPDATA 数据库）

使用独立临时 `LOCALAPPDATA`（不触碰真实用户数据库）预置 5 首歌曲、2 个收藏、1 个歌单，release 构建验证：

- 音乐库启动显示真实 5 首歌曲、数量与红心，无模拟歌曲。
- 搜索“周杰伦”显示 1 首；清空搜索恢复 5 首。
- 查看歌单“睡前放松”：显示 3 首且顺序为晴天 → Lemon → 夜航星，副标题含描述。
- 取消晴天收藏后进入“我喜欢的”显示 1 首收藏（夜航星）。
- 新建歌单空名称提交被拒绝，弹窗保留并显示“歌单名称不能为空”；输入名称/描述成功后创建并进入空歌单。
- 添加歌曲多选（起风了、Lemon）成功，提示已添加 2 首，歌单按选择顺序展示。
- 编辑歌单名称成功且歌单 ID 不变；从当前歌单移除 Lemon 仅移除关联，歌曲仍在音乐库。
- 删除歌曲“起风了”出现确认弹窗，确认后歌单清空、计数更新、音乐库剩 4 首、收藏保留。
- 删除歌单出现确认弹窗，确认后自动返回音乐库，导航刷新。
- 退出后重新启动同一临时数据库，仍显示 4 首歌曲、夜航星收藏、睡前放松 3 首，验证重启持久化。
- 使用全新空临时 `LOCALAPPDATA` 启动：显示“0 首歌曲”“音乐库还是空的”，确认正式运行无模拟数据；测得 Working Set 约 31.49 MB、Private 约 7.40 MB、线程 11。
- 最终构建再次验证新建歌单弹窗取消按钮可用（模态遮罩未拦截交互）。

未手工自动化的部分：超过 100 首的“加载更多”按钮点击（由自动化测试覆盖）；数据库打开失败的界面提示（由自动化测试覆盖）；最小窗口拖拽限制沿用 Phase 3A 待人工确认；超过 500 首音乐库时添加歌曲弹窗的翻页/搜索（已知限制）。

## 10. 代码审查（code-review-expert）

已按 `code-review-expert` 流程加载 SOLID、安全可靠性、代码质量与移除计划检查表，审查 Phase 3B 全部当前改动（仓库尚无提交，git diff 为空，实际审查范围为 `src/ui/`、`ui/`、`src/main.rs` 当前文件内容）：

- **P0/P1**：未发现阻塞项；数据库访问均在 worker 线程，SQL 全部集中在 Phase 2 Service/Repository，未引入注入路径或敏感信息泄漏；命令 token 与事件驱动避免轮询。
- **P2（已修复）**：后台线程创建失败原先被吞掉导致 UI 可能永久 loading；新增 `LibraryWorker::is_alive` 与 controller fatal 状态处理。
- **P3（已修复）**：`invoke_from_event_loop` 投递失败原先静默忽略，现记录日志；重复的 notice 清理方法合并为 `clear_notice`；`state.rs` 控制在 300 行内并完成文件拆分。
- **P2（已知限制/后续）**：添加歌曲弹窗最多加载最近 500 首，尚未提供弹窗内搜索/翻页；`main.slint` 408 行超出 300 行建议值（Phase 3A 主布局 + 四个弹窗挂载）；`load_playlists` 与收藏全量 ID 查询在极大歌单/收藏规模下可进一步批量化。均不影响当前阶段验收，已记录到后续计划。

## 11. 已知问题

1. 添加歌曲弹窗仅加载最近 500 首歌曲，无弹窗内搜索/分页；后续可接入分页或复用音乐库搜索。
2. 收藏页/歌单页搜索因 Phase 2 Service 没有对应 keyword 接口，由 UI 适配层对 Service 返回数据做本地过滤；音乐库搜索仍走 Service FTS5/LIKE。
3. `main.slint` 408 行，超过单文件 300 行约定，后续可按 header/notice/dialog layer 拆分。
4. 后台 loading 状态较简洁，未做复杂骨架屏或按钮级禁用动画。
5. `cargo fmt --all -- --check` 仍受 Phase 0/1/2 既有未格式化文件影响，本阶段未改动这些文件。
6. 最小窗口拖拽限制仍需人工确认（Phase 3A 遗留）。
7. 队列面板仍展示当前视图歌曲的临时队列，真实播放队列留待 Phase 3C。

## 12. Phase 3C 建议范围

1. 接入 `AudioEngine` 与 `PlaybackQueue`：真实播放、暂停、上一首/下一首、Seek、音量、进度回调、自动下一首与队列同步。
2. 播放状态与真实队列模型化，替换当前临时模拟播放字段；保持音频回调线程不接触 SQLite/UI。
3. 将本地歌曲与 B 站播放 URL 解析接入队列播放，处理 URL 过期/失败提示。
4. UI 侧补齐添加歌曲弹窗搜索/分页、歌单歌曲排序调整入口与当前列表虚拟化/ListView 评估。
