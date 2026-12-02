<p align="center">
  <img src="assets/logo_banner.png" alt="闪墨 Scribolt" height="72" />
</p>

# 闪墨 (Scribolt) · AI 原生文本编辑器

**极速编辑，让每一行文字拥有智能。**

基于 **Rust + GPUI (`gpui-kit`)** 构建的原生 GPU 加速通用文本与文档编辑器（程序名：`scribolt`），专注 **秒开各类文件、丰富文档格式预览、深度 AI 编辑体验**。

---

## 核心特性

### 1. 极速打开 & 全面格式支持
- **原生 GPU 渲染**：无 Electron / WebView 开销，启动与输入毫秒级响应。
- **40+ 编程语言语法高亮**（内置 tree-sitter）：Rust, Python, TypeScript/JS/TSX, Go, C/C++, C#, Java, Kotlin, Swift, Zig, HTML/CSS, JSON, YAML, TOML, SQL, Bash, Markdown, Diff, GraphQL, Protobuf 等，支持文件名/扩展名 + Shebang/内容自动识别。
- **常用富文档与图片自动展示**：
  - **图片**：PNG / JPG / JPEG / WebP / GIF / BMP / ICO / TIFF（自适应缩放、放大/缩小、查看尺寸与文件大小）。
  - **电子表格**：XLSX / XLS / XLSM / XLSB / ODS（多工作表切换 + 原生交互式表格视图）。
  - **文档与演示文稿**：Word (DOCX / DOC / ODT / RTF)、PDF、PowerPoint (PPTX) 自动提取并排版渲染，支持一键复制全文与 AI 问答上下文。
- **大文件极速模式（> 20MB）**：自动降级关闭重型语法解析和自动换行，超大日志与数据文件秒开。
- **自动编码识别与无损回写**：支持 UTF-8 / UTF-8 BOM / UTF-16 LE & BE / GBK / GB18030 / Shift-JIS 等编码自动探测；原子写入防损坏。
- **Markdown 实时分屏预览**：右侧实时渲染预览，一键切换（`Ctrl+Shift+M`）。
- **CSV 交互表格视图**：自动嗅探分隔符（`,` / `;` / `\t` / `|`），支持表格视图与纯文本视图一键切换。
- **Log 实时追踪模式（Live Tail）**：只读实时追踪日志文件追加内容。
- **居中选项卡式搜索与替换**：`Ctrl+F`（搜索）/ `Ctrl+H`（替换）分选项卡切换，支持正则、大小写、全词匹配与实时编辑器高亮。
- **深色 / 浅色外观热切换**：内置 Tokyo Night / Catppuccin / Everforest / Solarized 多套深浅主题，支持一键热切换（`Ctrl+Shift+T`）。
- **国际化支持（默认简体中文）**：完整内置简体中文 / English 双语界面，支持在设置（`Ctrl+,`）、菜单栏或命令面板中一键实时切换，无需重启。

### 2. AI 原生编辑侧边栏
- **标准协议灵活接入**：内置 `chat`（`/chat/completions`）、`response`（`/responses`）、`message`（`/v1/messages`）三种接口协议下拉选择，兼容主流云端与本地大模型接口。
- **流式 SSE 实时生成 + 随时中断**：后台线程流式输出，UI 永不卡顿。
- **编辑 / 对话双模式侧边栏 (`Ctrl+K` / `Ctrl+L`)**：
  - 点击顶部栏 **✦ AI 编辑** 打开右侧可调宽 AI 侧边栏，自动捕获当前选区、文档或富文档上下文。
  - **编辑模式**：实时展示 **Unified Line Diff 预览（`+` 绿 / `-` 红）**，一键应用为单步可撤销编辑（`Ctrl+Z` 完整撤回）。
  - **对话模式**：多轮上下文问答，支持代码块一键 **Apply** / **Insert** / **Copy**。

---

## 常用快捷键

| 功能 | Windows / Linux | macOS |
|---|---|---|
| 打开 / 关闭 AI 侧边栏 | `Ctrl + K` / `Ctrl + L` | `Cmd + K` / `Cmd + L` |
| 查找 / 替换 | `Ctrl + F` / `Ctrl + H` | `Cmd + F` / `Cmd + H` |
| 命令面板（命令 / 语言 / 主题） | `Ctrl + Shift + P` | `Cmd + Shift + P` |
| 切换深色 / 浅色外观 | `Ctrl + Shift + T` | `Cmd + Shift + T` |
| 打开文件 / 拖拽文件 | `Ctrl + O` | `Cmd + O` |
| 新建 / 关闭标签页 | `Ctrl + N` / `Ctrl + W` | `Cmd + N` / `Cmd + W` |
| 保存 / 另存为 | `Ctrl + S` / `Ctrl + Shift + S` | `Cmd + S` / `Cmd + Shift + S` |
| 跳转到行 | `Ctrl + G` | `Cmd + G` |
| 切换 Markdown 预览 | `Ctrl + Shift + M` | `Cmd + Shift + M` |
| 打开设置（外观 / 语言 / AI 模型） | `Ctrl + ,` | `Cmd + ,` |

---

## 快速构建与运行

```bash
# 运行开发版本（可直接传入要打开的文件路径）
cargo run -- README.md

# 只读模式打开文件
cargo run -- --read-only some.log

# 运行单元测试
cargo test

# 构建发布版本（产物：scribolt / scribolt.exe）
cargo build --release
```

> **Windows 构建提示**：编译 GPUI 着色器需要 Windows SDK 中的 `fxc.exe` 位于 `PATH` 中（例如 `D:\Windows Kits\10\bin\<version>\x64`）。

---

## 架构说明

详细模块分层与数据流设计见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。
