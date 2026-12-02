//! Lightweight, zero-allocation internationalization (i18n) for Scribolt.
//!
//! Defaults to Simplified Chinese (`Locale::ZhCn`) and supports instant live
//! switching to English (`Locale::EnUs`). Every UI string is a typed field on
//! [`Strings`], so missing translations are caught at compile time.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

/// Supported UI locales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Locale {
    /// Simplified Chinese (default).
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    /// English (US).
    #[serde(rename = "en-US")]
    EnUs,
}

impl Locale {
    pub const ALL: &'static [Self] = &[Self::ZhCn, Self::EnUs];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::EnUs => "en-US",
        }
    }

    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ZhCn => "简体中文",
            Self::EnUs => "English",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::ZhCn => Self::EnUs,
            Self::EnUs => Self::ZhCn,
        }
    }

    const fn as_u8(self) -> u8 {
        match self {
            Self::ZhCn => 0,
            Self::EnUs => 1,
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::EnUs,
            _ => Self::ZhCn,
        }
    }
}

static CURRENT_LOCALE: AtomicU8 = AtomicU8::new(0); // 0 = ZhCn (default)

/// Return the currently active UI locale.
#[must_use]
pub fn current_locale() -> Locale {
    Locale::from_u8(CURRENT_LOCALE.load(Ordering::Relaxed))
}

/// Set the active UI locale globally (syncing both Scribolt and `gpui-kit` built-in widgets).
pub fn set_locale(locale: Locale) {
    CURRENT_LOCALE.store(locale.as_u8(), Ordering::Relaxed);
    let gpui_locale = match locale {
        Locale::ZhCn => "zh-CN",
        Locale::EnUs => "en",
    };
    gpui_kit::component::set_locale(gpui_locale);
}

/// Return the compile-time string table for the currently active locale.
#[must_use]
pub fn tr() -> &'static Strings {
    strings_for(current_locale())
}

/// Return the compile-time string table for a specific locale.
#[must_use]
pub const fn strings_for(locale: Locale) -> &'static Strings {
    match locale {
        Locale::ZhCn => &ZH_CN,
        Locale::EnUs => &EN_US,
    }
}

/// Complete typed translation table for Scribolt.
pub struct Strings {
    // Brand identity
    pub app_name: &'static str,
    pub app_full_title: &'static str,
    pub app_tagline: &'static str,
    pub ai_brand_name: &'static str,
    pub menu_about: &'static str,
    pub about_title: &'static str,
    pub pal_cmd_about: &'static str,
    pub menu_check_updates: &'static str,
    pub pal_cmd_check_updates: &'static str,
    pub about_check_updates: &'static str,
    pub about_github_repo: &'static str,

    // Updates
    pub update_dialog_title: &'static str,
    pub update_checking: &'static str,
    pub update_up_to_date: &'static str,
    pub update_no_releases: &'static str,
    pub update_check_failed: &'static str,
    pub update_release_notes: &'static str,
    pub update_download_install: &'static str,
    pub update_downloading: &'static str,
    pub update_ready_title: &'static str,
    pub update_ready_desc: &'static str,
    pub update_close_and_install: &'static str,
    pub update_launched: &'static str,
    pub update_download_failed: &'static str,
    pub update_launch_failed: &'static str,
    pub update_open_release_page: &'static str,
    pub update_later: &'static str,

    // Common
    pub untitled: &'static str,
    pub cancel: &'static str,
    pub save: &'static str,
    pub open: &'static str,
    pub copy: &'static str,
    pub settings: &'static str,
    pub config: &'static str,
    pub clear: &'static str,
    pub stop: &'static str,
    pub send: &'static str,
    pub go: &'static str,
    pub none: &'static str,

    // Menus
    pub menu_file: &'static str,
    pub menu_new_tab: &'static str,
    pub menu_open_file: &'static str,
    pub menu_save: &'static str,
    pub menu_save_as: &'static str,
    pub menu_close_tab: &'static str,
    pub menu_settings: &'static str,
    pub menu_quit: &'static str,

    pub menu_edit: &'static str,
    pub menu_undo: &'static str,
    pub menu_redo: &'static str,
    pub menu_cut: &'static str,
    pub menu_copy: &'static str,
    pub menu_paste: &'static str,
    pub menu_find: &'static str,
    pub menu_find_replace: &'static str,
    pub menu_jump_to_line: &'static str,
    pub menu_format_doc: &'static str,
    pub menu_format_json: &'static str,
    pub menu_minify_json: &'static str,
    pub menu_trim_whitespace: &'static str,

    pub menu_view: &'static str,
    pub menu_command_palette: &'static str,
    pub menu_toggle_md_preview: &'static str,
    pub menu_toggle_csv_view: &'static str,
    pub menu_toggle_log_tail: &'static str,
    pub menu_toggle_soft_wrap: &'static str,
    pub menu_toggle_theme_mode: &'static str,
    pub menu_select_theme: &'static str,
    pub menu_switch_ui_language: &'static str,

    pub menu_ai: &'static str,
    pub menu_ai_inline: &'static str,
    pub menu_ai_panel: &'static str,
    pub menu_ai_settings: &'static str,

    // Tab bar & Unified Titlebar
    pub tb_menu_tooltip: &'static str,
    pub tb_new_tooltip: &'static str,
    pub tb_open_tooltip: &'static str,
    pub tb_save_tooltip: &'static str,
    pub tb_ai_edit_label: &'static str,
    pub tb_ai_edit_tooltip: &'static str,
    pub tb_ai_chat_label: &'static str,
    pub tb_ai_chat_tooltip: &'static str,
    pub tb_cmd_tooltip: &'static str,
    pub tb_theme_to_light: &'static str,
    pub tb_theme_to_dark: &'static str,
    pub tb_settings_tooltip: &'static str,
    pub win_minimize: &'static str,
    pub win_maximize: &'static str,
    pub win_restore: &'static str,
    pub win_close: &'static str,

    // Editor Right-Click Context Menu
    pub ctx_ai_inline: &'static str,
    pub ctx_ai_panel: &'static str,
    pub ctx_select_all: &'static str,
    pub ctx_format_doc: &'static str,
    pub ctx_reveal_in_fm: &'static str,

    // AI Panel Starter Prompts & Redesigned Sidebar
    pub ai_mode_edit: &'static str,
    pub ai_mode_chat: &'static str,
    pub ai_panel_subtitle: &'static str,
    pub ai_composer_hint: &'static str,
    pub ai_composer_edit_placeholder: &'static str,
    pub ai_diff_badge: &'static str,
    pub ai_starter_1_title: &'static str,
    pub ai_starter_1_desc: &'static str,
    pub ai_starter_1_prompt: &'static str,
    pub ai_starter_2_title: &'static str,
    pub ai_starter_2_desc: &'static str,
    pub ai_starter_2_prompt: &'static str,
    pub ai_starter_3_title: &'static str,
    pub ai_starter_3_desc: &'static str,
    pub ai_starter_3_prompt: &'static str,

    // Status bar
    pub sb_preview_on: &'static str,
    pub sb_preview_off: &'static str,
    pub sb_csv_table: &'static str,
    pub sb_csv_text: &'static str,
    pub sb_tail_live: &'static str,
    pub sb_tail_off: &'static str,
    pub sb_large_file: &'static str,
    pub sb_read_only: &'static str,
    pub sb_ln: &'static str,
    pub sb_col: &'static str,
    pub sb_sel: &'static str,

    // Search bar
    pub search_tab_find: &'static str,
    pub search_tab_replace: &'static str,
    pub search_no_results: &'static str,
    pub search_readonly_hint: &'static str,
    pub search_placeholder: &'static str,
    pub replace_placeholder: &'static str,
    pub search_match_case: &'static str,
    pub search_whole_word: &'static str,
    pub search_regex: &'static str,
    pub search_prev: &'static str,
    pub search_next: &'static str,
    pub search_replace: &'static str,
    pub search_replace_all: &'static str,

    // Jump to line dialog
    pub jump_title: &'static str,
    pub jump_placeholder: &'static str,

    // AI Config & Providers
    pub ai_unconfigured: &'static str,
    pub ai_no_key_suffix: &'static str,
    pub provider_openai_compat: &'static str,
    pub provider_anthropic: &'static str,
    pub provider_ollama: &'static str,
    pub err_missing_openai_key: &'static str,
    pub err_missing_anthropic_key: &'static str,
    pub err_missing_gemini_key: &'static str,

    // AI Quick Actions
    pub qa_polish: &'static str,
    pub qa_fix: &'static str,
    pub qa_translate: &'static str,
    pub qa_explain: &'static str,
    pub qa_format: &'static str,
    pub qa_continue: &'static str,

    // Inline AI Bar
    pub ai_inline_title: &'static str,
    pub ai_inline_placeholder: &'static str,
    pub ai_inline_no_tab: &'static str,
    pub ai_inline_scope_selection: &'static str,
    pub ai_inline_scope_lines: &'static str,
    pub ai_inline_scope_full_file: &'static str,
    pub ai_inline_quick: &'static str,
    pub ai_inline_generate: &'static str,
    pub ai_inline_streaming: &'static str,
    pub ai_inline_diff_title: &'static str,
    pub ai_inline_insert_below: &'static str,
    pub ai_inline_discard: &'static str,
    pub ai_inline_accept: &'static str,
    pub ai_error_prefix: &'static str,

    // AI Panel
    pub ai_panel_placeholder: &'static str,
    pub ai_panel_welcome_title: &'static str,
    pub ai_panel_welcome_1: &'static str,
    pub ai_panel_welcome_2: &'static str,
    pub ai_panel_welcome_3: &'static str,
    pub ai_panel_you: &'static str,
    pub ai_panel_assistant: &'static str,
    pub ai_panel_thinking: &'static str,
    pub ai_panel_context: &'static str,
    pub ai_panel_attached: &'static str,
    pub ai_panel_detached: &'static str,
    pub ai_panel_insert: &'static str,
    pub ai_panel_apply: &'static str,
    pub ai_panel_active_file: &'static str,
    pub ai_ctx_selection: &'static str,
    pub ai_ctx_bytes: &'static str,

    // Command Palette
    pub pal_placeholder_commands: &'static str,
    pub pal_placeholder_languages: &'static str,
    pub pal_placeholder_themes: &'static str,
    pub pal_group_ai: &'static str,
    pub pal_group_file: &'static str,
    pub pal_group_edit: &'static str,
    pub pal_group_view: &'static str,
    pub pal_group_select_language: &'static str,
    pub pal_group_select_theme: &'static str,
    pub pal_cmd_ai_inline: &'static str,
    pub pal_cmd_ai_panel: &'static str,
    pub pal_cmd_ai_config: &'static str,
    pub pal_cmd_new_tab: &'static str,
    pub pal_cmd_open_file: &'static str,
    pub pal_cmd_save: &'static str,
    pub pal_cmd_save_as: &'static str,
    pub pal_cmd_close_tab: &'static str,
    pub pal_cmd_find_replace: &'static str,
    pub pal_cmd_jump_line: &'static str,
    pub pal_cmd_format_doc: &'static str,
    pub pal_cmd_format_json: &'static str,
    pub pal_cmd_minify_json: &'static str,
    pub pal_cmd_trim_ws: &'static str,
    pub pal_cmd_change_lang: &'static str,
    pub pal_cmd_select_theme: &'static str,
    pub pal_cmd_toggle_theme_mode: &'static str,
    pub pal_cmd_toggle_md: &'static str,
    pub pal_cmd_toggle_csv: &'static str,
    pub pal_cmd_toggle_tail: &'static str,
    pub pal_cmd_toggle_wrap: &'static str,
    pub pal_cmd_switch_ui_lang: &'static str,

    // Settings Dialog
    pub settings_title: &'static str,
    pub settings_general_section: &'static str,
    pub settings_ui_language: &'static str,
    pub settings_appearance: &'static str,
    pub settings_dark_mode: &'static str,
    pub settings_light_mode: &'static str,
    pub settings_theme_preset: &'static str,
    pub theme_tag_dark: &'static str,
    pub theme_tag_light: &'static str,
    pub notif_theme_switched: &'static str,
    pub settings_ai_section: &'static str,
    pub settings_presets: &'static str,
    pub settings_protocol: &'static str,
    pub settings_base_url: &'static str,
    pub settings_model: &'static str,
    pub settings_api_key_ollama: &'static str,
    pub settings_api_key_cloud: &'static str,
    pub settings_api_key_placeholder: &'static str,
    pub settings_editor_section: &'static str,
    pub settings_font_size: &'static str,
    pub settings_tab_size: &'static str,
    pub settings_save_btn: &'static str,

    // Notifications
    pub notif_large_file_mode: &'static str,
    pub notif_lossy_decode: &'static str,
    pub notif_open_failed: &'static str,
    pub notif_readonly_save: &'static str,
    pub notif_saved: &'static str,
    pub notif_saved_utf8_fallback: &'static str,
    pub notif_save_failed: &'static str,
    pub notif_log_tail_needs_file: &'static str,
    pub notif_transform_applied: &'static str,
    pub notif_transform_failed: &'static str,
    pub notif_settings_saved: &'static str,
    pub notif_ai_readonly: &'static str,
    pub notif_ai_applied: &'static str,
    pub notif_ui_lang_switched: &'static str,

    // Rich Document Viewer (Images / Excel / Word / PDF / PPTX)
    pub rich_open_external: &'static str,
    pub rich_copy_text: &'static str,
    pub rich_copied_notif: &'static str,
    pub rich_zoom_fit: &'static str,
    pub rich_rows: &'static str,
    pub rich_cols: &'static str,
    pub rich_sheets: &'static str,
}

pub static ZH_CN: Strings = Strings {
    // Brand identity
    app_name: "闪墨",
    app_full_title: "闪墨 · AI 原生文本编辑器",
    app_tagline: "极速编辑，让每一行文字拥有智能。",
    ai_brand_name: "闪墨 AI",
    menu_about: "关于闪墨...",
    about_title: "关于闪墨",
    pal_cmd_about: "关于: 闪墨 (Scribolt)...",
    menu_check_updates: "检查更新...",
    pal_cmd_check_updates: "更新: 检查 GitHub 新版本...",
    about_check_updates: "检查更新",
    about_github_repo: "GitHub 仓库",

    // Updates
    update_dialog_title: "发现新版本",
    update_checking: "正在从 GitHub 检查更新...",
    update_up_to_date: "当前已是最新版本",
    update_no_releases: "GitHub 仓库暂无已发布的 Release 版本。",
    update_check_failed: "检查更新失败",
    update_release_notes: "更新日志",
    update_download_install: "下载并更新",
    update_downloading: "正在后台下载新版本安装包，请稍候...",
    update_ready_title: "准备关闭并更新",
    update_ready_desc: "新版本安装包已就绪。点击确认后将自动保存当前会话并关闭闪墨，沿用您之前的安装路径与配置静默完成升级，更新结束后自动重新启动。",
    update_close_and_install: "关闭并立即更新",
    update_launched: "正在静默更新，请稍候...",
    update_download_failed: "下载更新失败",
    update_launch_failed: "启动更新程序失败",
    update_open_release_page: "打开发布页",
    update_later: "稍后提醒",

    // Common
    untitled: "未命名",
    cancel: "取消",
    save: "保存",
    open: "打开",
    copy: "复制",
    settings: "设置",
    config: "配置",
    clear: "清空",
    stop: "停止",
    send: "发送",
    go: "跳转",
    none: "无",

    // Menus
    menu_file: "文件",
    menu_new_tab: "新建标签页",
    menu_open_file: "打开文件...",
    menu_save: "保存",
    menu_save_as: "另存为...",
    menu_close_tab: "关闭标签页",
    menu_settings: "设置...",
    menu_quit: "退出",

    menu_edit: "编辑",
    menu_undo: "撤销",
    menu_redo: "重做",
    menu_cut: "剪切",
    menu_copy: "复制",
    menu_paste: "粘贴",
    menu_find: "查找 (Ctrl+F)",
    menu_find_replace: "替换 (Ctrl+H)",
    menu_jump_to_line: "跳转到行...",
    menu_format_doc: "格式化代码 / 文档 (Shift+Alt+F)",
    menu_format_json: "JSON 格式化（美化）",
    menu_minify_json: "JSON 压缩",
    menu_trim_whitespace: "清除行尾空白",

    menu_view: "视图",
    menu_command_palette: "命令面板...",
    menu_toggle_md_preview: "切换 Markdown 实时预览",
    menu_toggle_csv_view: "切换 CSV 表格 / 文本视图",
    menu_toggle_log_tail: "切换日志实时追踪 (Tail)",
    menu_toggle_soft_wrap: "切换自动换行",
    menu_toggle_theme_mode: "切换深色 / 浅色外观 (Ctrl+Shift+T)",
    menu_select_theme: "选择外观主题...",
    menu_switch_ui_language: "切换界面语言 (中文 / English)",

    menu_ai: "AI",
    menu_ai_inline: "行内 AI 编辑 (Ctrl+K)",
    menu_ai_panel: "开关 AI 助手侧边栏 (Ctrl+L)",
    menu_ai_settings: "AI 模型与接口设置...",

    // Tab bar & Unified Titlebar
    tb_menu_tooltip: "主菜单",
    tb_new_tooltip: "新建标签页 (Ctrl+N)",
    tb_open_tooltip: "打开文件 (Ctrl+O)",
    tb_save_tooltip: "保存文件 (Ctrl+S)",
    tb_ai_edit_label: "AI 编辑",
    tb_ai_edit_tooltip: "行内 AI 编辑 (Ctrl+K)",
    tb_ai_chat_label: "AI 助手",
    tb_ai_chat_tooltip: "开关 AI 助手侧边栏 (Ctrl+L)",
    tb_cmd_tooltip: "命令面板 (Ctrl+Shift+P)",
    tb_theme_to_light: "切换到浅色模式 (Ctrl+Shift+T)",
    tb_theme_to_dark: "切换到深色模式 (Ctrl+Shift+T)",
    tb_settings_tooltip: "设置 (Ctrl+,)",
    win_minimize: "最小化",
    win_maximize: "最大化",
    win_restore: "还原",
    win_close: "关闭窗口",

    // Editor Right-Click Context Menu
    ctx_ai_inline: "✦ AI 编辑侧边栏 (Ctrl+K)",
    ctx_ai_panel: "✦ AI 编辑侧边栏 (Ctrl+K)",
    ctx_select_all: "全选",
    ctx_format_doc: "格式化文档 (Shift+Alt+F)",
    ctx_reveal_in_fm: "在文件管理器中显示",

    // AI Panel Starter Prompts & Redesigned Sidebar
    ai_mode_edit: "编辑",
    ai_mode_chat: "对话",
    ai_panel_subtitle: "极速编辑，让每一行文字拥有智能。",
    ai_composer_hint: "Enter 发送 · Shift+Enter 换行",
    ai_composer_edit_placeholder: "描述你想如何修改当前选区或文件...",
    ai_diff_badge: "修改差异",
    ai_starter_1_title: "总结当前文档要点",
    ai_starter_1_desc: "快速提炼核心结构、关键逻辑与待办事项",
    ai_starter_1_prompt: "请简明扼要地总结当前文档的核心内容和结构要点。",
    ai_starter_2_title: "检查问题与优化建议",
    ai_starter_2_desc: "发现潜在 Bug、边界漏洞与可读性改进空间",
    ai_starter_2_prompt: "请审阅当前内容/代码，指出潜在错误、边界问题或可优化之处。",
    ai_starter_3_title: "润色与精简表达",
    ai_starter_3_desc: "直接生成改进版本并展示 Diff 对比，一键应用",
    ai_starter_3_prompt: "请帮我优化当前文档的表达，使其更加清晰、专业、简洁。",

    // Status bar
    sb_preview_on: "预览: 开",
    sb_preview_off: "预览: 关",
    sb_csv_table: "CSV: 表格",
    sb_csv_text: "CSV: 文本",
    sb_tail_live: "追踪: 实时",
    sb_tail_off: "追踪: 关",
    sb_large_file: "大文件模式",
    sb_read_only: "只读",
    sb_ln: "行",
    sb_col: "列",
    sb_sel: "已选",

    // Search bar
    search_tab_find: "搜索",
    search_tab_replace: "替换",
    search_no_results: "无匹配",
    search_readonly_hint: "当前文件为只读模式，无法替换",
    search_placeholder: "输入要查找的内容...",
    replace_placeholder: "替换为...",
    search_match_case: "区分大小写",
    search_whole_word: "全词匹配",
    search_regex: "使用正则表达式",
    search_prev: "上一个匹配",
    search_next: "下一个匹配",
    search_replace: "替换",
    search_replace_all: "全部替换",

    // Jump to line dialog
    jump_title: "跳转到行",
    jump_placeholder: "输入行号（例如 42）",

    // AI Config & Providers
    ai_unconfigured: "AI: 未配置",
    ai_no_key_suffix: "未设密钥",
    provider_openai_compat: "OpenAI 兼容接口",
    provider_anthropic: "Anthropic Claude",
    provider_ollama: "Ollama（本地）",
    err_missing_openai_key: "尚未配置 API 密钥。请在设置中填写，或配置环境变量 SCRIBOLT_AI_API_KEY / OPENAI_API_KEY。",
    err_missing_anthropic_key: "尚未配置 Anthropic API 密钥。请在设置中填写，或配置环境变量 ANTHROPIC_API_KEY。",
    err_missing_gemini_key: "尚未配置 Gemini API 密钥。请在设置中填写，或配置环境变量 GEMINI_API_KEY / GOOGLE_API_KEY。",

    // AI Quick Actions
    qa_polish: "润色",
    qa_fix: "修复",
    qa_translate: "中英互译",
    qa_explain: "加注释",
    qa_format: "整理格式",
    qa_continue: "续写",

    // Inline AI Bar
    ai_inline_title: "✦ AI 行内编辑",
    ai_inline_placeholder: "描述希望 AI 如何编辑当前选区或文件...（按 Enter 生成）",
    ai_inline_no_tab: "无活动标签页",
    ai_inline_scope_selection: "选区",
    ai_inline_scope_lines: "行",
    ai_inline_scope_full_file: "整篇文档",
    ai_inline_quick: "快捷指令:",
    ai_inline_generate: "生成",
    ai_inline_streaming: "正在流式生成修改...",
    ai_inline_diff_title: "修改差异预览 (Diff)",
    ai_inline_insert_below: "下方插入",
    ai_inline_discard: "放弃",
    ai_inline_accept: "接受并应用",
    ai_error_prefix: "错误",

    // AI Panel
    ai_panel_placeholder: "向闪墨 AI 提问关于当前文件的问题...",
    ai_panel_welcome_title: "闪墨 · AI 原生文本编辑器",
    ai_panel_welcome_1: "• 直接针对当前打开的文件或选区提问、重构或排错。",
    ai_panel_welcome_2: "• 按 Ctrl+K 呼出 AI 侧边栏，实时查看 Diff 预览并一键应用。",
    ai_panel_welcome_3: "• 原生支持 DeepSeek、OpenAI、通义千问、Claude 及本地 Ollama。",
    ai_panel_you: "你",
    ai_panel_assistant: "✦ 闪墨 AI",
    ai_panel_thinking: "思考中...",
    ai_panel_context: "上下文",
    ai_panel_attached: "已附带",
    ai_panel_detached: "未附带",
    ai_panel_insert: "插入",
    ai_panel_apply: "应用到编辑器",
    ai_panel_active_file: "当前文件",
    ai_ctx_selection: "选区",
    ai_ctx_bytes: "字节",

    // Command Palette
    pal_placeholder_commands: "输入命令关键词搜索...",
    pal_placeholder_languages: "搜索语言模式...",
    pal_placeholder_themes: "搜索主题...",
    pal_group_ai: "AI 助手",
    pal_group_file: "文件",
    pal_group_edit: "编辑与格式化",
    pal_group_view: "视图与外观",
    pal_group_select_language: "选择语言模式",
    pal_group_select_theme: "选择主题",
    pal_cmd_ai_inline: "AI: 行内编辑选区 / 当前文档",
    pal_cmd_ai_panel: "AI: 开关 AI 助手侧边栏",
    pal_cmd_ai_config: "AI: 配置模型与接口...",
    pal_cmd_new_tab: "文件: 新建标签页",
    pal_cmd_open_file: "文件: 打开文件...",
    pal_cmd_save: "文件: 保存",
    pal_cmd_save_as: "文件: 另存为...",
    pal_cmd_close_tab: "文件: 关闭当前标签页",
    pal_cmd_find_replace: "编辑: 查找与替换",
    pal_cmd_jump_line: "编辑: 跳转到行...",
    pal_cmd_format_doc: "格式化: 格式化当前代码 / 文档",
    pal_cmd_format_json: "格式化: 美化 JSON",
    pal_cmd_minify_json: "格式化: 压缩 JSON",
    pal_cmd_trim_ws: "格式化: 清除行尾空白",
    pal_cmd_change_lang: "视图: 切换语法高亮语言...",
    pal_cmd_select_theme: "视图: 切换外观主题...",
    pal_cmd_toggle_theme_mode: "外观: 切换深色 / 浅色模式",
    pal_cmd_toggle_md: "视图: 开关 Markdown 实时预览",
    pal_cmd_toggle_csv: "视图: 切换 CSV 表格 / 文本模式",
    pal_cmd_toggle_tail: "视图: 开关日志实时追踪 (Tail)",
    pal_cmd_toggle_wrap: "视图: 开关自动换行",
    pal_cmd_switch_ui_lang: "外观: 切换界面语言 (简体中文 / English)",

    // Settings Dialog
    settings_title: "闪墨 设置",
    settings_general_section: "通用与外观",
    settings_ui_language: "界面语言 (Language)",
    settings_appearance: "外观模式",
    settings_dark_mode: "深色",
    settings_light_mode: "浅色",
    settings_theme_preset: "配色主题（点击即时预览）",
    theme_tag_dark: "深色",
    theme_tag_light: "浅色",
    notif_theme_switched: "外观主题已切换为",
    settings_ai_section: "AI 模型配置",
    settings_presets: "快捷预设:",
    settings_protocol: "接口协议",
    settings_base_url: "接口地址 (Base URL)",
    settings_model: "模型名称 (Model)",
    settings_api_key_ollama: "API 密钥（本地 Ollama 可留空）",
    settings_api_key_cloud: "API 密钥（留空则自动读取 SCRIBOLT_AI_API_KEY / OPENAI_API_KEY）",
    settings_api_key_placeholder: "sk-...（留空将读取环境变量）",
    settings_editor_section: "编辑器",
    settings_font_size: "字体大小 (px)",
    settings_tab_size: "缩进宽度 (Tab Size)",
    settings_save_btn: "保存设置",

    // Notifications
    notif_large_file_mode: "已启用大文件极速模式（已自动关闭语法高亮以保证流畅）。",
    notif_lossy_decode: "部分字节无法无损解码，已使用 UTF-8 占位符替换。",
    notif_open_failed: "无法打开文件",
    notif_readonly_save: "当前标签页为只读模式，请使用“另存为”保存副本。",
    notif_saved: "文件已保存。",
    notif_saved_utf8_fallback: "已保存（已自动切换为 UTF-8 编码以完整保留所有字符）。",
    notif_save_failed: "保存失败",
    notif_log_tail_needs_file: "日志实时追踪仅支持已保存到本地磁盘的文件。",
    notif_transform_applied: "已应用",
    notif_transform_failed: "执行失败",
    notif_settings_saved: "设置已保存。",
    notif_ai_readonly: "当前标签页为只读模式，无法应用 AI 修改。",
    notif_ai_applied: "AI 修改已应用（按 Ctrl+Z 可一键撤销）。",
    notif_ui_lang_switched: "界面语言已切换为",

    // Rich Document Viewer (Images / Excel / Word / PDF / PPTX)
    rich_open_external: "系统打开",
    rich_copy_text: "复制内容",
    rich_copied_notif: "已复制文档内容到剪贴板。",
    rich_zoom_fit: "自适应",
    rich_rows: "行",
    rich_cols: "列",
    rich_sheets: "个工作表",
};

pub static EN_US: Strings = Strings {
    // Brand identity
    app_name: "Scribolt",
    app_full_title: "Scribolt · Intelligent Text Editor",
    app_tagline: "Fast editing, bringing intelligence to every line.",
    ai_brand_name: "Scribolt AI",
    menu_about: "About Scribolt...",
    about_title: "About Scribolt",
    pal_cmd_about: "About: Scribolt...",
    menu_check_updates: "Check for Updates...",
    pal_cmd_check_updates: "Updates: Check GitHub for Updates...",
    about_check_updates: "Check for Updates",
    about_github_repo: "GitHub Repo",

    // Updates
    update_dialog_title: "Update Available",
    update_checking: "Checking GitHub for updates...",
    update_up_to_date: "You're already on the latest version",
    update_no_releases: "No GitHub releases have been published yet.",
    update_check_failed: "Update check failed",
    update_release_notes: "Release Notes",
    update_download_install: "Download & Update",
    update_downloading: "Downloading update installer in background...",
    update_ready_title: "Close & Install Update",
    update_ready_desc: "The update package is ready. Confirm to save your session, close Scribolt, silently upgrade using your previous install settings, and relaunch automatically.",
    update_close_and_install: "Close & Update Now",
    update_launched: "Installing update silently...",
    update_download_failed: "Failed to download update",
    update_launch_failed: "Failed to launch updater",
    update_open_release_page: "View on GitHub",
    update_later: "Later",

    // Common
    untitled: "Untitled",
    cancel: "Cancel",
    save: "Save",
    open: "Open",
    copy: "Copy",
    settings: "Settings",
    config: "Config",
    clear: "Clear",
    stop: "Stop",
    send: "Send",
    go: "Go",
    none: "None",

    // Menus
    menu_file: "File",
    menu_new_tab: "New Tab",
    menu_open_file: "Open File...",
    menu_save: "Save",
    menu_save_as: "Save As...",
    menu_close_tab: "Close Tab",
    menu_settings: "Settings...",
    menu_quit: "Quit",

    menu_edit: "Edit",
    menu_undo: "Undo",
    menu_redo: "Redo",
    menu_cut: "Cut",
    menu_copy: "Copy",
    menu_paste: "Paste",
    menu_find: "Find (Ctrl+F)",
    menu_find_replace: "Replace (Ctrl+H)",
    menu_jump_to_line: "Jump to Line...",
    menu_format_doc: "Format Document (Shift+Alt+F)",
    menu_format_json: "Format JSON (Pretty)",
    menu_minify_json: "Minify JSON",
    menu_trim_whitespace: "Trim Trailing Whitespace",

    menu_view: "View",
    menu_command_palette: "Command Palette...",
    menu_toggle_md_preview: "Toggle Markdown Preview",
    menu_toggle_csv_view: "Toggle CSV Table View",
    menu_toggle_log_tail: "Toggle Log Tail Mode",
    menu_toggle_soft_wrap: "Toggle Soft Wrap",
    menu_toggle_theme_mode: "Toggle Dark / Light Appearance (Ctrl+Shift+T)",
    menu_select_theme: "Select Theme...",
    menu_switch_ui_language: "Switch UI Language (中文 / English)",

    menu_ai: "AI",
    menu_ai_inline: "Inline AI Edit (Ctrl+K)",
    menu_ai_panel: "Toggle AI Assistant Panel (Ctrl+L)",
    menu_ai_settings: "AI Provider Settings...",

    // Tab bar & Unified Titlebar
    tb_menu_tooltip: "Menu",
    tb_new_tooltip: "New Tab (Ctrl+N)",
    tb_open_tooltip: "Open File (Ctrl+O)",
    tb_save_tooltip: "Save File (Ctrl+S)",
    tb_ai_edit_label: "AI Edit",
    tb_ai_edit_tooltip: "Inline AI Edit (Ctrl+K)",
    tb_ai_chat_label: "AI Chat",
    tb_ai_chat_tooltip: "Toggle AI Assistant Panel (Ctrl+L)",
    tb_cmd_tooltip: "Command Palette (Ctrl+Shift+P)",
    tb_theme_to_light: "Switch to Light Mode (Ctrl+Shift+T)",
    tb_theme_to_dark: "Switch to Dark Mode (Ctrl+Shift+T)",
    tb_settings_tooltip: "Settings (Ctrl+,)",
    win_minimize: "Minimize",
    win_maximize: "Maximize",
    win_restore: "Restore",
    win_close: "Close Window",

    // Editor Right-Click Context Menu
    ctx_ai_inline: "✦ AI Edit Sidebar (Ctrl+K)",
    ctx_ai_panel: "✦ AI Edit Sidebar (Ctrl+K)",
    ctx_select_all: "Select All",
    ctx_format_doc: "Format Document (Shift+Alt+F)",
    ctx_reveal_in_fm: "Reveal in File Manager",

    // AI Panel Starter Prompts & Redesigned Sidebar
    ai_mode_edit: "Edit",
    ai_mode_chat: "Chat",
    ai_panel_subtitle: "Fast editing, bringing intelligence to every line.",
    ai_composer_hint: "Enter to send · Shift+Enter newline",
    ai_composer_edit_placeholder: "Describe how to edit this selection or file...",
    ai_diff_badge: "Diff Preview",
    ai_starter_1_title: "Summarize this document",
    ai_starter_1_desc: "Extract key structure, takeaways, and open items",
    ai_starter_1_prompt: "Summarize the key points and structure of the current document concisely.",
    ai_starter_2_title: "Review & suggest fixes",
    ai_starter_2_desc: "Spot bugs, edge cases, and clean refactorings",
    ai_starter_2_prompt: "Review this file/code for bugs, edge cases, and concrete improvements.",
    ai_starter_3_title: "Polish & clarify wording",
    ai_starter_3_desc: "Generate a cleaner rewrite with one-click diff apply",
    ai_starter_3_prompt: "Polish and tighten the writing for clarity, tone, and readability.",

    // Status bar
    sb_preview_on: "Preview: ON",
    sb_preview_off: "Preview: OFF",
    sb_csv_table: "CSV: Table",
    sb_csv_text: "CSV: Text",
    sb_tail_live: "Tail: LIVE",
    sb_tail_off: "Tail: OFF",
    sb_large_file: "Large File Mode",
    sb_read_only: "Read-Only",
    sb_ln: "Ln",
    sb_col: "Col",
    sb_sel: "sel",

    // Search bar
    search_tab_find: "Find",
    search_tab_replace: "Replace",
    search_no_results: "No results",
    search_readonly_hint: "Read-only buffer cannot be replaced",
    search_placeholder: "Find...",
    replace_placeholder: "Replace with...",
    search_match_case: "Match Case",
    search_whole_word: "Whole Word",
    search_regex: "Use Regex",
    search_prev: "Previous Match",
    search_next: "Next Match",
    search_replace: "Replace",
    search_replace_all: "All",

    // Jump to line dialog
    jump_title: "Jump to Line",
    jump_placeholder: "Line number (e.g. 42)",

    // AI Config & Providers
    ai_unconfigured: "AI: Unconfigured",
    ai_no_key_suffix: "No Key",
    provider_openai_compat: "OpenAI Compatible",
    provider_anthropic: "Anthropic Claude",
    provider_ollama: "Ollama (Local)",
    err_missing_openai_key: "API Key is not set. Configure it in AI Settings (or set SCRIBOLT_AI_API_KEY / OPENAI_API_KEY).",
    err_missing_anthropic_key: "Anthropic API Key is not set. Configure it in AI Settings (or set ANTHROPIC_API_KEY).",
    err_missing_gemini_key: "Gemini API Key is not set. Configure it in AI Settings (or set GEMINI_API_KEY / GOOGLE_API_KEY).",

    // AI Quick Actions
    qa_polish: "Polish",
    qa_fix: "Fix",
    qa_translate: "Translate CN/EN",
    qa_explain: "Explain",
    qa_format: "Format",
    qa_continue: "Continue",

    // Inline AI Bar
    ai_inline_title: "✦ AI Inline Edit",
    ai_inline_placeholder: "Describe how AI should edit this selection or file... (Enter to run)",
    ai_inline_no_tab: "No Active Tab",
    ai_inline_scope_selection: "Selection",
    ai_inline_scope_lines: "lines",
    ai_inline_scope_full_file: "Full File",
    ai_inline_quick: "Quick:",
    ai_inline_generate: "Generate",
    ai_inline_streaming: "Streaming proposed edit...",
    ai_inline_diff_title: "Proposed Diff Preview",
    ai_inline_insert_below: "Insert Below",
    ai_inline_discard: "Discard",
    ai_inline_accept: "Accept & Apply",
    ai_error_prefix: "Error",

    // AI Panel
    ai_panel_placeholder: "Ask Scribolt AI anything about this file...",
    ai_panel_welcome_title: "Scribolt · Intelligent Text Editor",
    ai_panel_welcome_1: "• Ask questions about the active file or selected snippet.",
    ai_panel_welcome_2: "• Press Ctrl+K for fast Inline AI Edit with diff preview.",
    ai_panel_welcome_3: "• Supports OpenAI, DeepSeek, Qwen, Claude, and local Ollama.",
    ai_panel_you: "You",
    ai_panel_assistant: "✦ Scribolt AI",
    ai_panel_thinking: "Thinking...",
    ai_panel_context: "Context",
    ai_panel_attached: "Attached",
    ai_panel_detached: "Detached",
    ai_panel_insert: "Insert",
    ai_panel_apply: "Apply to Editor",
    ai_panel_active_file: "Active File",
    ai_ctx_selection: "selection",
    ai_ctx_bytes: "bytes",

    // Command Palette
    pal_placeholder_commands: "Type a command...",
    pal_placeholder_languages: "Filter languages...",
    pal_placeholder_themes: "Filter themes...",
    pal_group_ai: "AI Assistant",
    pal_group_file: "File",
    pal_group_edit: "Edit & Format",
    pal_group_view: "View & Appearance",
    pal_group_select_language: "Select Language Mode",
    pal_group_select_theme: "Select Theme",
    pal_cmd_ai_inline: "AI: Inline Edit Selection / File",
    pal_cmd_ai_panel: "AI: Toggle Assistant Side Panel",
    pal_cmd_ai_config: "AI: Configure Provider & Model...",
    pal_cmd_new_tab: "File: New Tab",
    pal_cmd_open_file: "File: Open File...",
    pal_cmd_save: "File: Save",
    pal_cmd_save_as: "File: Save As...",
    pal_cmd_close_tab: "File: Close Tab",
    pal_cmd_find_replace: "Edit: Find & Replace",
    pal_cmd_jump_line: "Edit: Jump to Line...",
    pal_cmd_format_doc: "Format: Format Active Code / Document",
    pal_cmd_format_json: "Format: Pretty-Print JSON",
    pal_cmd_minify_json: "Format: Minify JSON",
    pal_cmd_trim_ws: "Format: Trim Trailing Whitespace",
    pal_cmd_change_lang: "View: Change Language Mode...",
    pal_cmd_select_theme: "View: Select Theme...",
    pal_cmd_toggle_theme_mode: "Appearance: Toggle Dark / Light Mode",
    pal_cmd_toggle_md: "View: Toggle Markdown Live Preview",
    pal_cmd_toggle_csv: "View: Toggle CSV Table / Raw Text",
    pal_cmd_toggle_tail: "View: Toggle Log Live Tail",
    pal_cmd_toggle_wrap: "View: Toggle Soft Wrap",
    pal_cmd_switch_ui_lang: "Appearance: Switch UI Language (简体中文 / English)",

    // Settings Dialog
    settings_title: "Scribolt Settings",
    settings_general_section: "General & Appearance",
    settings_ui_language: "UI Language",
    settings_appearance: "Appearance Mode",
    settings_dark_mode: "Dark",
    settings_light_mode: "Light",
    settings_theme_preset: "Color Theme (live preview)",
    theme_tag_dark: "Dark",
    theme_tag_light: "Light",
    notif_theme_switched: "Theme switched to",
    settings_ai_section: "AI Provider Configuration",
    settings_presets: "Presets:",
    settings_protocol: "API Protocol",
    settings_base_url: "Base URL",
    settings_model: "Model",
    settings_api_key_ollama: "API Key (optional for Ollama)",
    settings_api_key_cloud: "API Key (or env SCRIBOLT_AI_API_KEY / OPENAI_API_KEY)",
    settings_api_key_placeholder: "sk-... (leave empty to use ENV var)",
    settings_editor_section: "Editor",
    settings_font_size: "Font Size (px)",
    settings_tab_size: "Tab Size",
    settings_save_btn: "Save Settings",

    // Notifications
    notif_large_file_mode: "Opened in Large-File Fast Mode (syntax highlighting disabled for speed).",
    notif_lossy_decode: "Some bytes could not be decoded cleanly and were replaced with UTF-8 placeholders.",
    notif_open_failed: "Could not open file",
    notif_readonly_save: "Tab is read-only. Use Save As to write a copy.",
    notif_saved: "File saved.",
    notif_saved_utf8_fallback: "Saved (switched encoding to UTF-8 to preserve all characters).",
    notif_save_failed: "Save failed",
    notif_log_tail_needs_file: "Log Tail requires a saved local file.",
    notif_transform_applied: "applied.",
    notif_transform_failed: "failed",
    notif_settings_saved: "Settings saved.",
    notif_ai_readonly: "Active tab is read-only; cannot apply AI edit.",
    notif_ai_applied: "AI edit applied (press Ctrl+Z to undo).",
    notif_ui_lang_switched: "UI language switched to",

    // Rich Document Viewer (Images / Excel / Word / PDF / PPTX)
    rich_open_external: "Open Externally",
    rich_copy_text: "Copy Content",
    rich_copied_notif: "Document content copied to clipboard.",
    rich_zoom_fit: "Fit",
    rich_rows: "rows",
    rich_cols: "cols",
    rich_sheets: "sheets",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_simplified_chinese() {
        assert_eq!(Locale::default(), Locale::ZhCn);
        assert_eq!(strings_for(Locale::ZhCn).menu_file, "文件");
        assert_eq!(strings_for(Locale::EnUs).menu_file, "File");
    }

    #[test]
    fn serde_roundtrip_locale() {
        let zh = serde_json::to_string(&Locale::ZhCn).unwrap();
        assert_eq!(zh, "\"zh-CN\"");
        let parsed: Locale = serde_json::from_str(&zh).unwrap();
        assert_eq!(parsed, Locale::ZhCn);

        let en = serde_json::to_string(&Locale::EnUs).unwrap();
        assert_eq!(en, "\"en-US\"");
        let parsed_en: Locale = serde_json::from_str(&en).unwrap();
        assert_eq!(parsed_en, Locale::EnUs);
    }
}
