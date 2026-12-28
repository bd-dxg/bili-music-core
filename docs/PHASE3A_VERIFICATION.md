# Phase 3A 验证报告

日期：2026-12-28
分支：`feat/phase0-tech-verification`（Phase 3A 改动未提交，等待用户确认）
环境：Windows 11 专业版 10.0.26200 x64，rustc/cargo 1.101.0，Slint 1.19.1（backend-winit + renderer-software + accessibility），Visual Studio Build Tools MSVC。

## 1. 完成内容

- 新增完整 Slint 主界面骨架：左侧导航/歌单、中间歌曲列表/搜索/新建歌单、底部固定播放器、播放队列侧栏、新建歌单模态框。
- 新增 `ui/theme.slint`、`ui/types.slint` 与 `ui/components/` 下 9 个组件文件；重写 `ui/main.slint`（1040×700，最小 760×520）。
- 新增 `src/ui/` 模块：模拟数据、`AppState` 状态逻辑、`render` 到 Slint 模型的转换、`UiController` 回调编排、状态单元测试。
- 更新 `src/main.rs` 接入新 UI；移除 Phase 0 `AudioEngine` 实例化与真实播放；保留托盘可调用的 `toggle-play` / `quit-app` 回调与关闭窗口隐藏行为。
- 产出运行截图：`docs/screenshots/phase3a-main.png`；设计说明见 `docs/UI_DESIGN.md`。
- 未修改 `src/audio_core/`、`src/storage/`、`src/music/`、`src/bilibili/`、`src/queue.rs`、`src/tray.rs`、`src/audio.rs`、`Cargo.toml`、`Cargo.lock`。

## 2. 修改文件列表

新增：

- `ui/theme.slint`、`ui/types.slint`
- `ui/components/cover_art.slint`、`search_box.slint`、`controls.slint`、`sidebar.slint`、`song_list.slint`、`song_row.slint`、`bottom_player.slint`、`playlist_dialog.slint`、`queue_panel.slint`
- `src/ui/mod.rs`、`mock.rs`、`state.rs`、`render.rs`、`controller.rs`、`state_tests.rs`
- `docs/UI_DESIGN.md`、`docs/PHASE3A_VERIFICATION.md`、`docs/screenshots/phase3a-main.png`

修改：

- `ui/main.slint`（替换 Phase 0 最小窗口为完整骨架）
- `src/main.rs`（接入 `UiController`，不再启动 Phase 0 本地 WAV 播放）
- `docs/ROADMAP.md`
- `.planning/2026-12-28-phase-3a-ui-skeleton/` 三个计划文件

未修改：`src/audio_core/*`、`src/storage/*`、`src/music/*`、`src/bilibili/*`、`src/queue.rs`、`src/tray.rs`、`src/audio.rs`、`tests/*`、`examples/*`。

## 3. 构建与静态检查

| 命令 | 结果 |
| --- | --- |
| `cargo check` | 通过 |
| `cargo test` | 通过：库单元测试 38 + 主程序 UI 测试 5 + Phase 2 集成测试 16，共 59 passed，0 failed；Phase 1 的 9 项真实音频设备/网络测试按原设计 ignored |
| `cargo clippy --all-targets -- -D warnings` | 通过，无警告 |
| `cargo build --release` | 通过；`target/release/bili-music-core.exe` 15,030,784 字节（约 14.33 MiB） |
| `cargo fmt --all -- --check` | 未通过：存在改动全部来自 Phase 0/1/2 既有基线文件（如 `src/audio_core/*`、`src/bilibili/*`、`src/music/*`、`src/storage/*`、`src/audio.rs`、`tests/common/mod.rs`、`tests/phase2_*.rs` 等）；本阶段禁止修改这些模块，未执行全局格式化。Phase 3A 的 7 个 Rust 文件已通过 `rustfmt --edition 2024 --config skip_children=true --check`。 |
| 新增 UI 单测 | `cargo test --bin bili-music-core`：5 passed（模拟数据完整性、初始视图、导航/搜索过滤、收藏/选歌/新建歌单、4 种播放模式/进度/音量边界） |

Release 运行粗略指标（主窗口打开、模拟数据，PID 19584）：

| 指标 | 值 |
| --- | --- |
| Working Set | 约 31.69 MB |
| Private Bytes | 约 8.22 MB |
| 线程数 | 4 |

## 4. UI 交互验证

验证方式：release 构建（PID 19584）+ 同源码调试构建（`phase3a-run3.exe`，验证复杂输入/列表细节），通过 `cua-driver` 读取 UIA 树、窗口像素点击、UIA `set_value`/前台键盘输入并核对树变化与截图。

| 检查项 | 结果 | 证据/说明 |
| --- | --- | --- |
| Release 构建启动 | 通过 | 窗口标题 `BiliMusic Native`，外框 1042×732（客户区约 1040×700），正常显示，无网络依赖 |
| 主窗口布局/视觉 | 通过 | 截图 `docs/screenshots/phase3a-main.png`：左侧导航/歌单、中间表头与歌曲行、底部固定播放器层级清晰；无文字重叠或裁剪；`···`、红心、封面占位正常显示 |
| 导航切换 | 通过 | 点击“我喜欢的”：标题变为“我喜欢的”、副标题“4 首收藏歌曲”，列表仅 4 首收藏歌曲；点击“音乐库”恢复 10 首 |
| 歌单切换 | 通过 | 调试构建点击“睡前放松”：标题/副标题变为“睡前放松 / 4 首歌曲 · 夜晚循环的安静歌单”，列表显示歌曲 1/3/5/7 |
| 歌曲列表展示 | 通过 | 表头序号/歌曲/时长/收藏/更多与行内容对齐；初始 10 首；滚动区域可容纳超出可视区歌曲 |
| 搜索过滤 | 通过 | 调试构建通过 UIA 设置搜索词“周杰伦”变为“1 首歌曲”且仅剩“晴天”；前台键盘输入“Lemon”正确过滤；清空/切换页面/新建歌单后搜索框恢复占位文字 |
| 歌曲选中 | 通过 | 点击“晴天”行：底部当前歌曲变为“晴天 / 周杰伦 / 4:29”，模拟进度重置 0:00 |
| 收藏切换 | 通过 | 点击歌曲行红心仅切换该行 `♥↔♡`，不触发整行选中；底部收藏状态与当前歌曲一致（逻辑单测覆盖） |
| 新建歌单 | 通过 | 打开“新建歌单”模态框（名称/描述/取消/创建）；输入名称/描述点击“创建歌单”后侧栏新增“发布验证歌单 0 首”，页面切换到该歌单，副标题含描述，空状态提示正确；取消按钮关闭弹窗；弹窗高度已调整，按钮位于卡片内部 |
| 播放/暂停 | 通过 | 点击底部“播放”按钮文本变为“暂停”，再次切换逻辑由单测验证；release 构建截图/树确认 |
| 上一首/下一首 | 通过 | 调试构建点击 `»`：当前歌曲从“晴天”切到“Lemon”；点击 `«` 返回“晴天”；列表循环回绕由单测覆盖 |
| 播放进度 | 通过 | 点击进度条后当前时间由 0:00 变为 2:18（4:29 歌曲），进度条填充同步变化 |
| 音量 | 通过 | 点击音量条后 70% → 51%，填充同步变化 |
| 播放模式切换 | 通过 | 点击模式按钮“列表循环” → “随机播放”；4 种模式循环顺序与单测断言一致 |
| 播放队列面板 | 通过 | release/调试构建点击“队列”打开右侧“播放队列”面板（292px），显示 10 首歌曲、当前曲目高亮“播放中”，点击关闭恢复；队列项点击切换当前歌曲由同一回调与单测覆盖 |
| 最小窗口尺寸与缩窄布局 | 部分验证 | Slint `min-width: 760px; min-height: 520px` 已写入并生成最小约束；以 762×552 外框（客户区约 760×520）检查布局：侧栏/内容/播放器无重叠错位，歌单列表可滚动。说明：程序化 `SetWindowFrame` 可绕过系统约束强制到 600×400；真实鼠标拖拽的最小尺寸限制未做自动化验证，建议手动拖动窗口边缘确认 |
| 不引入禁止技术栈 | 通过 | Cargo.toml/依赖未变化；无 Tauri/Electron/WebView2/Chromium/Node；Slint 保持 software renderer |
| Phase 0/1/2 回归 | 通过 | 原有库单测 38 项、Phase 2 集成测试 16 项全部通过；Phase 1 忽略测试保持原状态 |

### 人工验证步骤（最小尺寸拖拽）

1. `cargo run --release` 启动主窗口。
2. 鼠标拖动窗口右下角向内缩小，确认窗口宽度停在约 760px、高度停在约 520px，不能继续缩小。
3. 在该尺寸下确认导航、歌曲列表滚动、搜索框、底部播放器控件仍可见可点击。

## 5. 代码审查

按 `code-review-expert` 流程审查 Phase 3A 的 Rust 状态层/入口改动（`src/ui/*.rs`、`src/main.rs`）：

- **P0/P1/P2**：无阻塞项。审查发现并修复 1 处 P2 级潜在风险：`UiController::update` 原先在持有 `RefCell` 可变借用期间调用 Slint 属性设置器，改为先修改状态、释放可变借用，再以不可变借用执行 `sync`。
- **P3/说明**：`src/main.rs` 保留 `#[allow(dead_code)] mod audio;` 仅为维持 Phase 0 `src/audio.rs`/`hound` 不变且不产生未使用依赖告警，不实例化、不播放；模拟搜索为 10 首内存线性匹配；空歌单名关闭弹窗不创建（已在 `docs/UI_DESIGN.md` 记录）；Phase 3A 7 个 Rust 文件已通过 rustfmt 检查，仓库基线格式化问题不归本阶段改动。
- 已执行 `rustfmt` 仅作用于 Phase 3A 改动的 7 个 Rust 文件，未触碰 `src/audio.rs` 等禁止修改文件。

## 6. 已知问题

1. 仅模拟数据与模拟播放状态，不接真实音乐库/网络/音频；重启恢复初始模拟数据。
2. 最小窗口真实拖拽限制需人工确认（见上）。
3. `cargo fmt --all -- --check` 仍因 Phase 0/1/2 既有文件未格式化而失败，等待后续明确授权统一格式化。
4. 新建歌单空名称时弹窗关闭且不创建，未显示错误提示。
5. 媒体符号字体兼容已用 `«` / `播放`/`暂停` / `»` 与 `···` 规避。
6. 测试过程中产生的临时可执行副本与截图位于 `target/`（如 `phase3a-run*.exe`、调试截图），不进入版本控制；如仍有旧测试实例窗口，请在确认用途后手动关闭，最终验收实例为 `target/release/bili-music-core.exe`。

## 7. 构建/验收结论

主窗口可正常启动并离线展示完整基础布局；12 项原型交互全部实现并通过自动化 UIA/像素点击验证（其中最小窗口拖拽限制待人工确认）；不依赖网络和数据库；未修改 Phase 0/1/2 已验收核心模块；测试与 Clippy 通过；文档已更新。Phase 3A 可交付，等待用户确认后提交并决定是否进入 Phase 3B。
