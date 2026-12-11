# MailX Core：vendor 边界

Status: 生效中（用户确认 2026-12）

## 事实

- 邮件引擎是上游 `GuqierMcl/MailX` 的 `core/`（crate 名 `mailx-core`，Apache-2.0，约 21 万行），原样拷入本仓库 `core/`。
- `MailxCore` 是 host 无关的服务对象：`MailxCore::open(path, secrets, runtime_handle, events)`，方法都是同步的，事件通过 `EventSink` 回调外发。
- `core/` 内仍然存在 AI 代码：`src/ai`、`src/assistant`、`src/translate`、`src/tools`、`src/app/ai.rs`，也仍在 `lib.rs` 里 re-export。

## 规则

- **不改 `core/`**。需要的行为在 app 层做；确有必要改时，先记录原因，便于将来和上游同步。
- **随 core 一起 vendor 的外部资源**：`core/src/localization.rs` 用 `include_str!` 读取仓库根的 `locales/{en,zh-CN}/{notifications.json,composeTemplates.json}`。少了这四个文件，`mailx-core` 无法编译（"couldn't read core\src\../../locales/..."）。
- **不接 AI**：app 不得调用 `ai` / `assistant` / `translate` / `tools` 相关 API，不提供 AI 入口、AI 设置页、翻译按钮、MCP。
- 用了上游代码就要保留归属：`LICENSE`（Apache-2.0）、`NOTICE` 里写明来自 MailX 与 cpui。

## 已知取舍

- AI 代码留在 vendor 里是"不暴露"，不是"已删除"。这是刻意的：删模块会散落改 `app` / `settings` / `storage` 的引用，在"不本地编译"的约束下属于高风险低收益。
