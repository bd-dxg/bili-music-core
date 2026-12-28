# Phase 2 验证报告

日期：2026-12-28
分支：`feat/phase0-tech-verification`（Phase 2 改动未提交，等待用户确认）
环境：Windows 11 专业版 10.0.26200 x64，rustc/cargo 1.101.0，Visual Studio Build Tools MSVC 工具链。

## 1. 完成内容

- 新增 `src/storage/`：`mod.rs`、`database.rs`、`migrations.rs`、`repositories/{mod,songs,favorites,playlists}.rs`。
- 新增 `src/music/`：`mod.rs`、`models.rs`、`service.rs`、`library.rs`、`favorite.rs`、`playlist.rs`。
- `src/lib.rs` 导出 `storage`、`music`；未修改 `src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint`、Phase 1 音频与队列实现，也未接入 Slint UI。
- 完成 SQLite 持久化：歌曲库、红心收藏、自定义歌单、歌单歌曲顺序、版本化迁移、外键级联、FTS5 搜索索引、事务回滚与性能验证。
- 输出数据库设计文档 `docs/DATABASE.md`。

## 2. 依赖与 SQLite 能力验证

| 项 | 结果 |
| --- | --- |
| 新增直接依赖 | `rusqlite = { version = "0.44.0", features = ["bundled"] }` |
| 传递编译 | `libsqlite3-sys 0.41.0` 随 `bundled` 在 MSVC 下编译通过，无系统 SQLite DLL 依赖 |
| SQLite 版本 | 3.55.0（运行时 `SELECT sqlite_version()`） |
| FTS5 | `sqlite_compileoption_used('ENABLE_FTS5') = 1` |
| trigram 分词器 | `CREATE VIRTUAL TABLE ... tokenize='trigram'` 成功 |
| 外键 | 每个连接 `PRAGMA foreign_keys = ON`，实测非法外键插入被拒绝 |
| 日志模式 | 文件数据库 `PRAGMA journal_mode = WAL` 实测生效；内存库跳过 |

## 3. 自动化测试结果

### 3.1 单元测试

命令：`cargo test --lib`
结果：**38 passed, 0 failed**（原有 Phase 1 单元测试 32 项全部保留通过 + 新增 6 项存储层单元测试）

新增单元测试覆盖：

- 迁移幂等执行与版本记录、非连续版本拒绝、失败迁移事务回滚（未完成表不存在、版本号未推进）。
- 内存库外键开关、`LOCALAPPDATA` 默认路径计算。
- `LIKE` 通配符转义。

### 3.2 Phase 2 集成测试

命令：`cargo test --test phase2_database --test phase2_songs --test phase2_favorites --test phase2_playlists --test phase2_persistence --test phase2_performance`
结果：**16 passed, 0 failed**（7 个测试文件）

| 测试文件 | 用例数 | 覆盖内容 |
| --- | --- | --- |
| `tests/phase2_database.rs` | 6 | 首次初始化、父目录创建、WAL/外键/FTS 表就绪、重复初始化不覆盖数据、从 v1 升级到 v2 保留旧数据、迁移失败回滚、数据库事务失败回滚、高版本数据库拒绝打开、外键约束拦截非法插入 |
| `tests/phase2_songs.rs` | 2 | 歌曲添加/字段归一化、`(bvid,cid)` 重复检测、不同 CID/BVID 独立识别、非法字段拒绝、更新/删除/越界 ID |
| `tests/phase2_song_search.rs` | 1 | 列表无过滤/关键词过滤、4 种排序、分页与总数、FTS 中文/BV 搜索、短关键词 LIKE 搜索、通配符转义、FTS 更新与删除同步、分页参数校验 |
| `tests/phase2_favorites.rs` | 2 | 收藏/重复收藏幂等/取消/状态/越界 ID；按收藏时间倒序排序、分页、删除歌曲级联清理收藏 |
| `tests/phase2_playlists.rs` | 3 | 歌单 CRUD/改名/改描述/错误 ID；歌曲添加/重复拒绝/同歌多歌单/批量添加整批回滚/移除重排/删除歌单不删歌曲/删除歌曲级联清理并重排 position；重排成功持久化、非法顺序（缺歌/多歌/重复/空）拒绝且保持原顺序；删除歌曲重排多个受影响歌单 |
| `tests/phase2_persistence.rs` | 1 | 临时文件数据库重启后歌曲、收藏、歌单、顺序、FTS 搜索恢复；重启后继续删除并级联清理再次重启确认 |
| `tests/phase2_performance.rs` | 1 | 5000 首事务内批量插入、列表/排序/FTS/短关键词耗时、`EXPLAIN QUERY PLAN`、数据库文件大小 |

完整 `cargo test`：所有非忽略测试通过；Phase 1 的 9 项真实音频设备/网络/长探针测试仍按原设计标记 `ignored`。

### 3.3 Clippy

命令：`cargo clippy --all-targets -- -D warnings`
结果：通过，无警告（修复了 3 处 collapsible-if / explicit-counter-loop 提示）。

## 4. 性能验证（5000 首歌曲）

测试为 debug 构建、单事务批量插入（`SongRepository::insert`），同机测量，耗时用于相对参考而非绝对基准：

| 指标 | 实测 |
| --- | --- |
| 5000 首歌曲事务内批量插入 | 588 ms |
| 按添加时间倒序列表分页（limit 50 offset 100） | < 1 ms |
| 按标题升序列表分页（limit 50 offset 0） | < 1 ms |
| FTS 搜索「歌曲 0499」（命中 10 首） | 2 ms |
| 短关键词 LIKE 搜索「歌曲」（命中 5000 首） | 1 ms |
| 数据库文件大小（5000 首，含 FTS 与索引） | 1,302,528 字节（约 1.24 MiB） |

查询计划：

```
按添加时间倒序: SCAN s USING INDEX idx_songs_created_at
按标题升序:     SCAN s USING INDEX idx_songs_title_nocase
FTS 搜索:       SCAN songs_fts VIRTUAL TABLE INDEX 0:M3
                SEARCH s USING INTEGER PRIMARY KEY (rowid=?)
                USE TEMP B-TREE FOR ORDER BY（仅对命中集排序）
短关键词 LIKE:  SCAN s USING INDEX idx_songs_created_at（按索引顺序扫描过滤）
```

测试中设置宽松性能门槛（插入 < 30s，单次查询 < 5s）用于捕捉明显退化。

## 5. 验收标准对照

| PRD Phase 2 验收标准 | 结果 | 证据 |
| --- | --- | --- |
| 重启后歌曲数据正常 | 通过 | `open_creates_parent_migrates_and_is_idempotent`、`library_favorites_and_playlists_survive_restart` |
| 收藏状态正常 | 通过 | `favorites_*` 测试、持久化测试 |
| 歌单和歌曲顺序正常 | 通过 | `playlist_crud_and_membership`、`playlist_reorder_persists_and_invalid_order_rolls_back`、持久化测试 |
| 删除操作不会产生孤立数据 | 通过 | 外键约束测试、删除歌曲级联清理收藏/歌单关联并重排、删除歌单保留歌曲 |
| 数据库迁移可升级且不丢数据 | 通过 | 迁移升级测试、失败回滚测试、高版本拒绝测试 |
| 数据库位于 Windows 用户数据目录 | 通过 | `default_database_path()` 单测断言位于 `%LOCALAPPDATA%\BiliMusicNative\library.db`；测试不使用该路径 |
| 不修改 Phase 0/1 音频与 UI 实现、不接入 Slint | 通过 | `git status` 核对仅新增 storage/music 与相关测试/文档，未改 `src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint` |

## 6. 代码审查

已按 `code-review-expert` 流程完成审查（范围：Phase 2 新增的 storage/music 实现、测试与文档）：

- 未发现 P0/P1 问题；SQL 全部参数化，排序字段使用静态枚举映射；事务覆盖迁移、删歌、歌单增删重排与批量添加；检查-写入在同一连接锁/事务内完成。
- 审查中移除未使用的 `Database::ping`，并补充“删除歌曲重排多个受影响歌单”与“高版本数据库拒绝打开”测试；未发现需要修复的 P2 问题。
- 残留说明（P3/后续）：1～2 字符关键词走 LIKE 全量过滤（已实测 5000 首约 1ms，文档记录）；时间字段为秒级（通过 `id` 作为稳定次序缓解同秒排序）。

## 7. 修改文件列表

新增：

- `src/storage/mod.rs`、`database.rs`、`migrations.rs`
- `src/storage/repositories/mod.rs`、`songs.rs`、`favorites.rs`、`playlists.rs`
- `src/music/mod.rs`、`models.rs`、`service.rs`、`library.rs`、`favorite.rs`、`playlist.rs`
- `tests/phase2_common/mod.rs`、`tests/phase2_database.rs`、`tests/phase2_songs.rs`、`tests/phase2_song_search.rs`、`tests/phase2_favorites.rs`、`tests/phase2_playlists.rs`、`tests/phase2_persistence.rs`、`tests/phase2_performance.rs`
- `docs/DATABASE.md`、`docs/PHASE2_VERIFICATION.md`

修改：

- `Cargo.toml`、`Cargo.lock`（新增 rusqlite bundled 依赖）
- `src/lib.rs`（导出 `music`、`storage`）
- `docs/ROADMAP.md`（更新 Phase 2 状态）
- `.planning/2026-12-28-phase-2-music-library/` 下计划与记录文件

未修改：`src/main.rs`、`src/audio.rs`、`src/tray.rs`、`ui/main.slint`、`src/audio_core/`、`src/bilibili/`、`src/queue.rs` 及 Phase 1 音频相关测试。

## 8. 已知问题与后续事项

1. 1～2 字符关键词无法使用 trigram FTS，退回 LIKE 全量过滤；当前 5000 首耗时约 1ms，若后续歌曲量级大幅增长再评估额外索引方案。
2. 时间字段为 Unix 秒；排序已用 `id`/`song_id` 作为同秒稳定次序。如需毫秒级时间或播放进度，后续可评估。
3. 尚未实现数据库在线备份/恢复入口；`docs/DATABASE.md` 记录了 WAL 备份注意事项与 SQLite Backup API 方案。
4. `playback_history`、`settings` 表按计划留给后续阶段，通过新迁移加入。
5. 延后事项保持记录在 `findings.md`：音频设备热拔插、HE-AAC、Seek/音量/进度/自动下一首不在本阶段处理。
6. Phase 2 未提交代码、未进入 Phase 3；等待用户运行验证并给出进一步指示。
