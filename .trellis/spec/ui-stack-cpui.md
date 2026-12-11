# UI 栈：cpui（纯 Rust，CPU 渲染）

Status: 生效中（用户确认 2026-12）

## 规则

- UI 用 crates.io 上的 `cpui`（0.2.1，Rust 1.89+，edition 2024）重写，风格跟 cpui 的组件与主题走（shadcn 风格：`ui.row()/column()` + 链式样式 + `Theme` 色板）。
- 不用 Tauri、不用 webview、不用 Vue/前端构建链。界面是 immediate mode：`impl App for X { fn ui(&mut self, ui: &mut Ui<'_>) }`。
- 后台线程（`mailx-core` 的同步 worker）要让界面刷新时，用 `ui.waker()` 拿 `Waker` 调 `wake()`，UI 侧每帧 drain 事件队列。
- 邮件正文走 `rich_text` / `text`（纯文本投影），HTML 由 app 层转纯文本；不引入浏览器内核。

## 为什么

- cpui 自带 40+ 组件、主题、i18n、虚拟列表、无障碍，800×600 窗口约 27 MB，没有 GPU 依赖。
- 去掉 webview 后，整个应用是单一 Rust 二进制，交叉编译与 CI 产物都简单。

## 注意

- cpui 的 `App` 每帧重跑 `ui()`：不要在 `ui()` 里做 IO。列表/详情等数据缓存在 app 状态里，事件到达时才重查。

### 已踩过的坑

- **不要把 `Element` 绑定到变量**。`Element` 带 `Drop`，绑定后它对 `&mut Ui` 的借用会活到作用域结束，后面任何 `ui.*` 调用都是 E0499。要条件样式就用一次链式调用：`ui.text(x).when(cond, |t| t.font_semibold()).truncate();`。
- 交互容器（可点整行）用 `children_with_response` 拿 `Response`；行内的按钮点击归按钮，不会穿透到容器。
- `Empty`、`Dialog` 这类返回 widget 而不是 `Element` 的组件，必须调用 `.children(...)` 才会真正绘制/关闭。
