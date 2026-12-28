# B 站音源研究报告（Phase 1A）

日期：2026-12-28
测试环境：Windows 11 x64，匿名访问（未携带任何 Cookie / 账号信息），测试视频为公开可访问视频 `BV1GJ411x7h7`（【官方 MV】Never Gonna Give You Up - Rick Astley，CID `137649199`）。
测试代码：`tests/live_bilibili_probe.rs`（`cargo test --test live_bilibili_probe -- --ignored --nocapture`）。

## 1. 原项目 BiliMusic-Desktop 调研

调研对象：`https://github.com/licpp/BiliMusic-Desktop`（本地浅克隆到 `target/research/BiliMusic-Desktop`）。

关键实现位置：

- `src-tauri/src/infrastructure/providers/bilibili.rs`
- `src-tauri/src/infrastructure/providers/bilibili_audio.rs`
- `src-tauri/src/infrastructure/providers/bilibili_wbi.rs`
- `src-tauri/src/infrastructure/providers/bilibili_requests.rs`
- `docs/PLAYBACK_RELIABILITY.md`

### 1.1 业务逻辑摘要

| 功能 | 接口 / 做法 |
| --- | --- |
| 搜索 | `GET https://api.bilibili.com/x/web-interface/search/type?search_type=video&keyword=...&page=1&pagesize=20`；原项目会先访问 `https://www.bilibili.com/` 完成访客 Cookie 握手；标题中的 `<em>` 高亮需要清理；部分结果可能没有 `bvid`（广告/非视频卡片），需过滤 |
| BV 号/链接 | `BV1xxxxxxxxx`、`https://www.bilibili.com/video/BV...`、`b23.tv` 短链；BV 与链接解析后直接走视频详情接口 |
| 视频信息 | `GET https://api.bilibili.com/x/web-interface/view?bvid=...`，返回 `bvid`、`aid`、`cid`（默认第一 P）、`pages[]`（每 P 的 `cid`、`page`、`part`、`duration`）、`title`、`owner`、`duration` 等 |
| 播放地址 | `GET https://api.bilibili.com/x/player/playurl?bvid=...&cid=...&qn=80&fnver=0&fnval=1040&fourk=0&voice_balance=1`；高码率/4K 用 `fnval=4048&fourk=1&qn=120` |
| 音频轨选择 | 读取 `data.dash.audio` 与 `data.dash.flac.audio`，只接受 `mp4a*` 或 `flac`；默认自动模式选最高码率 AAC（排除 FLAC）；显式选择 FLAC 时才使用 `30251` |
| 降级 | Hi-Res/FLAC 不可用时回退最高可用 AAC；缺少 DASH 时再回退 `durl` 渐进 MP4（要求格式为 mp4/hdmp4 且时长完整，拒绝预览片段） |
| 请求头 | Chrome 桌面 UA、`Referer: https://www.bilibili.com/`、`Origin: https://www.bilibili.com` |
| WBI 签名 | 用于 `/x/web-interface/nav`、空间等接口；`playurl` 与 `view` 未使用 WBI 签名 |
| URL 有效期 | 解析播放 URL query 中的 `deadline`（Unix 秒），缓存 TTL 取 `deadline - now - 30s`，上限 180 秒；过期重新请求 playurl；备份地址保留原签名 URL 不替换域名 |
| 起播优化 | 目标音质码率较高时，可先用低码率 AAC 起播（`startup_audio`），再切换高码率 |

原项目使用了自研代理、原生播放器（各平台独立播放器）而不是 Symphonia，因此其“播放成功”不能直接证明 Symphonia 可解码；Symphonia 对实际容器与编码的支持必须在本次重新验证（见第 4 节）。

## 2. 实测 API 响应

所有请求均为匿名、无 Cookie，只携带常规浏览器 UA 与 B 站 Referer/Origin。

### 2.1 视频搜索

`GET /x/web-interface/search/type?search_type=video&keyword=音乐&page=1&pagesize=5`

- 返回 `code=0`，`data.result` 有结果；无需登录即可调用。
- 存在 `bvid` 为空的结果项，需要过滤；标题含 `<em class="keyword">` 高亮标记，需要清理为纯文本。
- 返回字段可用于音乐库：`bvid`、`title`、`author`（UP 主）、`mid`、`pic`（封面）、`duration`（"mm:ss" 字符串）、`play`、`description` 等。

### 2.2 视频详情与 BV/CID 关系

`GET /x/web-interface/view?bvid=BV1GJ411x7h7`

- `code=0`，`title=【官方 MV】Never Gonna Give You Up - Rick Astley`，`bvid=BV1GJ411x7h7`，`cid=137649199`，`pages` 只有 1 项，`duration=213`。

多 P 示例：`BV1sX8A6bEPr` 返回 `pages=132`，第一 P `cid=41105096717`。

结论：

- **BVID 标识一个视频（投稿/合集）**。
- **CID 标识该视频下的一个具体分 P（播放片段）**；`view.data.cid` 是默认第一 P 的 CID，其余分 P 在 `view.data.pages[].cid`。
- 调用 `playurl` 必须同时提供 `bvid` 与 `cid`，否则无法确定要播放的分 P。

### 2.3 播放地址 playurl

匿名请求 `playurl?bvid=BV1GJ411x7h7&cid=137649199&qn=80&fnver=0&fnval=4048&fourk=0&voice_balance=1` 返回 `code=0`，`quality=64`，`timelength=212393`，`format=flv720`。

`data.dash.audio` 返回 3 条音轨（`fnval=1040` 与 `fnval=4048` 结果一致）：

| id | codecs | mimeType | codecid | bandwidth (bps) | 说明 |
| --- | --- | --- | --- | --- | --- |
| 30280 | `mp4a.40.2` | `audio/mp4` | 0 | 203,786 | AAC-LC，高品质（192K 档） |
| 30232 | `mp4a.40.2` | `audio/mp4` | 0 | 102,931 | AAC-LC，标准（132K 档） |
| 30216 | `mp4a.40.5` | `audio/mp4` | 0 | 43,962 | HE-AAC（SBR），流畅（64K 档） |

- `data.dash.flac` 不存在，`data.dash.dolby.audio` 为空：匿名无 Hi-Res/杜比权限；按 PRD 不绕过会员/付费/权限限制。
- 每条音轨都带 2 个 `backupUrl`。
- `baseUrl` 为 `https://*.mcdn.bilivideo.cn` / `https://*.edge.mountaintoys.cn` 等 CDN 地址，query 含 `deadline`、`upsig`、`e` 等签名参数。
- `quality=64` 是视频清晰度字段（qn=80 请求 1080P，但匿名返回 72P/64 等），音频轨独立于视频清晰度，按 `dash.audio` 返回；实际码率应以 `bandwidth` 为准，不能把 30216/30232/30280 的档位名字当成精确码率。

### 2.4 音频 URL 与 HTTP 响应头

对 30280 音轨用 `Range: bytes=0-1023` 请求：

- `HTTP/1.1 206 Partial Content`
- `Content-Type: application/octet-stream`（**不是** `audio/mp4`，不能依赖 Content-Type 判断格式）
- `Content-Length: 1024`
- `Content-Range: bytes 0-1023/5408198`
- `Accept-Ranges: bytes`

完整下载的响应（无 Range）：`HTTP 200 OK`，`Content-Type: application/octet-stream`，`Content-Length=5408198`，`Accept-Ranges: bytes`。

URL 有效期：

- `baseUrl` query 中 `deadline=1798456292`（Unix 秒），当时距现在约 119.9 分钟（约 2 小时）。
- 签名参数（`upsig`/`e` 等）与 URL 绑定，不能修改参数或替换域名；过期后需要重新请求 `playurl`。
- 原项目缓存策略：TTL = `deadline - now - 30s`，上限 180 秒；过期重新获取 playurl。

## 3. 音频容器格式分析（MP4 / M4S 解复用）

以 30280 为例，下载完整文件（5,408,198 字节）后检查前 4096 字节的 ISO BMFF box 结构：

| 偏移 | 大小 | box 类型 | 说明 |
| --- | --- | --- | --- |
| 0 | 36 | `ftyp` | major_brand=iso5，compatible=avc1/iso5/dsms/msix/dash |
| 36 | 8 | `free` | 填充 |
| 44 | 74 | `free` | "IsoMedia File Produced with GPAC 0.7.2-DEV" |
| 118 | 816 | `moov` | 含 `mvhd`、音轨信息等 |
| 934 | 548 | `sidx` | Segment Index |
| 1482 | 1984 | `moof` | Movie Fragment（含 `mfhd`、`traf`、`tfhd`、`tfdt`） |
| 3466 | 130772 | `mdat` | 实际音频帧数据 |

结论：

- B 站的 M4S 音频是 **fragmented MP4（ISO BMFF / DASH 分段 MP4）**，不是裸 AAC 流，也不是普通 MP3。
- **必须经过 MP4/M4S 解复用器**把 `moof/mdat` 中的 AAC 帧取出，才能交给 AAC 解码器；“能解 AAC”不等于“能播 M4S”。
- `moov` 位于文件开头，`moof/mdat` 按时间顺序排列，适合顺序流式解复用（无需先下载完整文件）。
- 30216/30232/30280 三个文件均为同一容器结构（`ftyp iso5 ... dash` + `moov` + `sidx` + `moof` + `mdat`）。

## 4. Symphonia 0.6.1 支持验证

依赖：`symphonia = { version = "0.6.1", default-features = false, features = ["isomp4", "aac"] }`。

测试方式：完整下载三个音轨，用 `symphonia::default::get_probe()` 探测容器、`get_codecs().make_audio_decoder()` 创建解码器，顺序读取并解码所有 packet；同时用自定义 `MediaSource`（`is_seekable()=false`、`Seek` 返回 Unsupported）验证非 seekable 流式读取。

| 音轨 | codecs | Symphonia 容器探测 | 解码结果 |
| --- | --- | --- | --- |
| 30280 | `mp4a.40.2` | ISO/MP4 探测成功（AudioCodecId(4103)，profile=1） | 9952 packets，10,190,848 frames（212.3s），48,000 Hz / 2 声道，decode_errors=0 |
| 30232 | `mp4a.40.2` | ISO/MP4 探测成功（profile=1） | 9952 packets，10,190,848 frames（212.3s），48,000 Hz / 2 声道，decode_errors=0 |
| 30216 | `mp4a.40.5`（HE-AAC，profile=4） | 容器探测成功 | **解码器不支持**：`unsupported feature: aac: aac too complex` |

非 seekable 读取验证：30280 与 30232 在使用不可 seek 的 `MediaSource` 时仍能完整探测并解码全部 212.3s（packets/frames 与 seekable 模式一致），说明 moov 在前的 fMP4 可以边下边解，不需要随机 seek。

### 4.1 对音轨选择的结论

- **必须只选择 `mp4a.40.2`（AAC-LC）音轨**：优先 `30280`（bandwidth 最高），回退 `30232`；不要选 `30216`（`mp4a.40.5` HE-AAC），Symphonia 当前无法解码。
- 不要按 id 大小或档位名字机械排序；按 `codecs == "mp4a.40.2"` 过滤后取 `bandwidth` 最大者。
- Hi-Res FLAC（`30251`）在匿名可见视频中不存在，且需要大会员权限；本次不绕过、不纳入 Phase 1 必测范围，后续如获得合法权限再验证 Symphonia `flac` + `isomp4` 对 FLAC-in-MP4 的支持。
- 本次实测音轨采样率为 48,000 Hz，与默认 WASAPI 设备采样率一致；但其他投稿/音质可能为 44,100 Hz 等，引擎仍需实现通用采样率转换。

## 5. Cookie、登录状态与合规

- 匿名状态下搜索、视频详情、playurl、CDN Range 下载均可工作，本次验证未使用任何 Cookie。
- 登录 Cookie 只影响可获得的音质/权限（如高码率、Hi-Res 等）；本项目不得绕过会员、付费、地区或其他访问限制。
- 本次未读取、未保存任何真实 Cookie/Token/个人账号信息；测试仅使用公开视频。
- 原项目请求头会先做网站访客握手（获取 buvid 等访客 Cookie），搜索接口在少数情况下可能需要访客 Cookie；Phase 1 实现应使用 reqwest 的 Cookie Jar 自动处理访客 Cookie，但不得把 Cookie 写入日志或持久化明文配置。

## 6. 对 Phase 1B 音频引擎的输入

1. 音源解析必须区分“视频信息（bvid→cid）”和“播放地址（playurl 按 bvid+cid 获取）”，播放 URL 不长期保存。
2. 音轨选择策略：过滤 `mp4a.40.2`，按 `bandwidth` 降序选最高可用；不支持 HE-AAC 时跳过 30216。
3. 下载与解复用：顺序流式读取 fMP4 字节，使用 Symphonia ISO/MP4 demuxer；非 seekable 流式读取已验证可行。
4. URL 过期/403 处理：重新调用 playurl 获取新地址（限制重试次数，避免死循环），保留原 URL 不修改签名参数。
5. 重试/取消：快速切歌时取消旧播放任务的 HTTP 请求与解码线程，释放旧缓冲区和解码器。
6. 内存：字节流与 PCM 均使用有界缓冲；不要把整首歌读入内存。
