# Phase 5A 验证记录：本地音频缓存

## 1. 实现范围

- 数据库迁移 v2（`src/storage/migrations.rs`）：新增 `audio_cache`（bvid, cid, status, size, error, updated_at, last_played_at，主键 `(bvid, cid)` 与 LRU/状态索引）与 `settings`（key, value, updated_at）表，不改动既有 songs/favorites/playlists 表。
- 新增 `src/cache/`：
  - `types.rs`：`CacheKey`、`CacheEntryStatus`（pending/caching/ready/failed）、`CacheEvent`、`CacheCommand`、`CacheSummary`、`CacheError`。
  - `store.rs`：`%LOCALAPPDATA%\bili-music-core\audio_cache` 缓存目录、`(bvid, cid)` 校验与 128 位不透明哈希文件名、`.part`/正式文件路径、原子改名提交、单曲删除与管理文件清空。
  - `metadata.rs`：`audio_cache` / `settings` 参数化读写、LRU 候选、失败重试键、音乐库未缓存键、孤立条目清理、歌曲状态批量查询。
  - `runtime.rs`：`CacheRuntime` 聚合数据库与本地存储；启用/同意/上限设置读写、摘要统计、本地文件路径判断、写入锁协调、状态事件发送、5GB LRU 清理、清空与删除、孤立清理。
  - `session.rs`：`CacheWriteSession` 写入会话，持有 `.part` 文件与写入锁，完整结束提交 ready，取消/失败保留 partial 并请求后台续传。
  - `sink.rs`：`CacheSink` 实现 `StreamSink`，供播放边下边播旁路写缓存。
  - `download.rs` / `worker.rs`：`CacheWorker` 后台线程（命令队列、最多 2 并发下载、去重、Range 续传、URL 过期刷新、重试与失败原因、启动/启用补缓存、关闭/清空/重试失败/删除命令）；`AudioUrlProvider` 抽象便于测试注入静态地址。
- `audio_core`（`source.rs`、`net.rs`）：`ResolvedAudio` 新增 `local_file` 与可选 `StreamSink`；本地文件源沿用原有字节 channel→解码→PCM→CPAL 管线，支持取消与代次检查；网络流在送解码前旁路写入 sink，完整结束调用 `complete()`，取消/失败调用 `abort()`；URL 刷新时若拿到本地缓存路径则切换到本地文件。
- `playback`（`backend.rs`、`controller.rs`）：`BilibiliProvider::with_cache` + `CachingTrack`；缓存启用且歌曲 ready 时返回本地文件源并更新 `last_played_at`；未缓存时解析 URL 后附带写缓存 sink；`PlaybackController::spawn_with_cache` 接入真实运行时。若后台 worker 正在写同一首歌，播放不再创建第二个写缓存 sink，避免重复写入。
- UI（`ui/components/cache_dialog.slint`、`song_row.slint`、`queue_panel.slint`、`sidebar.slint`、`ui/main.slint`、`src/ui/{cache,controller,dispatch,dialog_bindings,model,state,render,render_apply,service,service_query,events,playlist_events,search_dialog,dialogs}.rs`）：首次启用说明弹窗（默认关闭、仅个人本地使用、不提供导出/分享、不绕过权限）；侧栏缓存状态与管理入口；缓存管理弹窗（开关、占用/上限、已缓存/失败首数、重试失败、清空缓存二次确认）；歌曲行与队列项显示缓存状态；添加歌曲、加入歌单与删除歌曲触发对应缓存命令。

## 2. 自动化验证

- `cargo test`：**166 passed / 9 ignored**（lib 89 项，其中新增 cache 存储/运行时/LRU/worker/边下边播/本地文件源/播放器缓存选择测试；bin UI 60 项，含新增 5 项缓存 UI 状态测试；集成测试 17 项，含迁移测试适配 v2）。
- `cargo clippy --all-targets -- -D warnings`：通过。
- `cargo build --release`：通过，产物 `target/release/bili-music-core.exe` 为 **21,744,128 字节**（最终 release 启动冒烟：临时 `LOCALAPPDATA` 下首次说明弹窗正常显示、默认未启用）。
- 测试使用独立临时目录与内存/临时数据库，不触碰真实用户 `LOCALAPPDATA` 数据；本地 HTTP 测试服务器验证 Range 续传、断线重试、已有 `.part` 续传、失败记录与重试、边下边播写缓存、本地文件无网络播放。

## 3. 临时 LOCALAPPDATA 手工验证

使用临时 `LOCALAPPDATA=%TEMP%\bilimusic-verify-cache` 启动调试版本（通过 cua-driver 操作真实窗口，验证后已关闭进程并删除临时目录）：

1. 首次启动自动弹出“启用本地音频缓存”说明弹窗；点击“同意并启用”后侧栏显示“本地缓存 已启用”，数据库设置已写入。
2. 打开“＋ 搜索添加”，搜索“夜航星”返回 B 站真实结果，勾选首条并点击“添加到音乐库”：弹窗关闭，音乐库显示 1 首歌曲，行状态由添加后快速变为“已缓存”。
3. 检查临时缓存目录生成 1 个 `.m4s` 文件（8,507,361 字节，文件名为 32 位十六进制不透明哈希）；无 `.part` 残留。
4. 在音乐库双击该歌曲播放：播放状态变为“暂停”按钮，进度时间从 0:00 前进到 0:20；此时播放源为本地缓存文件。
5. 关闭并重启应用（同一临时 `LOCALAPPDATA`）：不再弹出首次说明弹窗，缓存仍为“已启用”，音乐库歌曲保留且直接显示“已缓存”（从 `audio_cache` 读取）。
6. 打开“缓存管理”：显示“占用 / 上限 8.1 MB / 5.00 GB”“已缓存 1 首 · 失败 0 首”，以及“关闭缓存 / 清空缓存”按钮。
7. 点击“清空缓存”并二次确认：弹窗关闭，缓存目录音频文件被删除，歌曲行缓存状态清空。
8. 再次打开“缓存管理”点击“关闭缓存”：弹窗与侧栏立即显示“未启用”，按钮切换为“启用缓存”。

未手工验证部分（自动化已覆盖）：断网离线播放（本地文件源单测已验证不访问网络）、边下边播写入与中断后续传、5GB 超限 LRU 实际磁盘压力测试（单元测试用小上限覆盖）；这些可在后续用户实机使用中继续观察。

## 4. 已知限制

- 缓存上限固定默认 5GB（`cache_limit_bytes` 设置项已预留，界面暂无修改上限入口，仅显示占用/上限）。
- 缓存默认关闭，首次主动同意后启用；关闭缓存时保留已缓存文件，不删除已缓存内容。
- 清空缓存会删除本机缓存文件与元数据；若清空瞬间有歌曲正在边下边播写缓存，完整结束后可能重新写入该歌曲缓存。
- 后台 worker 正在缓存某首歌曲时开始播放该歌曲，播放会在线拉流但不重复写缓存，由后台任务继续完成写入。
- 封面仍为色块占位，不加载网络图片；封面缓存留待后续阶段。
- `ui/main.slint` 约 484 行，超出建议值，拆分留待后续。
