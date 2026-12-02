# Scribolt Architecture

**Scribolt** is a lightweight, native GPU-accelerated, AI-enhanced universal editor built in Rust on [GPUI](https://www.gpui.rs/) (`gpui-kit`), taking architectural inspiration from [Fulgur](https://github.com/fulgur-app/Fulgur) while adding a first-class, provider-agnostic AI editing engine.

---

## 1. Design Goals

1. **Instant Startup & Fast File Opening**
   - Pure native Rust + GPU rendering via GPUI (no Electron, no WebView, no JS runtime).
   - Asynchronous file loading on background executors so the UI stays at 60+ fps.
   - Automatic Large-File Mode (> 20 MB): gracefully disables tree-sitter parsing, folding, and soft-wrap so huge logs and data dumps open instantaneously.
   - Automatic character encoding detection (`chardetng` + `encoding_rs`: UTF-8, UTF-16 BOM, GBK/GB18030, Shift-JIS, Latin-1, etc.) with lossless re-encoding on save and atomic file writes.

2. **Comprehensive Format & Editing Support**
   - **40+ Languages** via tree-sitter grammars built into `gpui-kit`, with filename, extension, and content/shebang detection.
   - **Markdown Live Side-by-Side Preview** (`TextView` in a resizable split pane).
   - **CSV Interactive Table View** (delimiter sniffing + `DataTable` grid, toggleable with raw text mode).
   - **Log Live Tail / Follow Mode** (read-only live tailing of appended file bytes).
   - **Built-in Formatters** (JSON Pretty-Print / Minify / Validate).
   - **Full Text-Editing Ergonomics**: Multi-tab bar, Find & Replace (regex / case / whole-word), Jump to Line, Command Palette, Session Restore, External File Change Watching, and Hot-Reloadable Themes.

3. **First-Class AI Editing Engine**
   - **Provider-Agnostic**: Works with OpenAI-compatible APIs (OpenAI, DeepSeek, Qwen/DashScope, SiliconFlow, OpenRouter, vLLM, LM Studio, Ollama `/v1`), Anthropic Claude (`/v1/messages`), and local Ollama (`/api/chat`).
   - **Non-Blocking SSE Streaming**: HTTP streaming runs on a dedicated background worker thread and streams chunks into GPUI via bounded/unbounded async channels with instant `AtomicBool` cancellation.
   - **Two Integrated Workflows**:
     - **Inline AI Edit (`Ctrl+K`)**: Context-aware selection/document transform with preset actions (Polish, Fix, Translate, Explain, Structure, Generate), real-time streaming, pure-Rust unified line diff preview (`+` / `-`), and **single-step undoable Apply** (`Ctrl+Z` reverts the entire AI edit cleanly).
     - **AI Assistant Side Panel (`Ctrl+L`)**: Resizable split-pane multi-turn assistant with active file/selection context injection, quick code-block Apply / Insert / Copy actions, and inline model/API settings.

---

## 2. Layered Module Architecture

```
src/
├── main.rs                    # Entrypoint: CLI args (--read-only, files), GPUI bootstrap
├── lib.rs                     # Library root
└── scribolt/
    ├── mod.rs                 # Main Scribolt window coordinator (Entity<Scribolt>)
    ├── settings.rs            # Persistent AppSettings, EditorSettings, AiSettings
    ├── session.rs             # Session snapshot persistence (open tabs & unsaved buffers)
    ├── languages.rs           # SupportedLanguage enum, detection, tree-sitter registry mapping
    │
    ├── files/                 # Storage & format layer (pure Rust, zero UI coupling)
    │   ├── encoding.rs        # Auto encoding detection & lossless encode/decode
    │   ├── io.rs              # Atomic writes, safe reads, large-file threshold
    │   ├── csv_support.rs     # Delimiter detection, CSV parse & serialize
    │   ├── formatter.rs       # JSON pretty/minify/validate & text utilities
    │   └── watcher.rs         # External disk change watcher (notify)
    │
    ├── ai/                    # AI engine layer (pure Rust, zero UI coupling)
    │   ├── config.rs          # Provider presets, credentials + env fallback
    │   ├── client.rs          # Streaming SSE HTTP client (ureq) + cancel token
    │   ├── prompt.rs          # Context-aware prompt & code extraction builders
    │   └── diff.rs            # LCS line-level diff engine for edit preview
    │
    └── ui/                    # Presentation layer (GPUI views & components)
        ├── actions.rs         # GPUI actions & OS-aware keybindings
        ├── themes.rs          # Bundled theme extraction & ThemeRegistry integration
        ├── tab.rs             # EditorTab state, modified fingerprinting, undoable replace
        ├── title_bar.rs       # Custom title bar + native/embedded menu bar
        ├── tab_bar.rs         # Multi-tab strip with New/Open/Save/AI quick buttons
        ├── status_bar.rs      # Cursor Ln/Col, Encoding, Language, Mode toggles, AI status
        ├── search_bar.rs      # Find & Replace bar with regex/case/word & match count
        ├── markdown_preview.rs# Live-synced Markdown preview pane
        ├── csv_table.rs       # DataTable delegate for CSV files
        ├── ai_inline_bar.rs   # Ctrl+K Inline AI Edit & Diff review bar
        ├── ai_panel.rs        # Ctrl+L Resizable AI Assistant side panel
        ├── command_palette.rs # Ctrl+Shift+P fuzzy command palette, language & theme pickers
        └── settings_dialog.rs # Interactive Settings modal (Editor + AI config)
```

---

## 3. Key Architectural Principles

### 3.1 Clean Separation Between Core Logic and GPUI Views
- `files::*`, `ai::*`, `languages`, `settings`, and `session` are **pure Rust modules** with no GPUI `Window` or `Context` dependency. They are independently unit-testable via `cargo test`.
- `ui::*` views subscribe to entity events and delegate business operations to the core modules or background executors.

### 3.2 Entity-Event Composition (Inspired by Fulgur)
- `Scribolt` is the window-level coordinator holding:
  - `tabs: Vec<EditorTab>` (each wrapping an `Entity<EditorState>`)
  - Sub-views (`TitleBar`, `TabBar`, `StatusBar`, `SearchBar`, `AiInlineBar`, `AiPanel`, `CommandPalette`)
- Child views emit typed GPUI events (`TabBarEvent`, `StatusBarEvent`, `AiInlineEvent`, `AiPanelEvent`, `CommandPaletteEvent`) instead of mutating parent state directly, preventing borrow conflicts and making every feature cleanly decoupled.

### 3.3 Undo-Safe AI Editing Pipeline
```
Active EditorTab (selection or full buffer + language + filename)
        │
        ▼
ai::prompt::build_inline_edit_prompt(...)
        │
        ▼
ai::client::stream_chat(...) [Background Thread + AtomicBool Cancel]
        │  (futures mpsc channel: AiStreamChunk::Delta / Done / Error)
        ▼
AiInlineBar / AiPanel (live 60fps UI update + ai::diff::compute_line_diff)
        │  [User clicks Accept / Ctrl+Enter]
        ▼
ui::tab::replace_editor_range / replace_editor_text_undoable
        │
        ▼
EditorState undo stack (single Ctrl+Z reverts the entire AI edit)
```

### 3.4 Extensibility Roadmap
- **Phase 1 (Current v0.1)**: Core GPUI editor, 40+ languages, auto-encoding, Markdown preview, CSV table view, Log tail, Find/Replace, Command Palette, Themes, Session restore, Inline AI Edit with Diff (`Ctrl+K`), AI Assistant Side Panel (`Ctrl+L`), multi-provider streaming (OpenAI-compatible / Anthropic / Ollama).
- **Phase 2**: Multi-file workspace sidebar / fuzzy file finder (`Ctrl+P`), ghost-text inline AI autocomplete, MCP tool calling in AI panel.
- **Phase 3**: SSH/SFTP remote editing, split editor groups, embedded terminal.
