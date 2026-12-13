# 构建策略：只在 GitHub Actions 编译

Status: 生效中（用户确认 2026-12）

## 规则

- 本机**不编译**。不运行 `cargo build` / `cargo check` / `cargo test` / `cargo clippy` / `cargo fmt`，也不启动 `dav` 之类的构建脚本。
- 编译验证统一在 GitHub Actions 完成：`.github/workflows/build.yml`，`windows-latest` 单平台（用户明确只要 Windows）。
- 触发节奏：**一个大模块写完**才 push 并触发一次 Action；不因为小改动反复跑 CI。
- 本地只做静态审查：`read` / `grep` / `lsp_diagnostics`。写代码时假定 API 签名必须自己核对，而不是靠编译器兜底。

## 为什么

- 用户机器上编译 Tauri/图形栈代价高、易卡死；CI 是唯一可信的编译环境。
- 单次 CI 成本高（vendored `mailx-core` 约 21 万行 + `cpui`），因此必须批量验证，而不是逐行验证。

## 推论（写代码时）

- 依赖版本必须钉住（`Cargo.lock` 随 vendor 一起提交），否则 CI 解析出的新版本会掩盖/放大问题。
- 每次推送的改动要"自洽可编译"：宁可少写一个界面，也不要留 `todo!()` 之外的半截函数体。

## 实测（2026-12-11）

- 首次完整构建（run 48780379899）：成功，产物 `mailnative-windows-x64` 约 13 MB（debug）。
- 无缓存时约 10 分钟；有 `Swatinem/rust-cache` 缓存后约 3 分钟。
- 只推文档不会触发构建：工作流对 `**/*.md`、`.trellis/**`、`.agents/**`、`.pi/**` 配了 `paths-ignore`。
- vendor 漏拷外部资源会在 `mailx-core` 编译期报 `couldn't read core\src\../../locales/...`（见 `mailx-core-vendor.md`）。
- 2026-12-13（run `49113743652` / `d399ed5`）：`--locked` 首次验证通过，1m 31s，`cargo build` 零 warning，产物 14 MB。

## 本机查看 CI

- 本机没有 `cargo` / `rustup`；`gh` 在 `~/.local/bin/gh`（v2.107.0），已用 `~/.git-credentials` 里的 token 长期登录（`~/.config/gh/hosts.yml`，0600）。直接可用，配额 5000/h：

  ```sh
  gh run list --limit 3
  gh run watch <run-id> --exit-status
  gh run view <run-id> --log
  ```

- 未登录时直连 `api.github.com` 会被共享出口 IP 限流（60/h），那种情况才需要代理 `127.0.0.1:17890`（`export https_proxy=http://127.0.0.1:17890`）；`git push` 直连正常。

## CI 常见报错与对应做法

- **开屏黑屏 / `an icon-only button needs a tooltip`**：`cpui` 的 `Button`、`toggle`、`segmented` 在 debug 构建下断言「icon-only 必须有 tooltip」，而 CI 产出的就是 debug 包，所以断言在用户机器上照样 panic（进程退出码 101，窗口只剩黑的）。凡是 `.icon_only()` 的调用，同一条链上必须跟 `.tooltip("...")`（或 `.action(...)`，它会拿动作文字当 tooltip）。

- **E0063 missing field**：给结构体加了字段，但某处用完整字面量构造。加字段后先 `grep -n "StructName {" app/src` 把所有显式字面量补上（`..Default::default()` 的地方不用）。
- **E0499 cannot borrow `*ui` as mutable more than once**：把 `Element` 绑定到变量，或在一行里 `ui.xxx().bg(ui.theme().muted)`。前者用 `.when(...)` 链式，后者在函数开头 `let t = ui.theme();`。
- **couldn't read .../locales/...**：vendor `mailx-core` 时漏拷仓库根的 `locales/{en,zh-CN}/{notifications,composeTemplates}.json`。

## 锁文件（2026-12-13 补齐）

- 之前的 `Cargo.lock` 是 vendor `core/` 时带过来的上游锁文件：里面没有 `app` 自己的 `cpui` 和 `mailnative`，所以工作流一直不敢用 `--locked`，“钉住版本”对 UI 栈没生效。
- 2026-12-13 从 CI 产物 `cargo-lock`（`windows-latest` 上 `cargo build` 解析出的完整锁文件）取回并提交，构建步骤改成 `cargo build --package mailnative --locked`，上传锁文件的临时步骤已删除。
- 新锁文件 685 个包（旧的 835，多出来的是上游其它成员的 tauri/gtk/axum 依赖），`cpui 0.2.1` 与 `mailnative 0.1.0` 都在里面。
- 本机没有 cargo，以后要更新依赖仍靠一次 CI 运行产出锁文件，不要手改锁文件里的依赖版本。

## 开窗自检（2026-12-14）

- `build.yml` 在 Build 之后、上传产物之前有一步 `Open the app`（`pwsh`）：用 `Start-Process` 起 `target/debug/mailnative.exe`，stdout/stderr 重定向到 `%RUNNER_TEMP%\mailnative-open\`，最多等 20s 出现窗口。
- 判据：进程自己退出（打印退出码与 stderr）、stderr 里出现 `panicked at`、20s 内没有 ≥400x300 的可见窗口、窗口不再 `Responding`、窗口截图抽样色数 ≤ 2 而整屏有内容（空白/黑屏）都算失败。
- **不要用 `Get-Process ... MainWindowHandle`**：它挑到的是进程里某个 16x16 的辅助窗口（标题为空），首轮因此误报“没开窗”、截出一张 1 色的 16x16 图。改为 `EnumWindows` + `GetWindowRect` 取该进程面积最大的可见窗口。
- 窗口标题只打进日志、不当判据（`MainWindowTitle` 同样来自上面那个不可靠的口径）。
- 截图 `window.png` / `screen.png` 与 stdout/stderr 一起作为 `mailnative-open` 产物上传（`if: always()`），失败时也能直接看图。
- 实测（run `49133397582`）：`title='MailNative' size=1024x768 responding=True`，抽样 108 色，截图里侧边栏 / 空列表 / 空状态都在。runner 屏幕是 1024x768，比窗口的 1180x760 小，图右边被裁一点属正常。
- 2026-12-14 起 `app/src/main.rs` 是 `#![cfg_attr(windows, windows_subsystem = "windows")]`：**任何 profile 都没有命令行窗口**（之前 debug 包在窗口后面挂一个黑色控制台）。代价是 panic 没有 stderr 可看，所以加了 `install_panic_log()`：panic 消息 + backtrace 追加到 `%APPDATA%\MailNative\crash.log`；CI 既看 stderr 重定向也看这个文件。
- 这一步只能证明**首屏**能开；草稿、写信、设置等弹窗要上手点，靠静态 review 盯 `icon_only`。
- `actions/upload-artifact@v5` 会在日志里报 Node.js 20 弃用警告，不影响构建，等官方版本再说。
