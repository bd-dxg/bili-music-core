# Phase 5D 封面缓存与封面显示验证记录

## 范围（用户确认）

- 封面缓存始终启用、按需下载，独立于音频缓存开关；目录 `%LOCALAPPDATA%\BiliMusicNative\covers`，固定 200MB 磁盘上限并自动 LRU 清理最久未用。
- 缓存 160×160 中心裁切方图 JPEG 缩略图，SMTC 复用同一缩略图。
- 显示范围：音乐库/收藏/歌单歌曲行、底部播放器、搜索结果行；选歌弹窗与队列面板本次不做。
- 无封面或加载失败时保留原有渐变色块 + 音符占位。

## 实现摘要

| 文件/模块 | 改动 |
| --- | --- |
| `Cargo.toml` | 新增直接依赖 `image 0.25.10`（jpeg/png/webp，已存在于锁文件）；`windows` crate 新增 `Storage`/`Storage_Streams` feature；新增 `src/cover/`（`store.rs` 哈希文件名/原子写入/200MB LRU、`fetch.rs` URL 白名单/重定向限制/响应 6MB 上限/下载、`thumbnail.rs` 尺寸与解码上限/160×160 中心裁切 JPEG、`mod.rs` 类型与常量） |
| `src/ui/cover_worker.rs`、`src/ui/cover.rs` | 独立封面 worker 线程按需顺序加载并回投 UI 线程；`AppState` 只存 `Arc` 像素（保持 Send/Sync），UI 线程按需构建 `slint::Image`；内存最多 300 张，pending 去重、failed 本会话不重试 |
| `src/ui/dispatch.rs`、`controller.rs` | 在歌曲列表、搜索事件、播放事件分发后按需请求封面（当前播放优先），封面事件回到 UI 线程刷新界面与 SMTC |
| `src/ui/{model,service_query,playback_state,state,render,render_models,render_apply}.rs`、`src/playback/types.rs` | `UiSong`/`PlaybackItem` 携带封面 URL，`SongItem`、`SearchResultItem` 与底部播放器接入封面图像，底部播放器新增 `current-cover` |
| `ui/components/{cover_art,song_row,bottom_player,search_add_dialog}.slint`、`ui/types.slint`、`ui/main.slint` | `CoverArt` 支持圆角裁切显示图像（属性名用 `art` 避开 `ImageFit.cover`）；歌曲行、底部播放器、搜索结果行传入封面，无封面保持占位 |
| `src/platform/{types,win,smtc}.rs`、`src/ui/platform.rs` | `PlatformCommand::NowPlaying` 携带当前歌曲缩略图路径并参与去重键；SMTC 用 `StorageFile::GetFileFromPathAsync` + `RandomAccessStreamReference::CreateFromFile` 设置缩略图，无封面或设置失败时清空旧图 |

## 自动化验证

- `cargo test`：186 passed / 9 ignored（新增 19 项测试：封面 URL 白名单、不透明哈希、160×160 中心裁切、拒绝坏图、缓存命中与 LRU 清理、访问时间刷新、UI 请求优先级与去重、封面事件/图像渲染/SMTC 路径、像素缓存上限、AppState Send/Sync、worker 事件）。
- `cargo clippy --all-targets -- -D warnings`：通过。
- `cargo build --release`：通过，产物 `target/release/bili-music-core.exe` 为 22,840,320 字节。
- 备注：既有缓存测试 `cache::worker_tests::worker_retries_interrupted_stream_with_range_and_commits` 曾偶发失败一次，重跑通过，未改 cache 模块。

## 实机验证（临时 `LOCALAPPDATA`，release 构建）

- 搜索“夜航星”：搜索结果行显示真实封面，缓存目录生成 20 张 160×160 JPEG 缩略图（合计 170,368 字节，单张约 4–14KB）。
- 添加到音乐库后：音乐库歌曲行与底部播放器显示真实封面；播放后进度推进正常，stderr 无 SMTC 封面设置失败日志。
- `Win+A` 快速设置媒体卡片显示歌曲信息、`BiliMusic Native` 应用名与真实封面缩略图。
- 用户实机确认：搜索结果、音乐库/收藏/歌单歌曲行、底部播放器与系统媒体卡片封面均正常，无封面占位保持不变。
- 验证结束后仅停止自建实例并清理临时目录。

## 代码审查（code-review-expert）

- 修复：封面缓存 prune 失败不再使整张封面加载失败，仅记录日志后继续。
- 修复：SMTC 设置封面失败时清空旧缩略图。
- 修复：`src/ui/controller.rs` 超过 300 行，拆分封面线程创建并简化连接结构至 285 行。
- 复核无问题：URL 白名单与重定向限制、响应/解码尺寸上限、线程安全、内存/磁盘/单张体积限制、无死代码与临时文件。

## 已知限制

- 暂不支持清理封面缓存或修改 200MB 上限/尺寸（无设置页）。
- 同一 URL 加载失败后本次运行不再重试（重启后可重试）。
- 本次未给选歌弹窗与队列面板加封面（按用户确认范围）。
- 非 Windows 平台不加载系统媒体卡片封面。
