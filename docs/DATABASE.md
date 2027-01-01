# 数据库设计说明（Phase 2）

## 1. 技术选型与边界

| 项 | 选择 | 说明 |
| --- | --- | --- |
| 数据库 | SQLite 3.55.0（`bundled` 编译进程序） | 不依赖用户系统 SQLite DLL |
| Rust 封装 | `rusqlite` 0.44.0（`libsqlite3-sys` 0.41.0） | 同步 API，不引入 ORM、不引入异步数据库运行时 |
| 分层 | `storage`（Database / migrations / repositories）→ `music`（Service / models） | 业务模块不直接拼 SQL，Repository 不承载业务校验 |
| 模块接入 | `src/lib.rs` 导出 `storage` 与 `music` | 不接入 Slint，不修改 Phase 0/1 音频与 UI 文件 |

`bundled` 已在 Windows 11 x64 + Visual Studio Build Tools MSVC 工具链验证可编译；运行时确认 `sqlite_compileoption_used('ENABLE_FTS5') = 1`，`tokenize='trigram'` 可用。

## 2. 数据库路径

- 默认路径：`%LOCALAPPDATA%\bili-music-core\library.db`，由 `default_database_path()` 计算。
- `LOCALAPPDATA` 缺失或为空时返回错误，绝不回退写入安装目录。
- `Database::open(path)` 自动创建缺失的父目录，只创建/迁移数据库，不覆盖已有数据库。
- 测试全部使用 `Database::open_in_memory()` 或 `std::env::temp_dir()` 下带进程号与计数器的独立临时目录，测试结束清理；不触碰真实用户数据目录。

### 数据导出与导入（`src/backup/`）

- 导出为带格式标识（`bili-music-core-backup`）与版本号（当前 v1）的 JSON 文件，包含 `songs`、`playlists`（含系统歌单与服务端标记 `is_favorites`）、`playlist_songs`、`playback_history` 与白名单设置项（音量、播放模式、关闭行为、快捷键、更新模式、音乐库自定义顺序）。
- 不导出音频缓存、封面缓存及 `audio_cache` 表与 `cache_enabled`、`playback_queue_ids` 等会话键。
- 导入：先解析校验（格式、版本、必须包含且仅包含一个系统歌单），把当前数据自动备份到 `backup-before-import-<时间戳>.json`（与数据库同目录），再在单个事务中清空并写入用户数据（同时清空 `audio_cache` 与旧播放会话键），任何步骤失败全部回滚。
- 导入后界面提示并自动退出并重启（同一可执行文件、同一参数），由新进程加载新数据。

### 连接配置（每次打开）

```sql
PRAGMA foreign_keys = ON;      -- 外键与级联删除
PRAGMA busy_timeout = 5000;    -- 5 秒锁等待
PRAGMA synchronous = NORMAL;   -- WAL 下兼顾安全与写入性能
PRAGMA journal_mode = WAL;     -- 仅文件数据库；内存库跳过
```

文件数据库若无法进入 WAL 模式，`Database::open` 返回错误。

## 3. 表结构

### 3.1 `songs`

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `id` | INTEGER | 主键，自增 |
| `bvid` | TEXT | NOT NULL，`length(trim(bvid)) > 0` |
| `cid` | INTEGER | NOT NULL，`cid > 0` |
| `title` | TEXT | NOT NULL，`length(trim(title)) > 0` |
| `artist` | TEXT | NOT NULL，默认 `''` |
| `cover` | TEXT | NOT NULL，默认 `''`（封面地址或缓存标识） |
| `duration` | INTEGER | NOT NULL，默认 0，`>= 0`（秒） |
| `extra_json` | TEXT | NOT NULL，默认 `'{}'`，可扩展元数据（JSON 对象） |
| `created_at` | INTEGER | NOT NULL，添加时间（Unix 秒） |
| `updated_at` | INTEGER | NOT NULL，更新时间（Unix 秒） |

约束与索引：

- `UNIQUE (bvid, cid)`：歌曲唯一性由 BV 号 + 分 P CID 共同确定，不依赖标题。
- `idx_songs_created_at (created_at)`：按添加时间排序/分页。
- `idx_songs_title_nocase (title COLLATE NOCASE)`：按标题排序/分页。
- 不持久化播放 URL；URL 由播放阶段实时解析/刷新。

### 3.2 收藏（「我喜欢的」系统歌单）

- 迁移 v4 起不再有独立 `favorites` 表：收藏即歌曲属于系统歌单「我喜欢的」（`playlists.is_favorites = 1`）的成员关系，存储在 `playlist_songs` 中。
- 旧版本 `favorites` 表中的数据在迁移时按收藏时间倒序写入该歌单的 `position`，随后删除旧表。
- 红心状态只由系统歌单成员关系决定，不复制歌曲数据；同一歌曲在该歌单内最多一条成员记录。

### 3.3 `playlists`

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `id` | INTEGER | 主键，自增 |
| `name` | TEXT | NOT NULL，`length(trim(name)) > 0` |
| `description` | TEXT | NOT NULL，默认 `''` |
| `created_at` | INTEGER | NOT NULL |
| `updated_at` | INTEGER | NOT NULL |
| `is_favorites` | INTEGER | NOT NULL，默认 0，取值 0/1；迁移 v4 新增 |

- `idx_playlists_updated_at (updated_at DESC)`：歌单列表排序。
- `idx_playlists_favorites (is_favorites) WHERE is_favorites = 1`：唯一部分索引，保证系统「我喜欢的」歌单全库只有一个；该歌单固定排在列表首位，不可重命名或删除。

### 3.4 `playlist_songs`

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `playlist_id` | INTEGER | `REFERENCES playlists(id) ON DELETE CASCADE` |
| `song_id` | INTEGER | `REFERENCES songs(id) ON DELETE CASCADE` |
| `position` | INTEGER | NOT NULL，`>= 0`，歌单内 0-based 连续位置 |
| `added_at` | INTEGER | NOT NULL |

约束与索引：

- `PRIMARY KEY (playlist_id, song_id)`：同一歌单内不允许重复添加同一歌曲。
- `idx_playlist_songs_position (playlist_id, position)`：按位置读取/排序。
- `position` 不在数据库层加唯一约束，而是由 Service 在事务内维护连续；增删/重排/删除歌曲后会重新编号，非法重排整笔回滚。

### 3.5 `schema_migrations`

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `version` | INTEGER | 主键，迁移版本号 |
| `applied_at` | INTEGER | NOT NULL，应用时间（Unix 秒） |

### 3.6 全文搜索表 `songs_fts`

- FTS5 外部内容表：`content='songs'`, `content_rowid='id'`, 索引 `title / artist / bvid`。
- 分词器：`tokenize='trigram'`（SQLite 3.55 bundled 实测可用）。
- 由 `songs_fts_insert` / `songs_fts_delete` / `songs_fts_update` 触发器与 `songs` 表保持同步，覆盖新增、更新、删除与级联删除场景。

### 3.7 本地音频缓存表 `audio_cache`（迁移 v2）

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `bvid` | TEXT | NOT NULL，`length(trim(bvid)) > 0` |
| `cid` | INTEGER | NOT NULL，`cid > 0` |
| `status` | TEXT | NOT NULL，默认 `pending`，取值为 `pending` / `caching` / `ready` / `failed` |
| `size` | INTEGER | NOT NULL，默认 0，`>= 0`（缓存/临时文件字节数） |
| `error` | TEXT | NOT NULL，默认 `''`（失败原因，脱敏短文本） |
| `updated_at` | INTEGER | NOT NULL（Unix 秒） |
| `last_played_at` | INTEGER | 可空（最近播放时间，用于 LRU 清理） |

- `PRIMARY KEY (bvid, cid)`：与歌曲唯一键一致；不存音频内容，只存状态与元数据。
- `idx_audio_cache_last_played`、`idx_audio_cache_status`：按最近播放排序清理与按状态统计/重试。
- 音频文件本体位于 `%LOCALAPPDATA%\bili-music-core\audio_cache`，文件名为 `(bvid, cid)` 的 128 位哈希，不把音频内容或签名 URL 写入数据库。

### 3.8 配置表 `settings`（迁移 v2）

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `key` | TEXT | 主键，`length(trim(key)) > 0` |
| `value` | TEXT | NOT NULL |
| `updated_at` | INTEGER | NOT NULL |

当前使用的键：

- 缓存：`cache_enabled`（`1`/`0`，默认关闭）、`cache_consent_seen`（首次启用说明已确认）、`cache_limit_bytes`（缺省 5GB）
- 应用偏好：`volume`（0.0～1.0 浮点字符串）、`play_mode`（`sequential` / `repeat_one` / `repeat_all` / `shuffle`）、`close_action`（`tray` / `exit`）、`hotkeys`（四项热键虚拟键码 JSON）
- 播放会话：`playback_queue_ids`（队列歌曲 id 的 JSON 数组）、`playback_current_index`、`playback_position_secs`

### 3.9 播放历史表 `playback_history`（迁移 v3）

| 字段 | 类型 | 约束/说明 |
| --- | --- | --- |
| `song_id` | INTEGER | 主键，`REFERENCES songs(id) ON DELETE CASCADE` |
| `played_at` | INTEGER | NOT NULL，最近播放时间（Unix 秒） |
| `position_secs` | REAL | NOT NULL，默认 0，`>= 0`（预留播放位置） |

- `idx_playback_history_played_at (played_at DESC)`：按最近播放时间倒序读取。
- 同一歌曲重复播放时更新 `played_at` 与 `position_secs`，不新增重复行；业务层记录后裁剪到最多 200 条（删除最旧记录）。
- 删除歌曲时通过外键级联删除历史记录。

## 4. 迁移方案

- 当前最新版本：`v4`（`initial_schema` + `audio_cache_and_settings` + `playback_history` + `favorites_playlist`）。
- `migrations::MIGRATIONS` 维护有序迁移列表；`apply_migrations` 在 `Database::open` / `open_in_memory` 时自动执行。
- 执行规则：
  - 先确保 `schema_migrations` 存在，读取当前最大版本。
  - 只执行版本号大于当前最大版本的迁移，已应用迁移可重复调用不重复执行。
  - 版本必须连续（当前 + 1），否则拒绝并返回 `StorageError::Migration`。
  - 每个迁移在独立事务中执行 SQL 并写入 `schema_migrations`；失败时该迁移整体回滚，不留下半成品。
  - 打开数据库时若记录的版本高于当前程序支持版本，拒绝打开，避免旧程序误写新结构。
- 升级策略：只做增量迁移（新增表/列/索引或数据转换），不删除/重建用户已有数据；已在测试中验证从旧版本升级时已有歌曲数据保留，v2 缓存/配置表、v3 播放历史表与已有表互不影响；v4 把旧 `favorites` 数据按收藏时间倒序迁入系统「我喜欢的」歌单后删除旧表，测试覆盖旧库升级后的顺序与数据完整。

## 5. 事务与数据完整性

| 操作 | 事务与完整性处理 |
| --- | --- |
| 迁移 | 每个版本单独事务，失败回滚 |
| 添加歌曲 | 同一连接锁内检查 `(bvid, cid)` 唯一后插入；重复返回 `DuplicateSong` |
| 删除歌曲 | 事务内：确认存在 → 查询受影响的歌单 → 删除歌曲（级联清理 `playlist_songs` 与 FTS 触发器）→ 重排所有受影响歌单 `position` 并更新歌单 `updated_at` |
| 删除歌单 | 确认存在且非系统歌单 → 删除歌单（级联清理 `playlist_songs`）→ 原本只属于该歌单、已不再属于任何歌单的歌曲一并删除；仍在其他歌单或系统歌单中的歌曲保留 |
| 歌单添加/移除歌曲 | 事务内确认歌单/歌曲存在、检查重复、维护连续 position；移除后重排；歌曲不再属于任何歌单时删除歌曲本体（级联清理关联与历史），并返回被删歌曲 ID 供 UI 清理缓存 |
| 歌单批量添加 | 单事务内校验全部歌曲存在、批次内无重复、未在歌单中；任一失败整批回滚 |
| 歌单重排 | 事务内校验输入是当前成员集合的无重复排列，全部合法后再更新 position；非法输入返回 `InvalidPlaylistOrder` 并保持原顺序 |
| 收藏/取消收藏 | 事务内向系统「我喜欢的」歌单添加/移除成员（写/删 `playlist_songs`），索引与 position 维护同普通歌单；取消收藏后若歌曲不再属于任何歌单则一并删除；该歌单不可重命名/删除 |
| 记录播放历史 | 单事务内确认歌曲存在 → upsert `playback_history`（更新时间与位置）→ 裁剪到最多 200 条 |
| 保存播放会话 | 同一连接锁内写入队列 id、当前索引与位置三条 settings；空队列时清空会话键 |

数据库层另由 `PRAGMA foreign_keys = ON` 强制外键，测试已覆盖非法外键插入失败与歌曲/歌单删除后的无孤立数据。

## 6. 查询与搜索方案

### 6.1 关键词策略

- 关键词去除首尾空白；空关键词不过滤。
- 字符数 ≥ 3：使用 `songs_fts MATCH ?`（FTS5 trigram），支持标题、UP 主、BV 号的中英文子串搜索；查询串整体加双引号并转义内部双引号，作为参数绑定，不拼 SQL。
- 字符数 < 3：退回参数化 `LIKE '%…%' ESCAPE '\'`（转义 `%`、`_`、`\`），避免 trigram 最小 3 字符限制导致短关键词无法搜索。
- 排序使用静态白名单映射（`created_at` / `title COLLATE NOCASE` 升降序，并以 `id` 作为稳定次序），绝不拼接外部输入。

### 6.2 实测查询计划（5000 首歌曲）

| 查询 | `EXPLAIN QUERY PLAN` 结果 |
| --- | --- |
| 按添加时间倒序分页 | `SCAN s USING INDEX idx_songs_created_at` |
| 按标题升序分页 | `SCAN s USING INDEX idx_songs_title_nocase` |
| 长关键词 FTS 搜索 | `SCAN songs_fts VIRTUAL TABLE INDEX 0:M3` + `SEARCH s USING INTEGER PRIMARY KEY (rowid=?)` + 命中集内排序临时 B-Tree |
| 短关键词 LIKE 搜索 | 按 `idx_songs_created_at` 顺序扫描并过滤（全量过滤，5000 首实测约 1ms） |

结论：列表排序与分页均走索引；长关键词走 FTS5 索引；仅 1～2 字符短关键词需要全量过滤，在 5000 首规模下耗时可接受，后续数据量显著增长时再评估额外索引方案。

## 7. Repository / Service 边界

### Storage 层（`src/storage/`）

- `database.rs`：`Database` 持有 `Mutex<Connection>`，提供 `open` / `open_in_memory`、`with_conn`、`transaction`（闭包出错自动回滚）与默认路径计算。
- `migrations.rs`：版本化迁移与执行器；`StorageError` 定义见 `storage/mod.rs`。
- `repositories/`：
  - `SongRepository`：插入/重复检测/查询/更新/删除/过滤排序分页/计数。
  - `FavoriteRepository`：添加/移除/状态/按收藏时间分页列表/计数。
  - `PlaylistRepository`：歌单 CRUD、歌曲添加/批量添加/移除/重排/列表、position 重排、受影响歌单查询。
  - `history.rs` / `settings.rs`：播放历史 upsert/裁剪/列表/清空；settings 通用键值读写/删除。
- Repository 只使用参数化查询，SQL 排序表达式来自静态枚举映射；不承载输入业务校验，返回 `StorageError`。

### Music 层（`src/music/`）

- `models.rs`：`Song`、`NewSong`、`SongUpdate`、`SongSort`、`PageRequest`、`Page<T>`、`Playlist`、`PlaylistSong`、`PlaylistDetail`。
- `service.rs`：`MusicService` 持有共享 `Arc<Database>`，提供 `library()` / `favorites()` / `playlists()` / `history()` / `preferences()`；`MusicError` 统一业务错误；校验辅助（分页范围、必填字段、JSON 元数据）。
- `library.rs` / `favorite.rs` / `playlist.rs` / `history.rs` / `preferences.rs`（含 `preferences_session.rs`）：输入校验与归一化（去首尾空白、拒绝空 bvid/title/歌单名、`cid > 0`、`duration >= 0`、`extra_json` 必须是 JSON 对象、分页 `limit` 1..=1000）、重复与不存在错误、事务编排；偏好非法值回落默认值，会话非法 JSON/空数组返回 None 并保持索引对齐。
- 业务语义：`FavoriteService::add` 幂等（重复收藏返回 `false`）；`PlaylistService::add_songs_to_playlist` 整批原子；`LibraryService::delete_song` 级联清理并重排所有受影响歌单。

## 8. 备份、兼容与后续迁移

- WAL 模式下数据文件为 `library.db` 及其 `-wal` / `-shm` 伴随文件；运行中做文件级备份前应先关闭连接或执行 `PRAGMA wal_checkpoint(TRUNCATE)`，更稳妥的是使用 SQLite Backup API（后续需要时在 Storage 层提供备份入口）。
- 兼容策略：升级只追加迁移版本，不修改历史迁移 SQL；打开高版本数据库时明确报错；迁移失败整版本回滚，旧数据保持可用。
- Phase 3 接入 UI 时，所有数据库读写仍应通过 `MusicService` 子服务进行，不在 Slint 回调中直接拼 SQL；同步查询目前为微秒到毫秒级，后续如有大批量导入应在后台任务中执行并反馈结果。
