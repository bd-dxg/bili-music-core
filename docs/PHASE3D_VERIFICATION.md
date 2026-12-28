# Phase 3D 验证报告：B 站搜索与添加歌曲

日期：2026-12-28
分支：`feat/phase3d-bilibili-search`（从 `feat/phase3c-playback-integration` 未提交工作区创建；Phase 0–3D 合并基线已提交到该分支，未配置远端、未 push）
环境：Windows 11 x64，rustc/cargo 1.101.0，Slint 1.19.1（backend-winit + renderer-software + accessibility），SQLite bundled（rusqlite 0.44.0）。

## 1. 完成内容

- B 站客户端新增关键词搜索、BV 号解析、B 站视频链接解析、b23.tv 短链解析（域名白名单 + HTTPS + 默认端口 + 最多 4 跳重定向），复用既有 `view` 请求获取 CID 与详情；访客 Cookie 仅通过访问首页握手获取并保存在内存（字段白名单，不写日志/磁盘）。
- 新增独立搜索 worker 线程（Tokio 运行时 + `BilibiliClient`），搜索/解析在网络线程执行，不阻塞 UI 线程与数据库 worker；搜索请求与存在性检查均带递增 token，过期响应丢弃。
- 音乐库：`LibraryService` 新增 `find_by_bvid_cid` 只读查询；`LibraryWorker` 新增批量添加歌曲命令，复用 `LibraryService::add_song`，按 `(bvid, cid)` 去重，统计新增/重复跳过/失败提示；不改变既有存储行为与表结构。
- 新增“＋ 搜索添加”入口与 `SearchAddDialog` 弹窗：支持关键词/BV 号/视频链接输入、加载/错误/空状态、结果列表（标题/UP 主/封面色块/BV 号/时长）、已存在标记且不可选、单首与多选批量添加到音乐库。
- 添加成功后关闭对应弹窗、给出简短中文提示、刷新当前视图；新歌可直接在音乐库双击播放（播放 URL 仍只在真正播放时由 `BilibiliClient`/`BilibiliTrack` 解析，不写入数据库）。

## 2. 文件变更

新增：

- `src/bilibili/input.rs`、`input_tests.rs`（输入分类、BV/链接/短链识别、标题清理、封面规范化、时长解析）
- `src/bilibili/search.rs`、`search_tests.rs`（关键词搜索、详情补齐、短链解析、访客 Cookie 提取）
- `src/bilibili/track.rs`（从 `client.rs` 拆出 `BilibiliTrack`，保持既有 API）
- `src/ui/search_worker.rs`、`search_worker_tests.rs`（独立搜索线程与可注入 `SearchSource`）
- `src/ui/search_dialog.rs`（搜索弹窗状态、搜索/存在性/添加事件处理）
- `src/ui/search_request_tests.rs`（搜索提交/过期结果/错误/过期存在性检查测试）
- `src/ui/search_add_tests.rs`（已存在标记、单首/批量添加、重复跳过、旧添加事件测试）
- `ui/components/search_add_dialog.slint`（搜索添加弹窗组件）
- `tests/phase3d_library_search.rs`（`find_by_bvid_cid` 测试）
- `docs/PHASE3D_VERIFICATION.md`

修改：

- `src/bilibili/{mod.rs, client.rs, models.rs}`（`VideoInfo` 扩展 owner/pic；访客 Cookie 与 URL 查询；搜索结果模型；导出新类型）
- `src/music/library.rs`（`find_by_bvid_cid`）
- `src/ui/{model.rs, service.rs, service_query.rs, error.rs, state.rs, events.rs, render.rs, render_apply.rs, controller.rs, bindings.rs, dialog_bindings.rs, mod.rs, test_support.rs}`
- `ui/{types.slint, main.slint}`（`SearchResultItem`、搜索弹窗属性/回调/入口）
- `docs/{ROADMAP.md, UI_DESIGN.md, AUDIO_ENGINE.md}`
- `.planning/2026-12-28-phase-3d-bilibili-search/{task_plan,findings,progress}.md`

未修改：`src/storage/`、`src/audio_core/`、`src/playback/`、`src/queue.rs`、`src/tray.rs`、`src/audio.rs`、`src/main.rs`；未新增依赖；未修改数据库表结构；临时探针 `examples/search_probe.rs` 已删除，未入库。

## 3. 架构与线程

```text
Slint 搜索弹窗（主线程）
   │ 回调 submit/toggle/confirm
   ▼
UiController / AppState（UI 线程）
   │ SearchCommand                        │ WorkerCommand
   ▼                                      ▼
SearchWorker 线程                     LibraryWorker 线程
  Tokio 运行时 + BilibiliClient          MusicService → SQLite
  访客 Cookie 握手（内存）                CheckLibrarySongs（按 bvid+cid 查询）
  search_videos → view 补 cid            AddLibrarySongs（逐个 add_song，重复跳过）
  短链解析（域名白名单）
   │ SearchEvent                           │ WorkerEvent
   ▼                                       ▼
slint::invoke_from_event_loop → AppState → UiSnapshot → Slint
```

- 网络搜索/解析在独立 `bili-music-search` 线程；SQLite 读写只在 `bili-music-library` 线程；UI 线程不直接访问网络或数据库。
- 搜索与存在性检查使用 token；新搜索开始时重置 token，旧结果/旧检查响应丢弃。
- 添加请求与结果携带 token，只有同一提交中的弹窗才会被结果关闭，旧事件只更新提示与刷新视图。

## 4. 功能与安全行为

- 输入分类：合法 BV 号（含分享文案中的 BV 号）、`bilibili.com/video/BV...` 链接（含 m/www/带 query）、`b23.tv`/`bili2233.cn` 短链（仅 B 站域名、HTTPS、默认端口，重定向目标再次校验，最多 4 跳）、其他文本按关键词搜索；无效 BV 与非法链接给出简短中文提示。
- 搜索结果：标题去除 `<em>` 高亮标签并还原实体；封面 `//` 或 `http://` 规范化为 HTTPS（仅无凭据地址）；时长优先使用 view 的秒数；最多返回第一页 20 条，逐条顺序获取详情、单条 6s/整批 15s 超时，失效或超时条目跳过。
- 重复识别：搜索结果显示后向数据库查询 `(bvid, cid)` 是否已存在，已存在项显示“已在音乐库”且不可勾选；添加时存储层再次去重，重复计数跳过并提示。
- 添加：支持单首与多选批量（`AddLibrarySongs` 仅携带歌曲元数据，网络解析结果中的封面/UP 主/时长/标题写入 `songs` 表，`extra_json` 保持 `{}`）；添加成功 refresh 当前视图与页头总数，音乐库中双击即可播放。
- 隐私与限制：不绕过会员/付费/地区限制；访客 Cookie 仅为公开搜索接口的匿名握手字段（`buvid3`/`buvid4`/`b_nut`/`b_lsid`/`_uuid`），只存内存，不写日志/数据库；播放 URL 不写入数据库；错误提示不含 Cookie 或带签名 URL；搜索错误（412/风控、网络、解析）映射为简短中文提示。

## 5. 自动化验证

| 命令 | 结果 |
| --- | --- |
| `cargo test` | 通过：库单元测试 68 + 二进制 UI/集成测试 47 + Phase 2 集成测试 16 + Phase 3D 库测试 1，共 132 passed，0 failed；9 项 Phase 1 设备/网络测试保持 ignored |
| `cargo clippy --all-targets -- -D warnings` | 通过，无警告 |
| `cargo build --release` | 通过；`target/release/bili-music-core.exe` 20,997,120 字节（约 20.02 MiB） |
| rustfmt 检查 | 本阶段新增/修改的 Rust 文件已 rustfmt 干净（`src/bilibili/client_tests.rs` 既有开头空行与 `src/music/library.rs` 既有未格式化区域未改动；全仓 `cargo fmt --all -- --check` 仍受既有基线影响） |

新增测试覆盖（25 项）：

- B 站客户端（15 项）：BV 号/分享文案/B 站视频链接/短链识别；非法 BV/外链/无 BV 链接/空白输入拒绝；关键词与多字节文本边界；B 站域名提取与重定向白名单（HTTPS/默认端口/无凭据）；标题去标签与未闭合 `<` 保留；封面规范化；时长字符串/数字解析；访客 Cookie 白名单提取（过滤 SESSDATA 与非法值）；搜索响应模型解析；view 扩展字段解析与缺省回退。
- UI/Service（9 项）：空输入与未选择校验；搜索命令与过期结果丢弃；新搜索替换旧请求；错误展示与清空结果；已存在标记与单首/批量添加、库内字段（标题/UP 主/封面/时长/extra_json）核对；重复添加跳过提示；旧添加事件不关闭新弹窗；旧存在性检查不污染新搜索；搜索 worker 线程 token 事件与关闭。
- 音乐库（1 项）：`find_by_bvid_cid` 命中已存在 `(bvid, cid)`，其它 cid/bvid 返回不存在。

## 6. 手工验证（release，临时 LOCALAPPDATA 空库，cua-driver）

使用临时 `LOCALAPPDATA`（不触碰真实用户数据库）启动空库 release 构建，验证：

- 空库启动显示“音乐库还是空的”；点击顶部“＋ 搜索添加”打开“从 B 站添加歌曲”弹窗。
- 输入关键词“夜航星”搜索：按钮/状态显示“搜索中…”与“正在搜索 B 站视频…”，结果加载后展示标题、UP 主、BV 号、时长 5:07 等与封面色块；勾选一首显示“已选择 1 首”；点击“添加到音乐库”后弹窗关闭、提示“已添加 1 首歌曲到音乐库”，音乐库显示 1 首并自动选中。
- 再次打开弹窗（输入框已清空），输入 `BV1ng4y1g7ZS` 搜索：显示单条结果并标记“已在音乐库”，点击不可勾选（保持“已选择 0 首”）。
- 输入 `BV123` 搜索：显示“无效的 BV 号”，不崩溃。
- 输入 `https://www.bilibili.com/video/BV1GJ411x7h7` 搜索：展示《Never Gonna Give You Up》单条，勾选并添加后音乐库变为 2 首，新歌排在最前。
- 双击新添加的 Never Gonna Give You Up：底部按钮变为“暂停”、当前歌曲信息同步，真实播放进度前进到 0:21，点击暂停后恢复为“播放”。
- 再次搜索关键词“夜航星”，勾选两首结果批量添加：提示“已添加 2 首歌曲到音乐库”，音乐库共 4 首。
- 验证结束后关闭临时实例（仅结束本次记录的 PID）并删除临时 LOCALAPPDATA 目录与验证截图。

未手工验证的部分：

- `b23.tv` 真实短链跳转：无可用真实短链样本；域名白名单、重定向上限与 URL 分类由单元测试覆盖，真实短链网络请求待人工确认一次。
- 搜索网络错误/风控 412 提示、搜索中重复提交、弹窗关闭后的过期响应等由自动化测试覆盖，未逐一手工制造。
- 搜索结果“封面”在列表中沿用现有 UI 无图片加载设计，以封面色块占位展示；封面 URL 已规范化为 HTTPS 并写入数据库，真实图片缓存留待 Phase 5。

## 7. 代码审查（code-review-expert）

已按 `code-review-expert` 加载 SOLID、安全可靠性、代码质量与移除计划检查表，审查 Phase 3D 新增/修改文件（仓库尚无 commit，`git diff` 为空）：

- **P1/P2（已修复）**：关键词搜索逐条 `view` 补充条件时，个别请求挂起会拖到 20s 超时甚至整批很久；改为单条 6s 超时 + 整批 15s 总上限，超时条目跳过，实测搜索 20 条约 1.7–3.7s。
- **P2（已修复）**：`clean_title` 遇到未闭合 `<` 会吞掉后续标题文字；改为仅去除有闭合 `>` 的标签，保留未闭合 `<`，补测试。
- **P2（已修复）**：新搜索未重置 `existing_token`，旧存在性检查错误可能污染新搜索提示；提交新搜索时重置并补测试。
- **P2（已修复）**：添加结果事件原先无条件关闭当前弹窗，用户提交中关闭后重开可能被旧事件误关；为添加命令/事件增加 token，仅匹配提交中的弹窗才关闭，补测试。
- **P3（已修复）**：短链/重定向白名单增加默认端口限制（拒绝带端口与带凭据 URL）；访客 Cookie 解析限定白名单字段与可见字符；搜索运行时改为 `current_thread` 减少常驻线程。
- **未发现**：SQL 注入路径（查询参数化/仓储层）、Cookie/签名 URL 进入日志或数据库、UI 线程直接访问 SQLite/网络、音频回调阻塞、无界队列/缓冲（搜索结果限制 20 条，添加按用户所选）。
- **第二轮审查（测试拆分后对当前 3D 改动文件及 git diff 复查）**：
  - P2（已修复）：关键词搜索结果未做 bvid 去重，同页重复视频会产生相同的 `VideoCard::key()`，导致勾选/已存在标记错乱；`search_video_cards` 按 bvid 首次出现去重后再补详情。
  - P3（已修复）：长度为 12 且以 `BV` 开头但含非法字符的输入会被当作关键词搜索而不是提示无效 BV；输入分类改为提示“无效的 BV 号”并补测试。
  - 测试文件 `src/ui/search_tests.rs` 按职责拆分为 `search_request_tests.rs`（搜索请求/事件/token）与 `search_add_tests.rs`（选择/添加/去重），共享辅助 `search_card`/`start_search` 移入 `test_support.rs`；所有测试文件均 ≤300 行。
  - 复查确认：`search_dialog.rs` 的 token 校验、添加事件匹配弹窗、`search_worker.rs` 线程关闭、短链白名单与超时、错误文案不泄露 URL/Cookie、数据库写入边界均无新问题；搜索响应模型 `SearchDataItem` 的非 `bvid` 字段保留作为搜索接口模型，无临时/调试代码。
  - 残余风险（未改）：异常视频若 `view` 返回 `owner: null` 会按解析失败处理并提示重试；搜索线程串行导致旧请求进行中新搜索需排队（已在已知限制记录）。

## 8. 已知限制与后续建议

1. 搜索结果不提供多 P 分集选择，只添加视频第一 P（`view` 默认 CID）；分 P 选择留待后续需求。
2. 关键词搜索需要对每条结果请求 `view` 才能得到 CID，第一页最多 20 条，实测约 1.7–3.7s；个别失效视频跳过，全部失败时展示错误。搜索线程串行处理请求，新搜索若在前一请求进行中提交会排队等待，旧响应按 token 丢弃。
3. 封面仅在结果列表以封面色块占位（沿用无网络图片加载设计），封面 URL 已规范化入库；真实封面图片加载/缓存留待 Phase 5。
4. 未实现搜索分页/加载更多；未实现添加后自动加入歌单。
5. `b23.tv` 短链真实网络跳转未做手工验证（仅单元测试覆盖白名单/分类）。
6. `ui/main.slint` 增至约 456 行（Phase 3B 遗留的拆分建议仍待后续安排）；全仓格式化基线整理仍待单独处理。
7. 现有 `src/bilibili/client_tests.rs` 开头空行与 `src/music/library.rs` 既有未格式化代码未改动，保持本阶段外科手术式修改范围。
