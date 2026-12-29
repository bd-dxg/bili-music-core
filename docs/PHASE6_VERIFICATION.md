# Phase 6 验证记录：队列编辑、歌单拖拽排序与全局多选

## 范围与用户决策（2026-12-29）

- 歌单歌曲排序：用户明确选择**拖拽排序**（`≡` 手柄拖动），不采用上下移/排序菜单。
- 后续追补（用户反馈音乐库/我喜欢的拖不动）：用户明确选择**音乐库与「我喜欢的」也支持拖拽自定义顺序**；默认仍按添加时间/收藏时间倒序，首次拖动后保存该视图的自定义顺序（settings 键 `library_custom_order` / `favorites_custom_order`），重启保持；新增歌曲或新收藏排在自定义顺序之前（按默认顺序）；搜索中、批量模式与「最近播放」不启用拖拽。
- 批量操作：用户明确选择**全局多选**，覆盖音乐库、「我喜欢的」、「最近播放」与歌单视图；批量动作包括「加入播放队列」「下一首播放」，歌单视图额外提供「从歌单移除」（确认后执行）。
- 队列编辑：用户明确选择**完整编辑入口**——队列面板行内上移/下移/移除、顶部清空（确认），以及歌曲操作菜单的「加入播放队列」「下一首播放」。

## 实现摘要

- 队列核心：`PlaybackQueue` 新增 `insert_next`（插入当前之后，无当前时插到开头）与 `move_item`（同步当前索引、随机模式重建）；`PlaybackCommand` 新增 `QueueEnqueue`、`QueueInsertNext`、`QueueRemove`、`QueueMove`、`QueueClear`；播放 worker 处理编辑命令并广播 `Queue` 快照，移除当前项时切到下一首或停止，暂停状态移除当前项后保持新曲目暂停。
- 队列面板与歌曲菜单：`QueueItem` 增加 `index`；`QueuePanel` 行内增加 ↑ / ↓ / × 图标按钮，顶部「清空」`ConfirmAction::ClearQueue`；歌曲操作弹窗新增「加入播放队列」「下一首播放」；队列清空后写入空会话，避免下次启动恢复旧队列。
- 全局多选：`AppState.bulk_mode` + `bulk_selected`；头部「批量操作/完成」、批量操作条（已选 N 首、加入播放队列、下一首播放、从歌单移除、清空选择）；批量模式下歌曲行显示勾选框并点击切换选中；切视图、删除歌曲、视图重载时清理选中；歌单内批量移除经确认弹窗后调用新增的 `PlaylistService::remove_songs_from_playlist`（事务）。
- 歌曲/歌单拖拽：`ui/components/app_shell.slint` 对歌单详情页、音乐库、「我喜欢的」（无搜索词时）启用拖拽；每行左侧显示加宽拖动手柄（三条横条），也可直接在行内按住拖动（移动超过 6px 进入拖拽，避免误触点击）；Slint 计算目标索引并回调 Rust。歌单走 `WorkerCommand::MovePlaylistSong`（全量重排写回 `playlist_songs.position`）；音乐库/我喜欢的走 `MoveLibrarySong` / `MoveFavoriteSong`，由 `src/ui/service_order.rs` 取默认全量顺序、合并 `src/music/ordering.rs::ordered_ids` 自定义顺序并移动后写入 settings（`src/music/preferences_order.rs`）；服务层校验边界。`src/ui/service_query.rs` 按职责拆出歌曲检查/添加逻辑到 `src/ui/service_add.rs`（新增模块，service_query 249 行）。新增 `OrderView` 枚举与 `ViewOrderMoved` 事件，拖动后刷新当前视图。
- 界面拆分：新增 `ui/components/queue_overlay.slint`、`ui/components/bulk_actions_bar.slint`；`ui/main.slint` 与 `app_shell.slint` 通过合并短声明保持 ≤300 行；新增 Rust 模块 `src/ui/queue_actions.rs`、`src/ui/bulk.rs`、`src/ui/bulk_bindings.rs`、`src/ui/playlist_order.rs`、`src/ui/service_playlist.rs` 及对应测试文件，保持所有 `.rs`/`.slint` 文件 ≤300 行。

## 自动化验证

- `cargo test`：lib 117 passed、bin 109 passed，其余集成测试全部通过（无失败；已知偶发的缓存 worker 断点续传测试本次全量运行通过）。
- 新增测试：队列 `insert_next`/`move_item`；worker 队列编辑 5 项；队列动作/确认清空/歌曲菜单入队/空队列清会话 5 项；批量模式/批量入队/批量移除/切视图/重载裁剪 5 项；歌单移动持久化/非法上下文/越界错误 4 项；音乐库与「我喜欢的」拖拽持久化/新项前置/搜索或批量禁用 3 项；`ordered_ids` 合并规则 3 项；自定义顺序设置往返 1 项；音乐库自定义顺序无操作/越界保护与分页/新项前置 2 项。
- `cargo clippy --all-targets -- -D warnings` 通过。
- `cargo build --release` 通过（23,926,272 字节，2026-12-29 22:16:23，含无模糊阴影的 Ghost 浮层）；`cargo build` debug 同步更新。

## `code-review-expert` 审查与修复

- P1 清空队列后旧会话残留：worker 先发 `State(Stopped)` 导致旧队列会话被保存，随后的空 `Queue` 快照直接返回不覆盖，下次启动会恢复旧队列。修复：空队列快照写入空队列 `SavePlaybackSession` 触发 `clear_session`，并新增回归测试 `empty_queue_snapshot_clears_persisted_session`。
- P1 队列行点击层可能拦截操作按钮：把行级 `TouchArea` 声明在 `HorizontalLayout` 之前；实机确认 ↑/↓/× 点击均生效。
- P2 新建歌单切换视图未退出批量模式：`handle_playlist_created` 补 `exit_bulk_mode`。
- P1 字形缺失：`✕`、`✓`、`≡` 在 Slint 默认字体下不显示（实测队列移除按钮无渲染）。修复：移除按钮改用 `×`，批量勾选框与拖拽手柄改用矩形绘制；实机重新验证可见且可点击。
- P2 队列行缓存状态文字回归：恢复 `cache_text` 显示。

## 实机验证（临时 LOCALAPPDATA + cua-driver，release，隐藏控制台启动）

- 搜索添加《夜航星》相关 3 首到音乐库成功；重启后音乐库 3 首保留。
- 歌曲菜单：第 2 首「下一首播放」、第 1 首「加入播放队列」后，队列面板显示 2 首且顺序符合预期。
- 队列面板：↑/↓ 调整顺序生效；× 移除生效（当前播放项之外）；播放队列项后「清空」弹出确认弹窗，确认后队列 0 首并停止；播放中清空后重启队列仍为 0 首（会话已清除，不恢复旧队列）。
- 新建歌单「测试歌单」并添加歌曲；无搜索词时拖拽可用：手柄拖拽（第 1 行拖到第 3 行、第 1 行拖到第 2 行）与**行内任意空白处按住拖动**均成功重排；重新构建后在上轮用户的 `bili-music-phase4-test` 配置副本上复测：三首歌曲队列行内均显示已缓存文字与 ↑/↓/×，行内拖动（古琴行 → Rust 行）重排成功；重启后歌单顺序保持拖拽后的结果。
- 音乐库与「我喜欢的」拖拽（debug 构建 + `bili-music-phase4-test` 副本）：音乐库拖第 1 行到第 2 行后行内顺序变为 `古琴 → Rust → 张信哲`；切到「我喜欢的」拖第 1 行到第 3 行后顺序变为 `古琴 → 张信哲 → Rust`；重启后两个视图均保持各自拖拽后的顺序（自定义顺序分别持久化）。
- 批量模式：顶部按钮进入批量，行内显示勾选框；勾选 2 首后「已选 2 首」，「加入播放队列」「下一首播放」后队列共 4 首；「从歌单移除」弹出确认（移除选中的 2 首），确认后歌单剩 1 首、选中数归 0；「完成」退出批量模式。
- 测试进程与临时 `%LOCALAPPDATA%` 目录已清理。

## 用户确认

- 用户实机确认通过（队列编辑、歌单/音乐库/「我喜欢的」拖拽排序、批量操作）；反馈并修复了拖拽 Ghost 浮层在软件渲染下的模糊阴影卡顿，改为 2px 描边纯色浮层后用户复测通过。
- 已提交到本地分支 `feat/queue-playlist-editing` 并合并回 `main`（本仓库无远端，未推送）。

## 已知限制与后续

- 批量操作本次不包含批量删除歌曲与批量加入歌单（避免误删/扩大范围），后续按需求再补。
- 拖拽排序支持歌单详情页、音乐库与「我喜欢的」；搜索关键词非空、批量模式与「最近播放」不启用拖拽；已启用自定义顺序后新添加的歌曲/收藏排在自定义顺序前面。
- 歌单超过一页（>100 首）时拖拽基于已加载列表前缀索引，由服务层在全量顺序上执行移动。
