# bili-music-core 路线图

## Phase 0：技术验证（已完成）

- 验证 Rust 1.101 + Slint 1.19.1（winit + software renderer）+ CPAL 0.18.2 + tray-icon 0.29.0。
- 完成最小窗口、系统托盘、隐藏/恢复窗口、本地 WAV 播放与隐藏后继续播放验证。
- 完成内存/CPU 测量，详见 `docs/PHASE0_VERIFICATION.md`。
- 结论：技术方案可行，私有内存约 7MB、隐藏后台播放约 0.3% CPU，无 WebView2/Chromium/Node 依赖。

## Phase 1：音频核心（已完成，待用户确认后提交）

### Phase 1A：B 站音源研究
- 研究 BiliMusic-Desktop 搜索 / view / playurl / WBI / URL TTL 逻辑。
- 匿名实测公开视频：DASH 音轨 30280/30232 为 fMP4 AAC-LC，30216 为 HE-AAC；Symphonia 0.6.1 可完整解码 AAC-LC（212.3s，0 错误），不支持 HE-AAC。
- 详见 `docs/BILIBILI_AUDIO_RESEARCH.md`。

### Phase 1B：音频引擎
- 新增 `src/audio_core/`：Tokio 网络任务 + 有界字节 channel + 独立解码线程（Symphonia ISO/MP4 + AAC + 流式重采样）+ 有界 PCM 环形缓冲 + CPAL 实时回调。
- 新增 `src/bilibili/`：view / playurl 客户端、AAC-LC 音轨选择、`BilibiliTrack` 解析器。
- 支持播放/暂停/恢复/停止/切歌/取消旧请求、URL 过期刷新、断线 Range 续传、解码/网络/设备错误处理。
- 详见 `docs/AUDIO_ENGINE.md`。

### Phase 1C：播放队列
- 新增 `src/queue.rs`：增删清空、上一首/下一首、顺序播放、单曲循环、列表循环、随机播放，独立于 UI。

### Phase 1 验证
- 单元测试 32 项通过；集成/真实设备测试覆盖正常播放、暂停恢复、连续/快速切歌、立即停止、网络中断恢复、URL 过期、解码失败、持续 HTTP 失败、真实 B 站音源播放。
- 真实完整 212s 音轨播放与内存/CPU 数据见 `docs/PHASE1_VERIFICATION.md`。

## Phase 2：音乐库与数据库（已完成，待用户确认后提交）

- 接入 SQLite 3.55.0 + `rusqlite` 0.44.0（`bundled`，Windows MSVC 编译验证通过），同步数据库操作、Repository + Service 分层、不引入 ORM。
- 新增 `src/storage/`（Database、版本化迁移、songs/favorites/playlists/playlist_songs Repository）与 `src/music/`（Library / Favorite / Playlist Service 与模型）。
- 实现歌曲库（`UNIQUE(bvid, cid)`、过滤/排序/分页/更新/删除）、红心收藏（外键级联、按收藏时间排序）、自定义歌单（CRUD、批量添加、顺序持久化与事务内重排、删除歌单不删歌曲、删除歌曲清理关联并重排）。
- 迁移 v1 建表与索引，外键 `ON DELETE CASCADE`、WAL、`busy_timeout`；FTS5 trigram（≥3 字符）与参数化 LIKE（1～2 字符）搜索方案，`EXPLAIN QUERY PLAN` 已验证索引使用。
- 数据库默认位于 `%LOCALAPPDATA%\bili-music-core\library.db`；测试使用独立临时/内存数据库。
- 验证：单元测试 38 passed；Phase 2 集成测试 16 passed；`cargo clippy --all-targets -- -D warnings` 通过；5000 首歌曲批量插入/搜索/排序性能与 DB 大小已记录。
- 产物：`docs/DATABASE.md`、`docs/PHASE2_VERIFICATION.md`；详细计划记录于 `.planning/2026-12-28-phase-2-music-library/`。
- 未修改 Phase 0/1 音频与 UI 实现，未接入 Slint，未提交代码。

## 跨阶段延后事项（不阻塞 Phase 2）

1. 音频设备热拔插：Phase 4 实现设备自动重建/恢复（记录于 findings.md）。
2. HE-AAC（30216）不支持：后续评估解码器支持，不强行降低播放稳定性（记录于 findings.md）。
3. Seek、音量、进度回调、自动下一首：Phase 3 播放器集成时一起处理（记录于 findings.md）。
4. 数据库后续项：`playback_history` / `settings` 表通过后续迁移加入；在线备份入口后续按需补充。

## Phase 3A：Slint 主界面骨架（已完成，待用户确认后提交）

- 沿用 Slint 1.19.1 + backend-winit + software renderer，无新增依赖；新增深色主题（`ui/theme.slint`）、展示数据结构（`ui/types.slint`）与 9 个组件（Sidebar、SearchBox、CoverArt、SongRow、SongList、BottomPlayer、PlaylistDialog、QueuePanel、通用控件）。
- 重写 `ui/main.slint`：1040×700 主窗口（最小 760×520），三区域布局：左侧导航/歌单、中间歌曲列表/搜索/新建歌单、底部固定播放器；队列侧栏与新建歌单模态框。
- 新增 `src/ui/`：集中模拟数据（10 首歌曲、3 个歌单）、`AppState` 状态与过滤/播放模式逻辑、`render` 模型转换、`UiController` 回调编排、状态单元测试；`src/main.rs` 接入新 UI，移除 Phase 0 `AudioEngine` 实例化（保留 `toggle-play`/`quit-app` 以兼容原托盘，不接入真实播放）。
- 实现全部 12 项原型交互：导航/歌单切换、新建歌单弹窗、歌曲选中、收藏切换、搜索过滤、播放/暂停、上一首/下一首、进度点击、音量点击、4 种播放模式切换、播放队列面板；危险操作仅保留 `···` 视觉入口。
- 验证：`cargo test` 59 passed（原库 38 + 新 UI 5 + Phase 2 集成 16，9 项 Phase 1 设备/网络测试保持 ignored）；`cargo clippy --all-targets -- -D warnings` 通过；`cargo build --release` 通过（约 14.33 MiB，运行 Working Set 约 31.69 MB / Private 约 8.22 MB）；release 构建启动与交互截图见 `docs/screenshots/phase3a-main.png`。
- 产物：`docs/UI_DESIGN.md`、`docs/PHASE3A_VERIFICATION.md`；计划记录于 `.planning/2026-12-28-phase-3a-ui-skeleton/`。
- 未修改 `src/audio_core/`、`src/storage/`、`src/music/`、`src/tray.rs`、`src/audio.rs`；未提交代码。
- 注意：`cargo fmt --all -- --check` 仍因 Phase 0/1/2 既有基线文件未格式化而失败（本阶段 7 个 Rust 文件已 rustfmt 干净）；最小窗口真实拖拽限制待人工确认。

## Phase 3B：真实音乐库集成（已完成，待用户确认后提交）

- 删除 `src/ui/mock.rs`，正式运行接入真实 SQLite/MusicService；音乐库、收藏、歌单全部以数据库为准，支持重启持久化。
- 新增单线程后台 worker（`std::thread` + `mpsc` + `slint::invoke_from_event_loop`），数据库打开/迁移/查询/写入不阻塞 UI 线程；启动失败展示清晰中文错误，不退回模拟数据。
- 实现真实歌曲展示、红心收藏、歌单 CRUD（新建/重命名/删除确认）、歌单多选添加/移除、歌曲删除确认与级联刷新、200ms 防抖搜索、每页 100 首“加载更多”。
- 新增统一错误条、弹窗错误反馈、加载/空状态；新建歌单空名称保持弹窗并提示“歌单名称不能为空”。
- 新增 27 项 UI/Service 集成与状态测试（独立临时/内存数据库）；全量 `cargo test` 81 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（17,695,232 字节，约 16.88 MiB）。
- 产物：`docs/PHASE3B_VERIFICATION.md`、更新 `docs/UI_DESIGN.md`；计划记录于 `.planning/2026-12-28-phase-3b-library-integration/`。
- 未接入 AudioEngine/B 站搜索，未修改 `src/storage/`、`src/music/`、`src/audio_core/`、`src/bilibili/`、`src/queue.rs`、`src/tray.rs`；未新增依赖；未提交代码。
- 已知限制：添加歌曲弹窗暂限最近 500 首且无弹窗内搜索/分页；收藏页/歌单页搜索为 UI 适配层本地过滤（音乐库搜索使用 Service FTS5/LIKE）；`main.slint` 超出 300 行建议值。

## Phase 3C：真实播放器集成（已完成，待用户确认后提交）

- 扩展 `src/audio_core/`：音量原子控制（CPAL 回调逐帧相乘）、`play_from` Seek 起始帧（解码线程跳过前导帧）、播放进度 `position_frames`；保持原有 API 与测试语义。
- 新增 `src/playback/`：`PlaybackController` 后台线程独占 `AudioEngine` 与 `PlaybackQueue`，通过 `PlaybackCommand` 与 `PlaybackEvent` 驱动；`BilibiliProvider` 只在播放/URL 刷新时解析有效音频 URL，不将 URL 写入数据库。
- UI 接入真实播放：播放/暂停/恢复、上一首/下一首、Seek、音量、4 种播放模式、真实播放队列面板与队列点击切歌、自动下一首、进度事件（约 200ms）更新；播放中选中不切歌，双击列表歌曲范围（450ms 内再次单击）直接从该歌曲播放。
- 播放失败与 URL 过期：复用引擎备用 URL/过期重解析逻辑，错误映射为简短中文提示且不泄露签名 URL；失败不自动循环切歌，再次播放重试当前队列曲目。
- 验证：`cargo test` 107 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（约 19.35 MiB）；release 手工验证真实 B 站播放、暂停/恢复、Seek、音量、模式、队列点击、自动下一首、无效歌曲失败提示、双击播放与列表选中行为；内存测量见 `docs/PHASE3C_VERIFICATION.md`（空闲约 31 MB WS / 7 MB Private，播放约 42–44 MB WS / 11–13 MB Private，无持续增长，未达到 30 MB 左右目标）。
- 产物：`docs/PHASE3C_VERIFICATION.md`，更新 `docs/AUDIO_ENGINE.md`、`docs/UI_DESIGN.md`；计划记录于 `.planning/2026-12-28-phase-3c-playback-integration/`。
- 未实现 B 站搜索/歌曲添加入口，未修改 `src/storage/`、`src/music/`、`src/bilibili/`、`src/queue.rs`、`src/tray.rs`；未新增依赖；未提交代码。
- 已知问题：Seek 重拉流跳过解码帧对超长合集远距离定位耗时/流量较高；托盘菜单「播放 / 暂停」未手工点通；删除正在播放歌曲不移出已有播放队列；无独立 UI 停止按钮；Working Set 高于 30 MB 目标；未做 10 分钟以上长时浸泡测试。
- 后续优化：添加歌曲弹窗搜索/分页、收藏/歌单页服务级搜索、歌单歌曲顺序调整、`SongList` 虚拟化/ListView 评估、`main.slint` 拆分、统一 fmt 与基线格式整理、最小窗口拖拽人工确认。

## 当前仓库状态与下一步（给新会话）

- 当前分支 `main`（已配置 GitHub 公开远端 `bd-dxg/bili-music-core`，PR 流程交付）；Phase 4、Phase 5A 本地音频缓存、AppUserModelID 小修、系统主题自适应、应用图标、全局快捷键（Phase 5C）、封面缓存与封面显示（Phase 5D）、播放历史与设置页（Phase 5E）、队列编辑/拖拽排序/批量操作（Phase 6）、内存优化与 1 小时快速浸泡（Phase 7）均已完成并合并到 `main`。
- Phase 7 内存优化与 1 小时快速浸泡已完成、最终 release 冒烟通过并合并到 `main`（`170496f`，详见 `docs/PHASE7_VERIFICATION.md`）；**8 小时长测尚未执行**，等待用户后续安排（可复用 `scripts/soak.ps1` / Dagu `bili-soak`）。
- Phase 3D 已完成“B 站搜索与添加歌曲”：界面“＋ 搜索添加”支持关键词、BV 号、B 站视频链接/短链解析，展示标题/UP 主/封面色块/时长，识别已在音乐库歌曲，支持单首/批量添加，添加后音乐库刷新并可双击播放；详见 `docs/PHASE3D_VERIFICATION.md`。
- Phase 4 Windows 集成代码已完成并接入：SMTC（标题/艺术家/状态/进度 + 媒体键/按钮）、托盘上一首/下一首与 tooltip、休眠挂起暂停并恢复原位播放（含设备瞬时不可用重试）、退出释放平台线程；详见 `docs/PHASE4_VERIFICATION.md`。
- 验证：Phase 3D 基线 `cargo test` 132 passed / 9 ignored；接入 Phase 4 后 `cargo test` 146 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（21,104,128 字节）；睡眠唤醒网络重试修复待用户复测。
- 当前仓库状态：Phase 4（`0e022c4`）、Phase 5A 本地音频缓存（`8634abe`）、Windows 11 媒体卡片 AppUserModelID 小修（`8b9ee72`）均已提交；系统深浅色主题自适应在 `feat/theme-adaptive` 完成并由用户实机确认通过。
- 下一步：按用户安排执行 8 小时稳定性长测并回填验证。用户已明确：不做歌词；不做软件内快捷键，只做全局快捷键；保留 SMTC 启动即初始化（接受空闲 WS 约 47～49MB，其中约 39MB 为 Windows 共享系统模块页；Private 约 9.8MB）。
- v1.1.0（待发布）：多 P 合集搜索识别与展开勾选、点击 BV 号跳转原视频（含 `?p=N` 定位分 P）、修复切换音频输出设备后无法继续播放、修复带 `?p=` 的链接搜索无结果；发布说明见 `docs/release-notes/v1.1.0.md`。
- Phase 5C 全局快捷键已完成并经用户实机确认：默认固定 `Ctrl+Alt+P` 播放/暂停、`Ctrl+Alt+←/→` 上一首/下一首、`Ctrl+Alt+H` 显示/隐藏主窗口；热键冲突仅记录日志并降级；后续准备在 UI 上支持自定义；详见 `docs/PHASE5C_VERIFICATION.md`。
- Phase 5D 封面缓存与封面显示已完成并经用户实机确认：封面始终启用、按需下载，160×160 缩略图缓存于 `%LOCALAPPDATA%\bili-music-core\covers`（200MB LRU），音乐库/收藏/歌单歌曲行、底部播放器、搜索结果行与系统媒体卡片显示真实封面；详见 `docs/PHASE5D_VERIFICATION.md`。
- Phase 5E 播放历史、播放位置恢复与设置页已完成并经用户实机确认：侧边栏「最近播放」保留最近 200 条并可清空；启动恢复上次歌曲与位置并保持暂停；设置弹窗包含关闭行为、开机启动、音量/播放模式持久化与全局热键自定义；开机启动由助手验证注册表写入/删除，用户未测试重启自启；详见 `docs/PHASE5E_VERIFICATION.md`。

## Phase 3D：B 站搜索与添加歌曲（已完成，已包含在基线提交）

依据 PRD 3.1「音乐搜索与添加」及验收标准第一组前置项；补齐普通用户“能直接搜歌并听上”的功能缺口。

- B 站客户端（`src/bilibili/{input,search,models,client,track}.rs`）：关键词搜索（`search/type`，首页最多 20 条）、BV 号解析、B 站视频链接/短链解析（域名白名单 + HTTPS + 默认端口 + 最多 4 跳重定向）、`view` 详情补齐 CID/标题/UP 主/封面/时长；访客 Cookie 仅内存保存不记录日志；不绕过会员/付费/地区限制。
- 搜索线程与去重：独立搜索 worker（Tokio + BilibiliClient）不阻塞 UI/数据库线程，搜索与存在性检查按 token 丢弃过期响应；`LibraryService::find_by_bvid_cid` + 搜索结果“已在音乐库”标记且不可选；添加复用 `LibraryService::add_song` 并按 `(bvid, cid)` 去重，重复跳过并提示。
- 添加歌曲 UI：顶部新增“＋ 搜索添加”入口与独立 `SearchAddDialog`（与歌单内本地选歌弹窗区分）：关键词/BV/链接输入、加载/错误/空状态、结果列表（标题/UP 主/封面色块/BV 号/时长）、多选与单首/批量添加；添加成功后关闭弹窗、给出中文提示并刷新视图。
- 播放衔接：添加后音乐库可直接双击播放；播放 URL 仍在真正播放时由 `BilibiliClient`/`BilibiliTrack` 解析，不写入数据库（`extra_json` 保持 `{}`）。
- 验证：`cargo test` 132 passed / 9 ignored（新增 25 项测试）；`cargo clippy --all-targets -- -D warnings` 通过；`cargo build --release` 通过（20,997,120 字节）；release + 临时 `LOCALAPPDATA` 空库手工验证关键词/BV 号/无效 BV/视频链接/单首与批量添加/重复标记/添加后真实播放与进度前进/暂停；临时探针与临时数据库已清理。
- 已知限制：只添加视频第一 P、关键词搜索逐条 `view` 补充 CID（1.7–3.7s，无分页）；封面色块占位不加载网络图片（封面 URL 已入库，图片缓存留待 Phase 5）；`b23.tv` 真实短链跳转未手工验证（白名单/分类有单元测试）；`main.slint` 增至约 456 行（既有拆分建议留待后续）。
- 未实现 Phase 4/5 内容，未修改 `src/storage/`、`src/audio_core/`、`src/playback/`、`src/queue.rs`、`src/tray.rs`；未新增依赖；未提交代码。

## Phase 4：Windows 集成（已完成、实机验证通过，提交 `0e022c4`）

- 基于已缓存的 `windows 0.62.2` 直接实现：新增 `src/platform/`（隐藏顶层窗口线程 + WinRT SMTC interop + 电源广播），无新增第三方依赖。
- SMTC：同步当前歌曲标题/艺术家/播放状态/时间线（进度按整秒去重、状态与元数据去重），响应播放/暂停/上一首/下一首按钮与系统媒体键；初始化失败仅记录日志并降级运行。
- 播放命令：新增幂等 `Play`/`Pause`；`RecoverAfterSuspend` 在恢复时丢弃旧音频引擎、重建并按原位置续播。
- 休眠恢复：`WM_POWERBROADCAST` 挂起时若在播放则暂停并记录位置（由进度比例×时长估算），唤醒时发出 `RecoverAfterSuspend`；唤醒后音频设备/网络可能瞬时未就绪，重建引擎与恢复启动阶段的设备/网络/HTTP 瞬时失败按 500ms 间隔重试最长 20 秒并保留目标位置，超时后点击播放从保存位置续播；非播放状态挂起/恢复无操作；重复恢复事件去重；显式用户播放/切歌清除待恢复位置。
- 托盘：新增“上一首 / 下一首”菜单项，tooltip 修正为 `bili-music-core`，点击菜单“显示主窗口”或托盘左键时先解除最小化再显示窗口。
- 退出：释放平台集成（唤醒并 join 平台线程、销毁隐藏窗口、关闭事件句柄、COM 反初始化），播放控制器按既有 Shutdown 收尾。
- 验证：`cargo test` 146 passed / 9 ignored（新增 1 项 Play/Pause 幂等工作器测试、8 项 UI 平台状态测试与 5 项休眠恢复测试），`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（21,104,128 字节）。第一轮实机验证：媒体键/媒体卡片与托盘菜单、退出、最小化后托盘恢复通过；睡眠唤醒先后发现设备瞬时不可用与唤醒后网络未就绪两项，已修复（设备/网络瞬时错误重试 20 秒 + 位置保留）并经用户实机复测通过（锁屏解锁后自动续播）；详见 `docs/PHASE4_VERIFICATION.md`。
- 未实现：开机启动、系统全局音量改写、SMTC 封面（按用户确认留待 Phase 5）。
- 后续小问题（不阻塞）：Windows 11 快捷设置/媒体卡片顶部显示“未知应用”（未设置 AppUserModelID/应用身份；不影响播放与媒体键控制），已记录到后续待办。

## Phase 5A：本地音频缓存（已完成、用户实机确认通过并提交）

- 用户决策：不认可播放阶段实时网络请求；搜索添加到歌单/音乐库时立即后台缓存完整音频，已有音乐库未缓存旧歌启动后补缓存；未缓存完成时允许边下边播并把同一份流写入本地缓存；已缓存歌曲优先本地文件离线播放；默认 5GB 上限按最久未播放自动清理；可手动清空。
- 使用定位：以后可能对外分发 → 首次主动同意后启用（默认关闭），明确仅个人本地使用、不提供导出/分享、不绕过会员/付费/地区限制；缓存放 `%LOCALAPPDATA%\bili-music-core\audio_cache`，不写入仓库/安装包/数据库；若继续在线播放则沿用现有流式行为。
- 实现：SQLite 迁移 v2 新增 `audio_cache` 与 `settings` 表；新增 `src/cache/`（不透明哈希文件名与路径校验、`.part` + 原子改名、元数据读写、并发写入锁、5GB LRU 清理、后台缓存 worker 与 Range 续传/重试、边下边播 sink）；`audio_core` 支持本地文件源与流式写盘旁路；`BilibiliProvider` 按缓存状态选择本地文件或边下边播写缓存；UI 增加首次启用说明弹窗、缓存管理入口与歌曲/队列缓存状态显示。
- 验证：`cargo test` 166 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（21,744,128 字节）；临时 `LOCALAPPDATA` 手工验证首次启用、搜索添加即后台缓存、已缓存离线播放、重启持久化、缓存管理占用显示、清空缓存与关闭缓存通过；详见 `docs/PHASE5A_VERIFICATION.md`。
- 计划记录：`.planning/2026-12-29-audio-cache/{task_plan,findings,progress}.md`（PLAN_ID=2026-12-29-audio-cache）；分支 `feat/audio-cache`，已按 gencom 单独提交（不混入 Phase 4 提交）。

## 后续待办

- [x] **Phase 4 后续小修**：Windows 11 系统媒体卡片顶部显示“未知应用”。已修复：启动时调用 `SetCurrentProcessExplicitAppUserModelID("bili-music-core")`，并在 `%APPDATA%\Microsoft\Windows\Start Menu\Programs\bili-music-core.lnk` 动态创建带同一 AUMID 属性的开始菜单快捷方式（`src/platform/aumid.rs`）；Windows 11 快速设置媒体卡片显示名已由「未知应用」变为 `bili-music-core`，release 构建复测通过；不影响播放、媒体键与托盘。
- [x] **Phase 5A 本地音频缓存**：已在分支 `feat/audio-cache` 完成实现、验证与用户实机确认并提交，详见上方 Phase 5A 与 `docs/PHASE5A_VERIFICATION.md`。
- [x] **系统深浅色主题自适应**：已完成；启动时读取 Windows `AppsUseLightTheme` 应用深/浅色调色板，运行时监听 `WM_SETTINGCHANGE` 自动切换；用户实机确认系统主题切换时界面跟随；详见下方 Phase 5B。
- [x] **Phase 5C 全局快捷键**：已完成并经用户实机确认；默认 `Ctrl+Alt+P` 播放/暂停、`Ctrl+Alt+←/→` 上一首/下一首、`Ctrl+Alt+H` 显示/隐藏主窗口；热键冲突仅记录日志并降级；后续准备在 UI 上支持自定义热键；详见 `docs/PHASE5C_VERIFICATION.md`。
- [x] **Phase 5D 封面缓存与封面显示**：已完成并经用户实机确认；封面始终启用、按需下载，160×160 缩略图缓存（200MB LRU），显示于歌曲行/底部播放器/搜索结果行与系统媒体卡片；详见 `docs/PHASE5D_VERIFICATION.md`。
- [x] **Phase 5E 播放历史、播放位置恢复与设置页**：已完成并经用户实机确认（开机启动用户未测试重启自启）；侧边栏「最近播放」保留 200 条可清空；启动恢复上次歌曲与位置并暂停；设置弹窗含关闭行为、开机启动、音量/播放模式持久化、UI 自定义全局热键；详见 `docs/PHASE5E_VERIFICATION.md`。
- [x] **Phase 6 队列编辑、歌单拖拽排序与批量操作**：已完成并经用户实机确认；队列面板行内 ↑/↓/× 与清空确认、歌曲菜单加入队列/下一首播放；歌单及音乐库/我喜欢的拖拽排序（含跟随光标 Ghost 浮层）持久化；全局多选批量入队与歌单内批量移除；详见 `docs/PHASE6_VERIFICATION.md`。

## Phase 5B：系统深浅色主题自适应（已完成、用户实机确认通过并提交）

- 平台层：新增 `src/platform/theme.rs` 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`；`PlatformEvent::ThemeChanged(bool)`；隐藏平台窗口处理 `WM_SETTINGCHANGE` 重新读取系统主题并通过已有平台事件通道回传 UI。
- UI 层：`Theme.light-mode` 驱动深/浅两层调色板（新增错误提示 `bg-error`/`text-error`）；`AppState.light_theme` → `UiSnapshot` → `render_apply` 写入 Slint 全局；`ui/main.slint` 重新导出 `Theme` 供 Rust 动态设置。
- 启动与切换：`UiController::new` 在首帧前读取系统主题；系统切换深浅色时无需重启即时刷新，保持默认深色兼容既有外观。
- 验证：`cargo test` 167 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（21,832,704 字节）；临时 `LOCALAPPDATA` 下浅色/深色启动与运行中浅↔深切换均验证，用户实机确认系统主题切换时程序跟随；计划记录 `.planning/2026-12-29-theme-adaptive/`。

## Phase 5C：全局快捷键（已完成、用户实机确认通过并提交）

- 用户决策（2026-12-29）：只做全局快捷键，不做软件内快捷键；范围覆盖播放/暂停、上一首、下一首、显示/隐藏主窗口，不含退出热键；暂固定默认组合，后续准备在 UI 上支持自定义；热键冲突仅记录日志并降级运行。
- 默认组合：`Ctrl+Alt+P` 播放/暂停（用户反馈 `Ctrl+Alt+空格` 与其他软件冲突后改为 `Ctrl+Alt+P`）、`Ctrl+Alt+←` 上一首、`Ctrl+Alt+→` 下一首、`Ctrl+Alt+H` 显示/隐藏主窗口（整体修饰键为 Ctrl+Alt+NOREPEAT）。
- 实现：复用现有 `src/platform` 隐藏平台窗口线程，`windows` crate 新增 `Win32_UI_Input_KeyboardAndMouse` feature；隐藏窗口创建后 `RegisterHotKey` 注册热键，窗口过程处理 `WM_HOTKEY` 并映射为 `PlatformEvent::GlobalHotKey`，经既有平台事件通道回 UI 线程；`AppState::handle_platform_event` 复用 `toggle_play_command` / `play_prev_command` / `play_next_command`，`tray::toggle_main_window` 处理主窗口显隐；退出销毁窗口前仅注销实际注册成功的热键；注册失败/占用记录 stderr 日志并继续运行。
- 验证：`cargo test` 172 passed / 9 ignored（新增 5 项：热键 id 映射、默认组合断言、绑定唯一性、热键播放命令、空状态边界），`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（22,064,128 字节）；临时 `LOCALAPPDATA` 下验证 `Ctrl+Alt+H` 隐藏/恢复主窗口、第二实例 4 个热键冲突逐个记录日志并降级运行、新键位启动无注册失败日志；用户实机确认全局快捷键可用。
- 计划记录：`.planning/2026-12-29-global-hotkeys/`；详见 `docs/PHASE5C_VERIFICATION.md`。

## Phase 5D：封面缓存与封面显示（含 SMTC 封面）（已完成、用户实机确认通过并提交）

- 用户决策（2026-12-29）：封面缓存始终启用、按需下载（独立于音频缓存开关）；默认缓存 160×160 中心裁切缩略图，磁盘上限 200MB 自动 LRU；显示范围为音乐库/收藏/歌单歌曲行、底部播放器、搜索结果行；选歌弹窗与队列面板本次不做。
- 实现：新增 `src/cover/`（URL 仅允许无凭据 HTTPS 的 `hdslb.com`/`biliimg.com` 域名、重定向白名单、响应 6MB 上限、解码尺寸上限、160×160 JPEG 缩略图、哈希文件名与 `.part` 原子写入、按修改时间 LRU）；`UiSong`/`PlaybackItem` 携带封面 URL；独立封面 worker 按需去重下载并回投 UI 线程；UI 线程按需构建 `slint::Image`（内存上限 300 张）；`CoverArt` 支持真实图像并保留无封面占位；`PlatformEvent` 链路把当前歌曲封面路径传给 SMTC，系统媒体卡片显示/切换/清空缩略图。
- 验证：`cargo test` 186 passed / 9 ignored（新增 19 项测试），`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（22,840,320 字节）；临时 `LOCALAPPDATA` 实机验证搜索封面下载 20 张（170,368 字节）、音乐库/底部播放器/搜索结果真实封面与 `Win+A` 媒体卡片封面均正常，用户实机确认通过；详见 `docs/PHASE5D_VERIFICATION.md`。
- 计划记录：`.planning/2026-12-29-cover-cache/`。

## 应用图标（已完成、用户实机确认通过并提交）

- 裁剪用户提供的白底图标（去除四周留白，圆角外侧透明），生成 `assets/icon.png`、`assets/icon.ico`、`assets/icon-32.rgba`、`assets/icon-64.rgba`。
- 新增 `src/app_icon.rs`：Slint 窗口小图标、32×32 托盘图标、任务栏大图标（`WM_SETICON`），以及 `%LOCALAPPDATA%\bili-music-core\app.ico` 写入（`OnceLock` 防并发）。
- `ui/main.slint` 增加 `app-icon` 属性并绑定 Window.icon；`src/main.rs` 启动后重试设置任务栏大图标；`src/tray.rs` 使用新图标；`src/platform/aumid.rs` 将快捷方式 IconLocation 指向 `app.ico`。
- 验证：`cargo test` 167 passed / 9 ignored，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（22,060,032 字节）；用户实机确认标题栏、任务栏、托盘与开始菜单快捷方式图标正常；计划记录 `.planning/2026-12-29-app-icon/`。

## Phase 5E：播放历史、播放位置恢复与设置页（已完成、用户实机确认通过）

- 用户决策（2026-12-29）：侧边栏新增「最近播放」视图、保留最近 200 条并支持清空；启动恢复上次歌曲与播放位置并保持暂停，点播放从原位置继续；设置页本次包含音量与播放模式持久化、开机启动、关闭窗口行为、全局热键自定义四项。
- 实现：SQLite 迁移 v3 新增 `playback_history` 表（歌曲 id 主键、外键级联删除、`played_at`、`position_secs`）；新增通用 settings 仓储与偏好/历史服务；`PlaybackCommand::PlayQueueAt` 从指定位置开始播放；会话按进度阈值与状态变化写入 settings；新增 `ActiveView::History` 与清空历史确认；新增 `SettingsDialog`、`HotkeyRow`、`HotkeyCapture` 组件；关闭行为按设置执行最小化到托盘或直接退出；开机启动读写 `HKCU\...\Run` 的 `bili-music-core` 值；平台层热键配置化 `HotKeyConfig`，支持运行时注销/重注册与失败项回传，默认 Ctrl+Alt+P/←/→/H，仅自定义按键。
- 验证：`cargo test` lib 106 + bin 91 及集成测试全部通过（既有缓存 worker 断点续传测试并行跑偶发失败，单跑与末次全量通过），`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（23,230,464 字节）；临时 `LOCALAPPDATA` + cua-driver 实机验证搜索添加、播放、最近播放与清空、热键修改/冲突/恢复默认、开机启动注册表写入与删除、关闭窗口直接退出、重启恢复 0:29 暂停态并从 0:29 续播；用户实机确认其余功能 OK，开机启动未测试重启自启（助手已验证注册表写入/删除）；详见 `docs/PHASE5E_VERIFICATION.md`。
- 界面拆分：`ui/main.slint`（596→296 行）拆分为 `components/app_shell.slint`（主布局 266 行）、`components/header_bar.slint`（页头 87 行）、`components/library_dialogs.slint`（165 行）、`components/utility_dialogs.slint`（122 行），全部 `.slint` 文件 ≤300 行。
- 已知限制：开机启动重启自启未由用户实测；拖动音量逐次写单行 settings（风险低）；用户提出部分 UI/UX 问题后续再处理。
- 计划记录：`.planning/2026-12-29-playback-history-settings/`。

## Phase 6：队列编辑、歌单拖拽排序与批量操作（已完成、用户实机确认通过）

- 用户决策（2026-12-29）：歌单排序采用拖拽手柄；批量操作全局多选（音乐库/我喜欢的/最近播放/歌单）；队列编辑采用完整入口（面板行内上移/下移/移除/清空 + 歌曲菜单加入队列/下一首播放）。
- 队列编辑：`PlaybackQueue` 新增 `insert_next` / `move_item`；`PlaybackCommand` 新增 `QueueEnqueue`、`QueueInsertNext`、`QueueRemove`、`QueueMove`、`QueueClear`，播放 worker 处理后广播快照（移除当前项切下一首或停止，暂停态保持暂停）；队列面板增加 ↑/↓/× 与清空确认；歌曲操作菜单增加加入队列/下一首播放；空队列快照写入空会话避免重启恢复旧队列。
- 全局多选：`AppState` 增加批量模式与选中集合，头部「批量操作/完成」与批量操作条（已选 N 首、加入播放队列、下一首播放、从歌单移除、清空选择）；批量模式行内勾选框、点击切换选中；切视图/删除/重载清理选中；歌单批量移除走 `PlaylistService::remove_songs_from_playlist` 事务并弹确认。
- 歌单拖拽排序（并扩展到音乐库与「我喜欢的」自定义顺序）：新增 `WorkerCommand::MovePlaylistSong`、`MoveLibrarySong`、`MoveFavoriteSong`；歌单由服务层取全量顺序移动后写回 `playlist_songs.position`；音乐库/我喜欢的通过 `src/music/ordering.rs::ordered_ids` 合并 settings 自定义顺序（`library_custom_order` / `favorites_custom_order`），新增项默认排前；`ui/components/song_list.slint` 与 `song_row.slint` 实现行内拖动（超过 6px 触发）与手柄拖动、跟随光标的 Ghost 浮层（2px 描边纯色卡片，避免软件渲染模糊阴影卡顿）与目标高亮；新增 `queue_overlay.slint`、`bulk_actions_bar.slint`，拆分出 `queue_actions.rs`、`bulk.rs`、`bulk_bindings.rs`、`playlist_order.rs`、`service_order.rs`、`service_playlist.rs`、`music/ordering.rs`、`music/preferences_order.rs` 保持全部文件 ≤300 行。
- 验证：`cargo test` lib 117 + bin 109 及集成测试全部通过，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（23,926,272 字节）；临时 `LOCALAPPDATA` + cua-driver 验证队列编辑与清空会话、歌曲菜单入队、歌单/音乐库/我喜欢的拖拽与重启持久化、全局批量入队与歌单批量移除；用户实机确认通过；详见 `docs/PHASE6_VERIFICATION.md`。
- 计划记录：`.planning/2026-12-29-queue-playlist-editing/`。

## Phase 7：内存优化与 1 小时快速浸泡（已完成并快进合并 main 170496f；8 小时长测待后续）

- 用户决策（2026-12-29）：保留 SMTC 启动即初始化（实测延迟初始化可让空闲 WS 降约 8MB，但首次播放前媒体键/媒体卡片不可用）；先执行 1 小时快速浸泡，8 小时长测后续另行执行。
- 优化：`Cargo.toml` 新增 `[profile.release]`（`lto = true`、`codegen-units = 1`、`strip = true`，可执行文件 23,926,272 → 20,678,656 字节）；搜索/封面/缓存 worker 的 runtime 与 HTTP 客户端懒初始化；播放与缓存 worker 空闲/暂停时阻塞等待命令、去掉 100ms 轮询；封面 UI 图像缓存上限由 600 收敛为 300（与像素缓存一致，最坏约 90MB → 60MB）；`src/playback/worker.rs` 按职责拆出 `src/playback/worker_control.rs`（217 + 91 行）；新增 `scripts/soak.ps1` 浸泡脚本与 Dagu 工作流 `bili-soak`。
- 验证：`cargo test` lib 117 + bin 109 及集成测试全部通过，`cargo clippy --all-targets -- -D warnings` 通过，`cargo build --release` 通过（20,678,656 字节，2026-12-30 01:02:45）；临时 `LOCALAPPDATA` 实测启动空闲 WS 47.94MB / Private 9.80MB、播放 WS 58.08MB / Private 14.21MB；1 小时快速浸泡（Dagu run `035NAklGYG9yVYg8Axhkkb`，60 个样本）仍在播放结束，WS 57.78～59.26MB（末5较首5 +1.10MB）、Private 13.68～15.17MB（+1.19MB）、线程 19～30（稳定 19～24）、CPU 约 2.28%；最终 release 1 分钟冒烟通过（run `035NCQwDeqrYXeQKvMWntm`）；详见 `docs/PHASE7_VERIFICATION.md`。
- 提交：`170496f ⚡ 优化内存占用与空闲轮询并完成 1 小时浸泡验证`，已快进合并到 `main`（本仓库无远端，未推送）。
- 未完成：8 小时连续播放长测（用户要求后续另行执行；复用 `scripts/soak.ps1` 或 Dagu `bili-soak`，`duration_minutes=480 interval_seconds=300`）。
- 计划记录：`.planning/2026-12-29-memory-stability/`。

## Phase 5～6 后续顺序（按用户 2026-12-29 决策）

- 不做歌词：B 站唱歌类视频歌词普遍对不上，逐首调整成本高，明确不实现 PRD 3.8 歌词功能。
- 不做软件内快捷键；全局快捷键见上方 Phase 5C。
- 后续经验项按步骤推进：
  1. ~~全局快捷键（Phase 5C）~~（已完成）
  2. ~~封面缓存与封面显示（含 SMTC 封面，Phase 5D）~~（已完成）
  3. ~~播放历史与播放位置恢复、设置页/本地配置（含 UI 自定义全局热键，Phase 5E）~~（已完成）
  4. ~~队列编辑、歌单歌曲排序/批量操作等交互补齐（Phase 6）~~（已完成）
  5. 内存优化（Phase 7，已完成并待提交）与 8 小时稳定性/性能长测（待后续执行）
- 后续待补：部分 UI/UX 问题按用户后续反馈再调整（开机启动用户未测试重启自启）。
- 其余 PRD 体验与优化项见 `prd.md`。
