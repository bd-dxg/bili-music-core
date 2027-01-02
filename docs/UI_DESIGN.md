# Slint UI 设计说明（Phase 3A → Phase 3B → Phase 3C → Phase 3D）

## 1. 阶段范围与总体结构

Phase 3A 实现播放器主界面骨架、组件拆分、集中管理的模拟数据与交互原型；Phase 3B 已将模拟数据替换为真实 SQLite/MusicService 音乐库（详见第 9 节）；Phase 3C 接入真实 `AudioEngine` / `PlaybackQueue` / `BilibiliClient` 播放（详见第 10 节）；Phase 3D 新增“＋ 搜索添加”入口与 B 站搜索/添加歌曲弹窗（详见第 11 节）。

主窗口采用三区域布局：

```
+--------------------------------------------------------------+
| 自绘标题条 (36px)：应用图标 + bili-music-core | 关闭 ×             |
+--------------------------------------------------------------+
| 左侧 Sidebar (232px) | 中间内容区                            |
| 音乐库               | 页面标题 + 批量操作/搜索添加/新建歌单按钮 |
| 我喜欢的             | 歌曲列表（表头 + 歌曲行 / 空状态）    |
| 我的歌单 + 新建      | [播放队列侧栏覆盖层，可开关]          |
| 歌单列表             |                                        |
+--------------------------------------------------------------+
| 底部固定播放器 BottomPlayer (96px)                           |
| 封面/标题/作者 | 上一首 播放/暂停 下一首 | 红心 音量       |
| 当前时间 | 播放进度条 | 总时长 | 播放模式 | 队列           |
+--------------------------------------------------------------+
```

- 默认窗口：1040×700；`min-width: 760px`、`min-height: 520px`。
- 无边框窗口：`no-frame: true`、`resize-border-width: 8px`；主窗口启用 Windows 11 DWM 原生圆角并在启动时按显示器工作区居中（`src/platform/chrome.rs`），最外圈 1px `Theme.border` 自绘 8px 圆角边框与之贴合，无系统阴影；标题条可拖动窗口，四边/四角可缩放，不提供最小化/最大化按钮与双击最大化。
- 视觉风格：深/浅色自适应桌面应用（跟随 Windows 应用主题），低装饰、无动画、无系统阴影。
- 标题条：36px 高、`Theme.bg-app` 背景、无底部分隔线；左侧 16px 应用图标 + “bili-music-core” 14px/600 `Theme.text-primary`；右侧仅一个 46×36px 关闭按钮（× 为 `Theme.text-secondary`，悬停红底 `Theme.danger-solid` + 白叉；无障碍角色为“关闭”按钮），点击走现有 `close()` 请求并受“关闭到托盘”设置控制。
- 侧栏顶部不再显示品牌大字、副标题与“导航”标题，直接从导航按钮开始。
- 侧栏导航按钮为 58px 高卡片样式：左侧 32px 圆角图标底座 + 设计稿 SVG 路径绘制的矢量图标（放大镜 / 历史记录时钟，`Path` 按 20px 缩放，不依赖字体字符），右侧主标题 16px 与 14px 辅助说明；未选中为 `Theme.bg-panel` 底 + `Theme.border` 描边，悬停为 `Theme.bg-row-hover`，选中为 `Theme.accent-soft` 底 + `Theme.accent` 描边、图标底座填充 `Theme.accent`、图标白色。
- 封面占位：`CoverArt` 使用圆角纯色块 + ♪ 字符，颜色按歌曲 `accent` 索引从 6 种主题色中选择。
- 运行截图：`docs/screenshots/phase3a-main.png`。

## 2. 颜色与基础样式（ui/theme.slint）

`Theme` 全局提供统一色板与尺寸，由 `light-mode` 切换深/浅两套颜色（默认深色，跟随 Windows 应用主题）：

| 名称 | 深色 | 浅色 | 用途 |
| --- | --- | --- | --- |
| `bg-app` / `bg-sidebar` / `bg-content` / `bg-player` / `bg-panel` | `#0f131b` / `#0b0f16` / `#141923` / `#0d1119` / `#19202c` | `#f4f6fa` / `#eef1f7` / `#f8f9fc` / `#eef1f7` / `#ffffff` | 各区域背景层级 |
| `bg-input` / `bg-row-hover` / `bg-row-selected` / `bg-error` | `#1a2130` / `#1d2635` / `#223250` / `#382027` | `#ffffff` / `#e8edf6` / `#dce8ff` / `#fde8e8` | 输入框、悬停、选中、错误提示底色 |
| `border` / `border-strong` | `#232c3c` / `#34425a` | `#d9e0ec` / `#b9c4d6` | 分隔线、输入框/按钮边框 |
| `text-primary` / `text-secondary` / `text-muted` / `text-error` | `#e9eef7` / `#9aa7bd` / `#6f7c93` / `#ffc4c4` | `#17202e` / `#4d5a70` / `#7b879c` / `#b42318` | 文字层级与错误文字 |
| `accent` / `accent-hover` / `accent-soft` / `accent-text` | `#4c8dff` / `#6aa1ff` / `#263b63` / `#a9c8ff` | `#3b82f6` / `#2563eb` / `#dbe8ff` / `#1d4ed8` | 主色、悬停、选中背景、选中文字 |
| `heart` / `danger` / `danger-solid` | `#ff6b81` / `#ff7b7b` / `#d92d20` | `#e03152` / `#d92d20` / `#d92d20` | 收藏红心、危险/错误强调、关闭悬停红底 |
| `radius-sm` / `radius-md` | 6px / 10px | 6px / 10px | 控件/面板圆角 |
| `sidebar-width` / `player-height` | 232px / 96px | 232px / 96px | 布局固定尺寸 |

字体使用 Slint 默认系统字体；全产品最小字号 14px，按层级放大：页面标题 26px、标题条应用名 14px/600、弹窗标题 20px、区块标题 18px、正文 15~16px、辅助信息 14px，空状态装饰图标 34px。间距以 4/6/8/10/12/14/16/20px 为主。

## 3. Slint 组件划分

| 文件 | 组件 | 职责 |
| --- | --- | --- |
| `ui/main.slint` | `MainWindow` | 无边框窗口与 1px 圆角外框、自绘标题条挂载、窗口尺寸/标题、全局属性与回调声明、三区域组合、队列覆盖层与新建歌单弹窗挂载 |
| `ui/components/title_bar.slint` | `TitleBar` | 无边框自绘标题条：应用图标/应用名、`WindowMoveArea` 拖动区、关闭按钮（悬停红底） |
| `ui/types.slint` | `SongItem` / `PlaylistItem` / `QueueItem` | Rust→Slint 的展示数据结构 |
| `ui/theme.slint` | `Theme` | 统一颜色、圆角、尺寸常量 |
| `ui/components/cover_art.slint` | `CoverArt` | 无图片依赖的封面色块占位 |
| `ui/components/controls.slint` | `HeartButton` / `IconButton` / `FlatButton` / `SeekBar` | 收藏按钮、图标/播放按钮、文字按钮、可点击/拖动进度条 |
| `ui/components/sidebar.slint` | `Sidebar` | 左侧栏：顶部导航、歌单列表、新建歌单、底部缓存状态/管理与设置入口 |
| `ui/components/nav_button.slint` | `NavButton`（内部 `NavIcon`） | 侧栏导航卡片：自绘矢量图标（放大镜/时钟）、主标题、辅助说明、悬停/选中态与无障碍按钮角色 |
| `ui/components/playlist_row.slint` | `PlaylistRow` | 侧栏歌单行：图标、名称、数量、悬停/选中态与操作入口 |
| `ui/components/song_list.slint` | `SongList` | 表头、滚动歌曲列表、空状态提示 |
| `ui/components/song_row.slint` | `SongRow` | 单首歌曲：序号、封面、标题/作者、时长、红心、更多入口、选中/当前/悬停态 |
| `ui/components/bottom_player.slint` | `BottomPlayer` | 当前歌曲信息、播放控制、收藏、音量、进度、播放模式、队列入口 |
| `ui/components/playlist_dialog.slint` | `PlaylistDialog` | 新建歌单模态框（名称、可选描述、取消/创建） |
| `ui/components/queue_panel.slint` | `QueuePanel`（内部 `QueueRow`） | 右侧播放队列覆盖面板（当前曲目高亮、关闭、点击切换当前曲目） |
| `ui/components/search_add_dialog.slint` | `SearchAddDialog`（内部 `SearchResultRow`） | B 站搜索与添加歌曲弹窗：关键词/BV/链接输入、搜索状态、结果列表、多选、已存在标记 |
| `ui/components/cache_dialog.slint` | `CacheConsentDialog` / `CacheManageDialog` | Phase 5A 本地缓存：首次启用说明与确认弹窗；缓存管理弹窗（开关、占用/上限、失败重试、清空缓存、关闭） |
| `ui/components/sidebar.slint` | `Sidebar`（新增本地缓存状态与缓存管理入口） | 导航、我喜欢的、歌单列表、新建歌单、缓存状态/管理入口 |

组件间通信只通过属性与回调，不共享全局可变状态；所有展示数据由 `MainWindow` 从 Rust 推送下来。

## 4. Rust 模块与通信方式（Phase 3A 初版，Phase 3B 已重构，见第 9 节）

| 文件 | 职责 |
| --- | --- |
| `src/main.rs` | 创建 `MainWindow` 与 `UiController`，绑定回调、初始同步、显示窗口、创建托盘、运行事件循环；保留 `toggle-play` / `quit-app` 以兼容 `src/tray.rs` |
| `src/ui/mod.rs` | 声明并导出 `UiController` 与内部模块；挂载单元测试 |
| `src/ui/mock.rs` | 集中定义 `MockSong` / `MockPlaylist`、10 首模拟歌曲、3 个模拟歌单、时间格式化 |
| `src/ui/state.rs` | `AppState`：当前视图、选中/当前歌曲、收藏、播放状态、进度、音量、4 种播放模式、歌单创建与过滤逻辑（不直接依赖 Slint） |
| `src/ui/render.rs` | `AppState::sync(&MainWindow)`：把状态转换为 `SongItem` / `PlaylistItem` / `QueueItem` 模型及播放器/页头属性 |
| `src/ui/controller.rs` | `UiController`：注册全部 Slint 回调，把操作委托给 `AppState` 并触发 `sync` |
| `src/ui/state_tests.rs` | 纯状态单元测试：初始数据、视图切换、收藏/选歌/新建歌单、4 种播放模式、进度/音量边界 |

### 通信流程

```
Slint 用户操作
  → MainWindow callback（如 select-song / toggle-play / create-playlist）
  → UiController 注册的 Rust 闭包
  → 修改 RefCell<AppState>
  → AppState::sync(ui) 生成 ModelRc<SongItem/PlaylistItem/QueueItem> 并 set_* 属性
  → Slint 重新渲染
```

- Rust 只通过 `slint::ModelRc` + `VecModel` 与生成的结构体类型推送数据，Slint 不直接调用 SQLite/网络/音频。
- 新建歌单输入框使用 Slint 双向绑定（`<=>`），重置表单由 Rust 设置对应属性完成。
- 弹窗与队列面板的“是否显示”属于纯展示状态，保留在 `MainWindow` 的 `playlist-dialog-open` / `queue-open` 属性中；其余业务数据由 Rust 管理。

## 5. 模拟数据（Phase 3A 历史记录；Phase 3B 已删除 `src/ui/mock.rs`，正式运行不再使用模拟数据）

- **歌曲（10 首）**：`夜航星`、`Never Gonna Give You Up`、`晴天`、`Lemon`、`起风了`、`City of Stars`、`如愿`、`Viva La Vida`、`光年之外`、`A Thousand Years`。每首包含 `id`、`title`、`artist`、`duration`（秒）、`favorite`、`accent`（0~5 封面色块索引）。
- **歌单（3 个）**：
  - `睡前放松`（夜晚循环的安静歌单）：歌曲 1、3、5、7
  - `通勤节奏`（路上听的轻快旋律）：歌曲 2、4、6、8
  - `循环收藏`（百听不厌的旋律）：歌曲 1、4、8、9、10
- 初始状态：当前歌曲/选中歌曲为 id=1《夜航星》，播放状态为暂停，进度 0，音量 70%，播放模式为“列表循环”。
- 模拟数据集中放在 `src/ui/mock.rs`，Slint 内不散落任何模拟内容。

## 6. 已实现交互

1. 左侧“音乐库 / 我喜欢的”导航切换，内容区标题、副标题与列表同步更新。
2. 左侧歌单点击切换到对应歌单详情；新建歌单自动进入其详情页。
3. 顶部“＋ 新建歌单”或侧栏“＋ 新建”打开模态框，可输入名称/描述，确认后在侧栏新增歌单（0 首）并重置输入。
4. 点击歌曲行切换当前选中/当前歌曲，底部播放器同步歌曲信息并重置模拟进度。
5. 点击歌曲行红心或底部红心切换模拟收藏；在“我喜欢的”视图中取消收藏后该歌曲从列表消失。
6. 底部“播放/暂停”按钮切换模拟播放状态。
7. 上一首/下一首按当前播放模式切换模拟当前歌曲；单曲循环保持当前曲目并重置进度，顺序播放在两端不越界，列表循环回绕，随机播放不连续重复当前曲目。
8. 点击/拖动进度条修改模拟播放进度并换算当前时间。
9. 点击/拖动音量条修改模拟音量并显示百分比。
10. 播放模式按钮在顺序播放、单曲循环、列表循环、随机播放之间循环切换。
11. 点击“队列”打开/关闭右侧模拟播放队列面板；队列显示全部 10 首、当前曲目高亮，支持点击切换当前曲目。

删除歌曲/删除歌单等危险操作本阶段仅保留视觉入口（歌曲行末的 `···` 与歌单行末的 `···`），不执行真实删除。

## 7. 后续接入位置

### Phase 3B（已完成）

- 模拟数据已删除，真实 MusicService 数据接入方式、后台线程通信、刷新策略与新增弹窗见第 9 节。
- 音乐库/收藏采用每页 100 首“加载更多”，歌单按 `position` 顺序展示；添加歌曲弹窗暂限最近 500 首。

### Phase 3C（已完成，详见第 10 节）

- **播放控制**：`UiController` 的播放相关回调通过 `PlaybackCommand` 发送给 `PlaybackController`，由其独占 `AudioEngine` 与 `PlaybackQueue`；Slint UI 不直接操作引擎。
- **进度同步**：`PlaybackController` 后台线程约 200ms 通过 `PlaybackEvent::Progress` 推送进度，UI 只更新 `playing` / `progress-ratio` / `current-time` 三个属性，不重建列表模型；无 UI 高频轮询引擎。
- **歌曲来源**：播放时由 `BilibiliClient` 解析有效 `TrackSource`（播放 URL 不写入数据库）；队列项只保存歌曲 ID/BVID/CID 等元数据。
- **错误处理**：网络/解码/设备错误以 UI 提示条展示，不阻塞 UI 线程；设备错误时丢弃引擎并在下次播放重建，完整热拔插留待 Phase 4。

### Phase 3D（已完成，详见第 11 节）

- 新增“＋ 搜索添加”入口与独立弹窗（与歌单内「添加歌曲」本地选歌弹窗区分）：支持关键词、BV 号、B 站视频链接（含短链）输入，后台搜索/解析，展示标题/UP 主/封面色块/BV 号/时长/播放量（不足 1 万显示原数，万/亿保留 1 位小数）与加载/错误/空状态。
- 搜索结果多选/单首添加到音乐库；复用 `MusicService::LibraryService::add_song` 与 `(bvid, cid)` 去重；已存在歌曲在结果中标记且不可重复添加。
- 添加成功刷新音乐库/当前视图；在音乐库双击即可播放，播放 URL 仍在真正播放时由 `BilibiliClient` 解析。
- 详细范围与验收见 `docs/ROADMAP.md` Phase 3D 与 `docs/PHASE3D_VERIFICATION.md`。

## 8. 已知限制（Phase 3D 更新）

- 已接入真实 B 站播放与 B 站搜索/添加歌曲（播放 URL 在播放时解析，不写入数据库）。
- 搜索结果显示封面色块占位，不加载网络图片；封面 URL 已规范化为 HTTPS 并入库，真实图片缓存留待 Phase 5。
- 关键词搜索仅取第一页前 20 条，逐条获取视频详情（CID）约 1.7–3.7s，无分页/加载更多；只添加视频第一 P。
- 主界面不再提供本地歌曲搜索框，仅保留顶部“＋ 搜索添加”用于 B 站网络搜索添加歌曲。
- 新建歌单名称为空时由 Service 拒绝，弹窗保持打开并显示“歌单名称不能为空”。
- 添加歌曲弹窗（歌单内本地选歌）仅加载最近 500 首歌曲，暂无弹窗内搜索/分页。
- 媒体控制符号（如 `⏮`/`♫`）在部分字体下不出字形，底部播放器改用 `«` / `播放/暂停` / `»` 文本按钮，避免软件渲染器字体回退问题。
- `src/main.rs` 保留 `#[allow(dead_code)] mod audio;` 以保持 Phase 0 `src/audio.rs` 与 `hound` 依赖不变，不参与正式播放；正式播放路径为 Slint UI → UiController → PlaybackController → AudioEngine。
- 播放控制已接入真实引擎与队列；播放中单击歌曲仅选中，双击（或队列点击）切歌；当前曲目与队列项保持同步。
- Slint `min-width`/`min-height` 已配置（760×520）；程序化 `SetWindowFrame` 可绕过系统约束，真实鼠标拖拽的最小尺寸限制未做自动化验证，需手动确认。
- `ui/main.slint` 增至约 456 行（Phase 3B 遗留的拆分建议仍待后续安排；Phase 5A 后约 484 行）。

## 9. Phase 3B 真实音乐库接入更新

### 9.1 模块职责

| 文件 | 职责 |
| --- | --- |
| `src/ui/model.rs` | UI 展示数据、命令/事件、弹窗临时状态结构 |
| `src/ui/error.rs` | `MusicError`/打开失败到中文短提示的映射与错误日志 |
| `src/ui/service.rs`、`service_query.rs` | 执行 `WorkerCommand`；装载列表/歌单/候选歌曲；调用 MusicService |
| `src/ui/worker.rs` | 单后台线程持有 MusicService，串行处理命令并回传事件 |
| `src/ui/actions.rs`、`dialogs.rs` | 导航、收藏、弹窗与表单操作的命令构造 |
| `src/ui/events.rs`、`playlist_events.rs` | 处理 worker 事件、按刷新策略更新状态并生成后续命令 |
| `src/ui/state.rs`、`playback_state.rs` | `AppState` 与 UI 状态（Phase 3C 播放状态由 PlaybackEvent 同步，playback_state 负责播放命令/事件转换） |
| `src/ui/render.rs`、`render_text.rs`、`render_apply.rs` | 状态快照、文案/空状态/分页信息与 Slint 属性/模型推送 |
| `src/ui/controller.rs`、`bindings.rs`、`dialog_bindings.rs` | worker 连接、Slint 回调注册 |
| `src/ui/*_tests.rs`、`test_support.rs` | 使用独立数据库的 UI/Service 集成测试 |

### 9.2 数据流与线程通信

```text
Slint 回调 → UiController/AppState → WorkerCommand → LibraryWorker 线程
  → MusicService → Repository → SQLite
  → WorkerEvent → slint::invoke_from_event_loop → AppState → UiSnapshot → Slint
```

- 后台线程独占数据库连接；UI 线程不直接读写 SQLite，不使用周期轮询。
- 请求携带递增 token，过期响应丢弃。
- 数据库打开/迁移/读取失败通过 `Fatal` 事件显示“音乐库无法加载”和中文原因，不退回模拟数据。

### 9.3 新增交互与弹窗

- `ConfirmDialog`：删除歌单/清空历史等确认。
- `SongActionsDialog`：歌曲操作入口，提供「加入播放队列」「下一首播放」与歌单内移除（「我喜欢的」显示为「取消收藏」），不再提供独立的删除歌曲入口。
- `AddSongsDialog`：添加歌曲到当前歌单，多选、已加入歌曲标记不可选。
- `PlaylistDialog` 扩展为新建/编辑两用，显示错误文本并支持删除入口。
- 主内容区新增统一 notice 条、加载指示与“加载更多”按钮；`QueuePanel` 文案由模拟队列改为当前列表（Phase 3C 进一步改为播放队列）。

### 9.4 刷新与错误反馈

- 收藏操作更新当前列表/播放器收藏状态、刷新歌单计数；当前打开「我喜欢的」歌单时重新加载列表；失败重新读取实际状态并刷新视图。
- 歌单 CRUD 刷新导航；创建/删除歌单同时切换或刷新当前页面；添加/移除歌单歌曲刷新歌单详情与计数；在「我喜欢的」歌单内添加/移除歌曲时同步红心状态与计数。
- 从歌单移除/取消收藏后刷新当前视图与歌单计数；若歌曲已不再属于任何歌单，服务层一并删除歌曲本体，界面清理缓存并刷新当前视图与播放栏引用。
- 所有错误保留完整日志，界面只展示简短中文提示；弹窗内表单错误保持弹窗与用户输入。

## 10. Phase 3C 真实播放器接入更新

### 10.1 新增模块

| 文件 | 职责 |
| --- | --- |
| `src/playback/types.rs` | `PlaybackItem`、`PlaybackStatus`、`QueueSnapshot`、`PlaybackCommand`、`PlaybackEvent` |
| `src/playback/controller.rs` | `PlaybackController` 对外句柄：命令发送、后台线程创建与 Shutdown |
| `src/playback/worker.rs`、`worker_poll.rs`、`worker_recovery.rs` | 播放状态机与休眠恢复：挂起后设备/网络瞬时错误按 500ms 重试（最长 20s）、监测播放是否真正开始、保留位置、超时后点击播放按保存位置续播 |
| `src/playback/backend.rs` | `AudioSink`/`SourceProvider` 抽象、真实 `AudioEngine` 适配、B 站音源提供器 |
| `src/ui/playback_state.rs` | `AppState` 播放命令构造与播放事件处理 |
| `src/audio_core/stats.rs`、`decoder_tests.rs` | 从 engine/decoder 拆出的统计结构与测试 |

### 10.2 数据流

```text
Slint 回调 → UiController/AppState → PlaybackCommand → PlaybackController 后台线程
  → AudioEngine（audio-control → audio-net/audio-decode → PcmRing → CPAL）
  → PlaybackEvent（Queue/State/Progress/Error）→ slint::invoke_from_event_loop
  → AppState → UI 属性/模型同步
```

- 播放进度由 `Progress` 事件约 200ms 推送，只更新 `playing` / `progress-ratio` / `current-time`。
- 队列面板展示真实 `PlaybackQueue`；当前曲目随 `Queue` 事件同步，自动下一首后列表当前标记与底部播放器一致。
- 底部播放/暂停在活跃会话下始终切换暂停/恢复；播放中单击歌曲仅选中，双击（450ms 内两次单击）或点击队列项切歌；URL 过期与失败在错误条中以简短中文提示。

### 10.3 验证与已知限制

详见 `docs/PHASE3C_VERIFICATION.md`。要点：真实 B 站播放/暂停/恢复/Seek/音量/模式/队列/自动下一首/失败提示/双击播放手工验证通过；托盘左键显示窗口验证通过，托盘菜单「播放 / 暂停」未手工点通；播放时 Working Set 约 42–44 MB，高于 30 MB 左右目标；Seek 对超长合集远距离定位耗时较高。

## 11. Phase 3D B 站搜索与添加歌曲更新

### 11.1 新增模块

| 文件 | 职责 |
| --- | --- |
| `src/bilibili/input.rs` | 输入分类（关键词/BV 号/视频链接/短链）、标题去标签、封面规范化、时长文本解析 |
| `src/bilibili/search.rs` | 关键词搜索、`view` 详情补齐、短链解析、访客 Cookie 提取（仅内存） |
| `src/ui/search_worker.rs` | 独立搜索线程（Tokio 运行时 + BilibiliClient），`SearchCommand`/`SearchEvent`，可注入测试数据源 |
| `src/ui/search_dialog.rs` | 搜索弹窗状态：提交搜索、过期结果丢弃、结果选择、存在性回填、批量添加与提示/刷新 |
| `ui/components/search_add_dialog.slint` | 搜索添加弹窗（输入框、搜索按钮、结果行、已存在标记、底部添加按钮） |

### 11.2 数据流与交互

- 顶部“＋ 搜索添加”打开弹窗；输入关键词、BV 号、B 站视频链接或 `b23.tv` 短链后点击搜索或回车提交。
- 搜索在独立线程执行，弹窗显示“搜索中…”/“正在搜索 B 站视频…”，不阻塞界面与数据库 worker；每次搜索携带递增 token，过期结果丢弃。
- 搜索结果返回后向 `LibraryWorker` 查询 `(bvid, cid)` 是否存在，已存在项显示“已在音乐库”且不可勾选。
- 勾选一首或多首后“添加到音乐库”：`AddLibrarySongs` 携带歌曲元数据与 token，交给 `LibraryWorker` 复用 `add_song` 入库并按 `(bvid, cid)` 去重；完成后关闭对应弹窗、显示“已添加 N 首歌曲…”提示并刷新当前视图。
- 添加成功后在音乐库双击歌曲即可播放；播放 URL 仍只在播放时由 `BilibiliClient`/`BilibiliTrack` 解析，不写入数据库。
- 错误（无效 BV 号、非 B 站链接、网络/风控、解析失败、数据库错误）以简短中文提示展示，不泄露 Cookie 或签名 URL。

### 11.3 验证与已知限制

详见 `docs/PHASE3D_VERIFICATION.md`。要点：`cargo test` 132 passed / 9 ignored、clippy 通过、release 构建 20,997,120 字节；真实关键词/BV/视频链接搜索、重复标记、无效 BV 提示、单首/批量添加、添加后双击真实播放与进度前进手工验证通过；短链真实跳转未手工验证，封面为色块占位不加载网络图片，只添加第一 P、无分页。

## 12. Phase 4 Windows 集成更新

### 12.1 新增模块与接入

| 文件 | 职责 |
| --- | --- |
| `src/platform/{mod,types,smtc,win,window}.rs` | 平台线程与隐藏窗口、SMTC 初始化/按钮事件/元数据/时间线、电源广播（Suspend/Resume）、命令去重节流、退出 join；非 Windows 为空实现 stub |
| `src/ui/platform.rs` | `AppState` 平台事件映射（媒体键/挂起暂停/恢复续播）与 SMTC 同步、平台事件回 UI 线程分发 |
| `src/ui/dispatch.rs` | 后台线程事件（Worker/搜索/播放）经 UI 线程分发与界面刷新 |
| `src/ui/platform_tests.rs` | 平台事件状态测试（媒体键映射、空状态边界、挂起/恢复、重复恢复、显式播放清空、SMTC 状态映射） |
| `src/playback/tests_recovery.rs` | 5 项休眠恢复测试（重建引擎续播、无队列空操作、瞬时设备错误重试、网络错误重试保留位置、超时后按保存位置续播及再次失败保留位置） |
| `src/tray.rs` | 托盘菜单新增“上一首 / 下一首”，tooltip 改为 `bili-music-core`；“显示主窗口”与左键点击先解除最小化再显示 |

### 12.2 数据流

```text
平台线程（SMTC 按钮 / WM_POWERBROADCAST）
  → slint::invoke_from_event_loop → AppState::handle_platform_event
  → PlaybackCommand（Play/Pause/Next/Previous/RecoverAfterSuspend）→ 播放控制器
  → PlaybackEvent → AppState 更新 → SMTC 元数据/状态/时间线同步 + UI 刷新
```

- 沿用应用内音量，不实现开机启动，SMTC 暂不显示封面。
- 挂起时仅播放中才暂停并记录位置；唤醒时重建音频引擎并按原位置继续播放；恢复启动阶段遇到的设备/网络/HTTP 瞬时错误每 500ms 重试最长 20 秒，超时后点击播放从保存位置续播（再次失败仍保留位置）。

### 12.3 验证与已知限制

未知问题跟进：Windows 11 系统媒体卡片顶部显示“未知应用”（未打包 Win32 应用未设置 AppUserModelID），不影响控制功能，已列为后续待办（见 ROADMAP）。

详见 `docs/PHASE4_VERIFICATION.md`。自动化验证：`cargo test` 146 passed / 9 ignored、clippy 通过、release 构建 21,104,128 字节。实机验证：媒体键/媒体卡片、托盘菜单（含最小化后恢复窗口）、睡眠唤醒原位置续播与退出均通过。挂起位置存在约 200ms 级误差；平台 Win32 集成不做自动化桌面测试。

## 13. Phase 5A 本地音频缓存 UI 更新

### 13.1 新增界面与状态

| 文件 | 职责 |
| --- | --- |
| `ui/components/cache_dialog.slint` | `CacheConsentDialog`（首次启用说明：仅个人本地使用、不提供导出/分享、不绕过会员/付费/地区限制、5GB 上限与可关闭清空、超过 60 分钟的超长视频不缓存）与 `CacheManageDialog`（已启用状态、占用/上限、已缓存/失败数量、启用/关闭缓存、重试失败、清空缓存、关闭） |
| `ui/components/song_row.slint` | 歌曲时长前新增缓存状态文字（缓存中/已缓存/缓存失败，失败红色） |
| `ui/components/queue_panel.slint` | 队列项显示缓存状态文字 |
| `ui/components/sidebar.slint` | 底部显示本地缓存“已启用/未启用”与“缓存管理”入口 |
| `src/ui/cache.rs`、`cache_tests.rs` | 缓存事件/命令/弹窗状态与文案格式化（字节单位、状态文本）；UI 状态测试 |
| `src/ui/controller.rs`、`dispatch.rs`、`dialog_bindings.rs` | `CacheWorker` 连接与事件分发、缓存回调绑定、添加/入歌单触发 `EnqueueSongIds`；移除/取消收藏导致歌曲删除时触发 `RemoveKeys` |
| `src/ui/model.rs`、`state.rs`、`render.rs`、`render_apply.rs` | `UiSong`/模型新增缓存状态字段、摘要属性与确认弹窗 `ClearCache` 动作 |

### 13.2 数据流与交互

- 启动时 `CacheWorker` 发出 `CacheEvent::Summary`；若从未确认过首次说明（`cache_consent_seen` 为假）则弹出 `CacheConsentDialog`。默认缓存关闭；选择“同意并启用”后写入启用/已确认设置并触发音乐库未缓存旧歌补缓存；选择“暂不启用”仅记录已确认、保持在线流式播放。
- 搜索添加到音乐库、歌单内添加歌曲通过 UI 状态生成 `EnqueueSongIds` 缓存命令；从歌单移除或取消收藏导致歌曲被删除时生成 `RemoveKeys`，经 `dispatch_from_worker` / `apply_commands` 发送给缓存 worker。
- 缓存 worker 状态变化通过 `CacheEvent`（Summary / EntryChanged / EntryRemoved / Cleared）回 UI 线程，更新 `AppState` 歌曲与状态映射并刷新模型；列表加载时同时从 `audio_cache` 表读取初始状态。
- 缓存管理弹窗展示启用状态、占用/上限（默认 5.00 GB）、已缓存/失败首数；“清空缓存”复用 `ConfirmDialog` 二次确认后发送 `CacheCommand::Clear`；失败数量大于 0 时显示“重试失败”。
- 关闭缓存仅停止新增后台下载与播放写缓存，已缓存文件保留；清空缓存删除本机音频文件与元数据；更换/离线环境不影响在线流式播放。

### 13.3 验证与已知限制

详见 `docs/PHASE5A_VERIFICATION.md`。自动化：lib 89 + bin 60 + 集成 17 = 166 passed / 9 ignored，clippy 通过，release 通过（21,744,128 字节）。临时 `LOCALAPPDATA` 手工验证：首次启用说明弹窗、搜索添加后行内显示“已缓存”、本地文件播放进度推进、重启持久化、缓存管理占用显示、清空缓存与关闭缓存均通过。已知限制：缓存上限目前仅通过数据库设置（`cache_limit_bytes`）调整，界面固定展示默认 5GB，暂无修改上限入口；清空缓存后正在播放的未缓存歌曲在流完整结束前仍可能重新写入缓存（视频流不中断）。

## 14. Phase 5E 播放历史、播放位置恢复与设置页 UI 更新

### 14.1 新增界面与模块

| 文件 | 职责 |
| --- | --- |
| `ui/components/settings_dialog.slint` | 设置弹窗：左侧关闭窗口行为（最小化到托盘 / 直接退出）、音量/播放模式自动保存说明、全局快捷键列表、错误提示；右侧关于与更新区（当前版本、更新方式、状态、检查更新，见第 16 节）；底部左侧「导出数据」「导入数据」按钮，右侧恢复默认热键与关闭 |
| `ui/components/hotkey_row.slint` | 设置弹窗内的单行热键展示（动作名、当前组合、修改按钮） |
| `ui/components/hotkey_capture.slint` | 热键捕获面板：输入单个字母/数字或点方向键按钮、确定/取消，捕获时替换热键列表避免弹窗溢出 |
| `ui/components/sidebar.slint` | 新增「最近播放」导航入口与「设置」按钮 |
| `ui/main.slint` | 窗口对外属性/回调声明与转发：挂载 AppShell 与两个弹窗层（≤300 行） |
| `ui/components/app_shell.slint` | 主界面布局：Sidebar + 内容区（HeaderBar / 通知条 / SongList / QueuePanel）+ BottomPlayer |
| `ui/components/header_bar.slint` | 页头区域：页面标题/副标题、加载提示、清空历史、批量操作与搜索添加/添加/新建按钮 |
| `ui/components/library_dialogs.slint` | 音乐库/歌单/搜索相关模态弹窗层（Playlist/Confirm/SongActions/AddSongs/SearchAdd） |
| `ui/components/utility_dialogs.slint` | 缓存与设置相关模态弹窗层（CacheConsent/Settings/CacheManage） |
| `src/ui/settings.rs`、`settings_bindings.rs`、`settings_tests.rs` | 设置弹窗状态、关闭行为/热键捕获校验与持久化、平台热键更新、失败项提示、测试 |
| `src/ui/playback_events.rs`、`src/ui/service_history.rs` | 播放事件写入历史与会话节流保存；历史视图加载与启动恢复会话组装 |
| `src/music/preferences.rs`、`preferences_session.rs`、`history.rs` | 偏好与服务会话持久化、播放历史服务 |
| `src/platform/types.rs` 等 | `HotKeyConfig` 热键配置与平台层动态注册 |

### 14.2 交互与数据流

- 侧边栏「最近播放」切换到历史视图：按最近播放时间倒序展示并支持清空历史（复用 ConfirmDialog 二次确认）；空状态提示“还没有播放历史”；歌曲被移除/删除后条目自动消失。
- 播放开始时记录历史（重复播放更新播放时间，最多 200 条）；播放进度变化按 ≥5 秒或状态变化触发会话保存，退出前额外保存当前进度。
- 启动时加载偏好与会话：恢复当前歌曲与进度并保持暂停，点播放通过 `PlayQueueAt` 从原位置继续；音量与播放模式变更即持久化。
- 设置弹窗：「修改」某热键后进入捕获面板（不改变弹窗高度），输入字母/数字或点方向键；重复按键或非法输入在弹窗内显示错误并保留捕获态；保存后立即向平台线程发送 `UpdateHotKeys` 注销旧注册并按新配置注册，注册失败项通过 `HotKeysUpdated` 事件回传并在弹窗提示。
- 关闭行为：主窗口关闭请求读取共享设置，选择「直接退出」时先保存播放会话再退出事件循环，否则保持隐藏到托盘。

### 14.3 验证与已知限制

详见 `docs/PHASE5E_VERIFICATION.md`。`ui/main.slint` 已按职责拆分为 `app_shell.slint`（布局）、`header_bar.slint`（页头）、`library_dialogs.slint` / `utility_dialogs.slint`（弹窗层），全部 `.slint` 文件均 ≤300 行；拖动音量逐次写 settings 单行；部分 UI/UX 问题后续再调整。

## 15. Phase 6 队列编辑、歌单拖拽排序与批量操作 UI 更新

### 15.1 新增与调整的界面模块

| 文件 | 职责 |
| --- | --- |
| `ui/components/queue_panel.slint` | 队列行增加 ↑ / ↓ / × 操作按钮与缓存状态；面板顶部「清空」按钮（确认后清空队列）；当前曲目保持高亮 |
| `ui/components/queue_overlay.slint` | 右侧队列面板覆盖层，集中转发队列选择/移除/上移/下移/清空回调 |
| `ui/components/bulk_actions_bar.slint` | 批量操作条：已选 N 首、加入播放队列、下一首播放、从歌单移除（仅歌单视图）、清空选择 |
| `ui/components/header_bar.slint` | 新增「批量操作 / 完成」切换按钮 |
| `ui/components/song_row.slint` | 批量模式勾选框（矩形绘制）；歌单可重排时显示加宽拖动手柄（三条横条）与拖拽状态，行内按住移动超过 6px 也可拖拽；拖拽目标行顶部高亮 |
| `ui/components/song_list.slint` | 管理拖拽起点/目标索引并回调 `reorder(from, to)` |
| `ui/components/song_actions_dialog.slint` | 新增「加入播放队列」「下一首播放」按钮，弹窗高度 330px |
| `ui/components/app_shell.slint`、`ui/main.slint` | 接入批量操作条、队列覆盖层与拖拽/批量回调转发 |
| `src/ui/queue_actions.rs`、`bulk.rs`、`bulk_bindings.rs`、`playlist_order.rs`、`service_playlist.rs` | 队列编辑命令与菜单入队、批量选择状态与命令、批量绑定、歌单移动命令与全量重排服务 |

### 15.2 交互与数据流

- 队列面板：行内 ↑/↓ 调整顺序（保持当前歌曲播放不中断、当前索引跟随）；× 移除（移除当前项时切到下一首或停止，暂停态保持暂停）；顶部「清空」弹出确认弹窗后停止播放并清空；队列为空时写入空会话，重启不再恢复旧队列。
- 歌曲操作菜单：新增「加入播放队列」（追加末尾）与「下一首播放」（插入当前之后，无当前项时插到开头）；只修改队列不自动切歌。
- 全局批量：头部「批量操作」进入批量模式，歌曲行显示勾选框，点击行切换选中；操作条显示已选数量并提供入队/下一首播放/从歌单移除/清空选择；切视图、歌曲被删除或视图重载时清理失效选中；歌单批量移除弹确认后由服务层事务移除，不再属于任何歌单的歌曲一并删除。
- 歌单拖拽排序：`content_area` 对歌单（含「我喜欢的」系统歌单）计算 `reorderable`，音乐库同样支持；按下手柄或在歌曲行空白处按住并移动超过 6px 进入拖拽（普通点击保持选中），拖动中显示跟随光标的 Ghost 浮层（2px 主题色描边纯色卡片，避免软件渲染模糊阴影卡顿），松手后按视图发 `MovePlaylistSong` / `MoveLibrarySong`；歌单（含「我喜欢的」）写回 `playlist_songs.position`，音乐库将自定义顺序存入 settings（首次拖动后生效，默认仍按添加时间倒序，新增歌曲置前）。

### 15.3 验证与已知限制

详见 `docs/PHASE6_VERIFICATION.md`。自动化 lib 117 + bin 109 + 集成测试全部通过，clippy 通过，release 通过（23,926,272 字节）；临时 `LOCALAPPDATA` + cua-driver 验证拖拽排序与重启持久化、队列编辑与清空会话、批量入队与歌单批量移除；用户实机确认通过。已知限制：批量操作不含批量删除与批量加入歌单；搜索过滤时不可拖拽重排。

## 16. 自动更新设置与启动检查 UI 更新

### 16.1 新增与调整的界面模块

| 文件 | 职责 |
| --- | --- |
| `ui/components/settings_update_section.slint` | 设置弹窗右侧「关于与更新」区：应用图标/名称/当前版本、更新方式三档按钮（关闭 / 仅提示 / 静默更新）、状态与检查更新按钮、支持作者赞赏码卡片 |
| `assets/reward-code.png`、`src/app_icon.rs` | 内嵌的微信赞赏码图片与解码/缩放加载（`reward_image`，在 132×132 白色圆角卡片内展示 120×120） |
| `ui/components/settings_dialog.slint` | 改为 700×520 双栏弹窗：左侧关闭行为与热键区，右侧内嵌 `SettingsUpdateSection`（头部标题与底部按钮保留） |
| `ui/components/settings_dialog.slint`、`src/backup/`、`src/ui/backup_tests.rs` | 设置底栏新增「导出数据」「导入数据」：系统文件对话框选路径（rfd），导出为 JSON（歌曲库/歌单/设置/历史，不含缓存）；导入先弹确认再覆盖，导入前自动备份到 `backup-before-import-*.json`，成功后提示并自动重启加载新数据 |
| `ui/components/controls.slint` | `FlatButton` 新增 `enabled` 属性（默认 true），禁用时弱化文字与边框且不响应点击 |
| `ui/components/main_dialogs.slint` | 主窗口模态弹窗层组合（`LibraryDialogs` + `UtilityDialogs`）与回调转发，使 `main.slint` 只保留窗口壳与主布局 |
| `ui/components/utility_dialogs.slint`、`ui/main.slint` | 透传更新模式、当前版本、状态文本、按钮可用性与标签属性，转发 `set-update-mode(int)` / `check-update` 回调；`main.slint` 挂载 `MainDialogs` |
| `src/ui/update.rs`、`update_ui_tests.rs` | 更新状态枚举与文案（`Idle` / `Checking` / `UpToDate` / `Available` / `Downloading` / `Staged` / `Failed`）、模式切换命令、手动/启动检查入口与测试 |
| `src/ui/update_worker.rs`、`update_worker_tests.rs` | 独立更新线程：清单检查、仅提示模式上报新版本、静默模式下载进度节流与暂存事件，可注入检查/暂存以便单测 |
| `src/update/{mode,check}.rs`、`src/music/preferences.rs` | 更新模式 `off/notify/silent`（默认 silent）及 `settings.update_mode` 持久化；清单检查（镜像回退、验签、版本比较） |
| `src/ui/{controller,controller_hooks,dispatch,render,render_apply,settings,settings_bindings,state}.rs`、`src/main.rs` | 更新 worker 连接与事件分发、设置区属性绑定、启动后延迟 3 秒一次性检查、静默模式退出时交接暂存包（不自动重启，下次启动生效） |

### 16.2 交互与数据流

- 设置弹窗右侧显示应用图标、名称、版本与「更新方式」三档按钮以及「支持作者」赞赏码；点击模式按钮立即写入 `settings.update_mode` 并刷新按钮选中态。
- 更新方式：`关闭` 时状态显示「自动更新已关闭」且检查按钮禁用；`仅提示` 时检查到新版本显示「发现新版本 vX（仅提示模式，不自动下载）」；`静默更新`（默认）时后台下载并暂存，状态显示下载百分比，完成后提示「将在退出程序时自动安装，下次启动生效」。
- 启动 3 秒后触发一次延迟检查（关闭模式跳过）；手动点击「检查更新」在检查/下载期间禁止重入，失败显示原因并可「重试」。
- 检查与下载在独立后台线程执行，进度按 5% 粒度通过 UI 事件刷新，不阻塞播放与数据库 worker；静默模式退出时再次校验暂存包并交给替换脚本，脚本只覆写 exe 不自动重启，用户下次自行启动即运行新版本。

### 16.3 验证状态

- 自动化：`cargo test` 全部通过（lib 153 + bin 119，含更新核心/`update_worker`/设置状态/模式持久化测试），`cargo clippy --all-targets -- -D warnings` 通过。
- 使用临时 `LOCALAPPDATA`/`APPDATA` + `cua-driver` 观察设置弹窗：双栏布局无裁剪，当前版本/三档模式/状态文本显示正常；关闭模式禁用按钮、仅提示模式检查中状态与失败原因可显示。
- 三档模式与更新状态、赞赏码显示效果已由用户实机确认。

## 17. 跳转原视频

### 17.1 新增与调整的界面模块

| 文件 | 职责 |
| --- | --- |
| `ui/components/song_row.slint` | 作者后方显示 BV 号（14px 弱化色），可点击打开原视频；悬停时变主题强调色，带无障碍按钮语义 |
| `ui/components/search_result_row.slint` | BV 号改为可点击，点击后打开原视频（合集首行与分 P 行同样可点） |
| `ui/components/{song_list,search_page,content_area,app_shell}.slint`、`ui/main.slint` | 逐层转发 `open-video(id)` / `open-search-video(key)` 回调 |
| `ui/types.slint` | `SongItem` 增加 `bvid`，`SearchResultItem` 增加 `page`（分 P 序号，0 表示无） |
| `src/platform/link.rs`、`src/platform/mod.rs` | `open_in_browser`：Windows `ShellExecuteW` 调起默认浏览器，非 Windows 返回不支持 |
| `src/bilibili/input.rs` | `watch_url(bvid, page)`：仅接受合法 BV 号，拼 `https://www.bilibili.com/video/{bvid}`，带分 P 时加 `?p=N` |
| `src/ui/video_link.rs`、`video_link_tests.rs` | `song_video_url` / `search_video_url`：按歌曲 id 或搜索 key 取 BV 号与分 P 拼链接 |
| `src/ui/service_add.rs`、`service_query.rs` | 添加歌曲时把分 P 序号写入 `songs.extra_json` 的 `page` 字段，列表加载时还原到 `UiSong.page` |
| `src/ui/{bindings,controller,model,render_models}.rs` | 绑定两个打开回调、`UiController::open_url` 调浏览器并在失败时提示 |

### 17.2 交互与数据流

- 入口一：搜索页每条结果行的 BV 号可点击（含合集首行、分 P 行），直接跳到对应视频；分 P 行带 `?p=N` 定位。
- 入口二：音乐库/「我喜欢的」/歌单/最近播放的歌曲行，作者右侧显示 BV 号，点击打开原视频；歌曲带分 P 序号时同样带 `?p=N`。
- 打开失败（缺少有效 BV 号或调起浏览器失败）时在界面提示条显示原因，不影响播放与其他操作。
- 链接只由合法 BV 号拼接、域名固定为 `https://www.bilibili.com/`，不接受用户输入的整串 URL 直接外开。
- 带 `?p=N` 的链接搜索只返回单个分 P：结果里没有合集首行可展开，该卡不再按「分 P 默认折叠」过滤，直接显示并可勾选添加。

### 17.3 验证状态

- `cargo test` 全部通过（新增 `video_link_tests` 4 项：链接拼接与非法 BV 拒绝、`extra_json` 分 P 解析、搜索搜索结果/合集/分 P 链接、歌曲分 P 复原）；`cargo check --all-targets` 无 warning。
- 界面点击跳转待用户实机验证。

## 18. 搜索结果试听

### 18.1 新增与调整的界面模块

| 文件 | 职责 |
| --- | --- |
| `ui/components/search_result_row.slint` | 行尾（时长与「已添加」之间）常驻试听按钮：未试听显示播放图标，正在试听显示停止图标并高亮整行；合集首行不显示 |
| `ui/components/controls.slint` | 拆为三个文件：`controls.slint` 保留 `HeartButton`（新增 `enabled`，禁用时置灰不可点）、`IconButton`、`FlatButton`、`SeekBar`；`icons.slint` 放播放控制矢量图标（新增 `StopIcon`）；`transport_button.slint` 放 `TransportButton`（新增 `stop` 图标，`accessible-name` 可从外部设置） |
| `ui/components/bottom_player.slint` | 新增 `previewing`：标题旁显示「试听」标记，心形按钮置灰 |
| `ui/components/{search_page,content_area,app_shell}.slint`、`ui/main.slint` | 逐层转发 `search-preview(key)` 回调与 `current-previewing` 属性 |
| `ui/types.slint` | `SearchResultItem` 增加 `previewing` |
| `src/playback/types.rs` | `PlaybackCommand::Preview` / `StopPreview`；`QueueSnapshot.preview` 回报当前试听项 |
| `src/playback/worker*.rs` | 播放核心增加与队列分离的试听槽：试听优先于队列当前曲出声；播完停留在停止状态；播放队列、切歌、清空队列、停止会结束试听，队列编辑、音量、模式、暂停/继续、拖动进度不影响 |
| `src/playback/backend.rs` | `SourceProvider::preview_source_for`：试听用不读不写缓存的流式音源 |
| `src/ui/{model,state,search_dialog,playback_events,playback_state,render_models}.rs` | 发起/停止试听、跟踪试听项、屏蔽播放历史与播放会话保存、底栏与结果行状态 |

### 18.2 交互与数据流

- 点击试听打断当前播放并整首播放该视频；试听不进队列、不进音乐库，队列面板不显示试听歌曲。
- 正在试听的行高亮，再点同一条停止，点其他行切换；已入库的行同样可试听。
- 试听期间底栏显示试听歌曲并标「试听」，播放/暂停与进度条控制试听，心形置灰。
- 试听播完或手动停止后停留在试听歌曲（停止状态），按播放键重播试听；要回原队列去队列面板点击。
- 试听中做其他播放操作（音乐库双击播放、上一首/下一首、清空队列）直接结束试听并执行新操作。
- 试听不记播放历史、不写启动恢复用的播放会话、不写音频缓存（也不读缓存）。

### 18.3 验证状态

- `cargo test` 全部通过（新增 `playback::tests_preview` 3 项、`ui::search_preview_tests` 3 项）；`cargo clippy --all-targets` 无 warning。
- 界面效果与真实音频试听待用户实机验证。
