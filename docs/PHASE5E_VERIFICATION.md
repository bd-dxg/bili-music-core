# Phase 5E 验证记录：播放历史、播放位置恢复与设置页

## 范围与用户决策（2026-12-29）

- 播放历史：侧边栏新增「最近播放」视图，保留最近 200 条，支持搜索过滤、双击播放、确认清空；删除歌曲后历史随外键级联移除。
- 播放位置恢复：启动恢复上次歌曲与播放位置并保持暂停，点播放从原位置继续；音量、播放模式、上次播放队列会话持久化。
- 设置页：关闭窗口行为（最小化到托盘 / 直接退出）、开机启动、音量与播放模式持久化说明、全局热键自定义（固定 Ctrl+Alt，仅自定义按键）。
- 用户明确维持：不做歌词；不做软件内快捷键，只做全局快捷键。

## 实现摘要

- 数据库迁移 v3：新增 `playback_history` 表与 `played_at` 索引；settings 表新增偏好与会话键（音量、播放模式、关闭行为、开机启动、热键 JSON、队列 id 数组、当前索引、位置）。
- 仓储/服务：`repositories/settings.rs` 通用键值仓储，`repositories/history.rs` 与 `PlaybackHistoryService`（upsert、200 条裁剪、列表、清空），`PreferencesService` 偏好读写与 `PlaybackSession` 会话读写（非法值回落默认、索引对齐）。
- 播放恢复：新增 `PlaybackCommand::PlayQueueAt` 从指定位置开始播放；UI 仅在启动时恢复展示与待续播位置，不自动播放；进度事件按位置差 ≥5 秒或状态变化/切歌/暂停/停止保存会话；退出前保存当前进度。
- 播放历史：播放事件在歌曲开始播放/切歌时记录（去重更新 `played_at`），清空历史需确认。
- 设置弹窗：`ui/components/settings_dialog.slint`（`hotkey_row.slint`、`hotkey_capture.slint`），侧边栏底部「设置」入口；关闭行为按设置执行 `hide` 或退出事件循环；开机启动读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `BiliMusic Native` 值（带双引号 exe 路径）。
- 全局热键：`HotKeyConfig` 配置化（默认 Ctrl+Alt+P / ← / → / H），启动按配置注册，运行时 `UpdateHotKeys` 注销旧注册并按新配置注册，冲突/失败通过事件回传设置弹窗提示，支持恢复默认。

## 自动化验证

- `cargo test`：lib 106 passed、bin 91 passed，其余集成测试全部通过（总计无失败）。
- 说明：既有缓存测试 `cache::worker_tests::worker_retries_interrupted_stream_with_range_and_commits` 在并行全量跑时偶发失败（历史已知本地 HTTP 时序问题），本次未修改 cache 模块；单独重跑与末次全量均通过。
- `cargo clippy --all-targets -- -D warnings` 通过。
- `cargo build --release` 通过（23,230,464 字节）。
- `code-review-expert` 审查并修复：恢复会话重复歌曲 id 索引错位、`load_session` 非法 id 导致索引错位、`save_session` 过滤导致索引错位、设置捕获面板溢出弹窗；拆分超 300 行新增/修改文件（`model_workers`、`play_mode`、`service_history`、`controller_hooks`、`playback_events`、`preferences_session` 等）。

## 实机验证（临时 LOCALAPPDATA + cua-driver，release）

- 设置弹窗打开与显示项正常；热键 Ctrl+Alt+P 改为 Ctrl+Alt+K 生效并显示；重复按键提示“该按键已被其他全局热键占用”；点击方向键按钮可设置；恢复默认热键恢复原组合。
- 开机启动：开启后 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 写入 `BiliMusic Native` = 带引号的 exe 路径，关闭后值删除。
- 搜索添加《夜航星》后双击播放，进度正常推进；侧边栏「最近播放」显示历史记录；清空历史确认后进入空状态。
- 关闭窗口行为设置为「直接退出」后点击标题栏关闭按钮，进程退出；默认「最小化到托盘」行为保持隐藏到托盘。
- 重启后恢复上次歌曲与 0:29 位置并保持暂停（播放按钮显示“播放”），点播放从 0:29 继续推进。
- 临时数据库、临时目录与测试进程均已清理。

## 用户确认

- 用户实机确认：除开机启动外其余功能均 OK；**开机启动未由用户测试重启自启**（仅助手验证注册表写入/删除）。部分 UI/UX 问题按用户要求后续再处理。

## 已知限制与后续

- 开机启动重启自启尚未由用户实测；如需验证，可在设置中开启后重启系统确认自动启动，并再次关闭清理注册表项。
- 已按职责拆分 `ui/main.slint`（596→296 行）：`app_shell.slint`（主布局）、`header_bar.slint`（页头）、`library_dialogs.slint` 与 `utility_dialogs.slint`（弹窗层），全部 `.slint` 文件 ≤300 行。
- 拖动音量条会逐次写单行 settings 表（当前数据量下风险低）；关闭行为保存失败时界面状态未回滚（边缘情况）。
- 队列编辑、歌单排序、批量操作与内存/8 小时稳定性为下一阶段。

## 文档同步

- `docs/ROADMAP.md`：更新当前仓库状态、Phase 5E 章节与后续顺序。
- `docs/DATABASE.md`：补充迁移 v3、`playback_history` 表、settings 新键与仓储/服务边界。
- `docs/UI_DESIGN.md`：新增 Phase 5E UI 更新章节。
