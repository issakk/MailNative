# MailNative

本地优先的桌面邮件客户端：邮件引擎来自 [MailX](https://github.com/GuqierMcl/MailX)，界面用 [CPUI](https://github.com/DEEIX-AI/cpui) 重写。

- **纯 Rust、无 webview**：界面由 CPUI 在 CPU 上直接渲染，整个应用是一个原生二进制文件。
- **没有 AI**：不含 AI 助手、邮件摘要、翻译、MCP 这些能力，也没有任何设置项或入口。
- **本地优先**：邮件、草稿、附件都存在本机；密码和授权码存在系统凭据库（Windows Credential Manager / macOS 钥匙串 / Secret Service）。

## 目录结构

| 路径 | 内容 |
| --- | --- |
| `core/` | vendor 自 MailX 的邮件引擎 `mailx-core`（Apache-2.0，原样保留，不改动） |
| `app/` | 本项目的界面与宿主：CPUI 窗口、账号表单、邮件列表、阅读窗格、写信 |
| `.github/workflows/build.yml` | Windows 构建（唯一允许的编译入口） |
| `.trellis/spec/` | 项目约定（构建策略、vendor 边界、UI 栈） |

引擎负责账号、IMAP/POP3/EWS 同步、本地缓存与全文搜索、草稿、附件、SMTP 发送队列；界面只做展示和转发动作。HTML 正文由引擎转成纯文本投影（`EmailBody.text`）后再渲染，因此不需要浏览器内核。

## 构建

本机不编译。所有编译验证在 GitHub Actions 的 `build` 工作流里完成（`windows-latest`），推送后到 Actions 页面下载 `mailnative-windows-x64` 产物（`mailnative.exe`）。只推文档（`*.md`、`.trellis/`）不会触发构建。

当前状态：`main` 上首次完整构建已通过，产物约 13 MB（debug）。

想在本机运行（可选，不推荐在开发机上做完整构建）：

```sh
cargo run -p mailnative
```

首次运行会创建数据目录 `%APPDATA%\MailNative`（macOS 为 `~/Library/Application Support/MailNative`），然后在「添加账号」里填写邮箱地址、密码/授权码和服务器设置。

## 已实现 / 未实现

已实现：账号添加（IMAP/SMTP + 常见服务商预设）、多账号收件箱与各角色文件夹、自定义文件夹、搜索、按需拉取正文与列表摘要、星标/已读/归档/删除与删除撤销、回复（引擎生成引用草稿）与写信发送、手动同步、系统凭据库保存密码。

未实现：附件下载与添加、草稿箱浏览（本地草稿）、账号编辑/删除、邮件移动与文件夹管理、会话视图、OAuth 登录、通知与托盘。

## 许可证

Apache License 2.0，见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。
