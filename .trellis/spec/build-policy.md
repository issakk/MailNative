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

## CI 常见报错与对应做法

- **E0063 missing field**：给结构体加了字段，但某处用完整字面量构造。加字段后先 `grep -n "StructName {" app/src` 把所有显式字面量补上（`..Default::default()` 的地方不用）。
- **E0499 cannot borrow `*ui` as mutable more than once**：把 `Element` 绑定到变量，或在一行里 `ui.xxx().bg(ui.theme().muted)`。前者用 `.when(...)` 链式，后者在函数开头 `let t = ui.theme();`。
- **couldn't read .../locales/...**：vendor `mailx-core` 时漏拷仓库根的 `locales/{en,zh-CN}/{notifications,composeTemplates}.json`。
