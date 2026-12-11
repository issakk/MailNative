# Spec Index

| Spec | Purpose | When to Use |
|------|---------|-------------|
| [Build Policy](./build-policy.md) | 只允许在 GitHub Actions 编译；大模块才触发 | 任何要跑 cargo / 提交代码之前 |
| [MailX Core Vendor](./mailx-core-vendor.md) | vendored engine 的边界：保持原样、不接 AI | 改 `core/`、接 core API、讨论 AI 功能时 |
| [UI Stack](./ui-stack-cpui.md) | UI 一律 cpui，无 Tauri / webview | 加界面、选依赖时 |
| [Guides](./guides/index.md) | mini-trellis 记忆层使用说明 | 记录/检索项目知识 |
