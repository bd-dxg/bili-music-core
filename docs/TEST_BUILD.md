# 限时测试包

用于把未发布的修复交给外部用户验证时，打一个带到期时间的测试包。正式版不设环境变量，行为完全不受影响。

## 打包

```powershell
pwsh scripts/build-test-package.ps1 -Days 10
```

- 输出：`dist/bili-music-core-v{版本}-test-{天数}d-win-x64.exe`
- 脚本做的事：设 `BILI_TEST_BUILD_DAYS=<天数>` → `cargo build --release --locked` → 复制到 `dist\` → 清掉环境变量 → 打印到期日期。
- 只产出本地文件，不上传 GitHub Release，也不改版本号与 `latest.json`。
- 测试包沿用当前 `Cargo.toml` 的版本号，不要用 tag 触发发布流水线发测试包（预发布 tag 也不携带到期时间）。

## 到期时间的写入与计算

- `build.rs` 读取 `BILI_TEST_BUILD_DAYS`（`cargo:rerun-if-env-changed`），把三个值注入编译期常量：天数、打包日、到期时刻。
- 时间按中国时区（UTC+8）计算：到期时刻 = 打包当天 + N 天的 00:00。例如 2027-01-02 打包 10 天，到期时间为 2027-01-12 00:00。
- 未设置该变量时 `src/test_build.rs` 的 `info()` 返回 `None`，所有到期检查与标题装饰都不生效。
- 正常构建（不设变量）会自动重跑构建脚本清掉到期信息，不会把测试包标记留在正式产物里。

## 程序里的表现

- 窗口标题与自绘标题栏：`bili-music-core 测试包（有效期至 YYYY-MM-DD）`；正式版仍为 `bili-music-core`。
- 关于页不显示测试包信息，和正式版一致。
- 启动时检查一次到期，之后每小时再检查一次（程序常驻托盘跨过到期时刻也会处理）。
- 到期后弹出「测试包已到期」弹窗，显示打包日期与有效期天数：
  - 点「前往下载」：用默认浏览器打开 https://music.bddxg.top/#bmc-download-title ，然后退出程序；
  - 点「取消」：不打开浏览器，同样退出程序（弹窗不能取消关闭）。

## 代码位置

| 文件 | 职责 |
| --- | --- |
| `build.rs` | 读取 `BILI_TEST_BUILD_DAYS`，注入 `BILI_TEST_BUILD_DAYS` / `BILI_TEST_BUILD_DAY` / `BILI_TEST_BUILD_EXPIRES_AT` |
| `src/test_build.rs` | 到期信息解析、是否到期判断、到期日期格式化、窗口标题生成、官网下载地址常量 |
| `src/ui/test_build_dialogs.rs` | 到期弹窗内容与退出标记 |
| `src/ui/controller_hooks.rs` | `check_test_build_expiry`（启动与每小时检查）、`finish_test_build_exit`（打开官网并退出） |
| `src/main.rs` | 启动设置窗口标题、启动检查与每小时定时器 |
| `src/platform/link.rs` | 浏览器白名单：B 站视频页 + 官网下载页固定地址 |
| `scripts/build-test-package.ps1` | 打包脚本 |

## 本地验证到期效果

真实等待到期时间不现实，可临时验证：

1. 临时把 `build.rs` 里的 `expires_at` 改成 `now - 60`，设 `BILI_TEST_BUILD_DAYS=10` 做一次 debug 构建。
2. 启动应弹出到期弹窗，标题带「测试包（有效期至 …）」；点「前往下载」应打开官网并退出进程。
3. 改回 `build.rs`，不设变量重新构建，启动应无弹窗、标题恢复 `bili-music-core`。

## 限制

- 到期判断依赖本机系统时间，改系统时间可以绕过，仅作为使用期限提醒，不是防破解机制。
- 测试包到期前不会在界面提示剩余天数，只在到期后提示。
