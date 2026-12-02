//! Language definitions, automatic detection (filename + shebang/content), and
//! mapping to `gpui-kit`'s tree-sitter highlighter registry.

use gpui_kit::component::highlighter::Language;
use std::path::Path;

/// All languages supported out-of-the-box by Scribolt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupportedLanguage {
    Astro,
    Bash,
    C,
    CMake,
    Cpp,
    CSharp,
    Css,
    Csv,
    Diff,
    Ejs,
    Elixir,
    Erb,
    Go,
    GraphQl,
    Html,
    Ini,
    Java,
    JavaScript,
    JsDoc,
    Json,
    Kotlin,
    Log,
    Lua,
    Make,
    Markdown,
    Php,
    Plain,
    Proto,
    Python,
    React,
    Ruby,
    Rust,
    Scala,
    Sql,
    Svelte,
    Svg,
    Swift,
    Toml,
    TypeScript,
    Xml,
    Yaml,
    Zig,
}

impl SupportedLanguage {
    /// All supported languages in alphabetical display order.
    pub const ALL: &'static [SupportedLanguage] = &[
        Self::Astro,
        Self::Bash,
        Self::C,
        Self::CMake,
        Self::Cpp,
        Self::CSharp,
        Self::Css,
        Self::Csv,
        Self::Diff,
        Self::Ejs,
        Self::Elixir,
        Self::Erb,
        Self::Go,
        Self::GraphQl,
        Self::Html,
        Self::Ini,
        Self::Java,
        Self::JavaScript,
        Self::JsDoc,
        Self::Json,
        Self::Kotlin,
        Self::Log,
        Self::Lua,
        Self::Make,
        Self::Markdown,
        Self::Php,
        Self::Plain,
        Self::Proto,
        Self::Python,
        Self::React,
        Self::Ruby,
        Self::Rust,
        Self::Scala,
        Self::Sql,
        Self::Svelte,
        Self::Svg,
        Self::Swift,
        Self::Toml,
        Self::TypeScript,
        Self::Xml,
        Self::Yaml,
        Self::Zig,
    ];

    /// Human-readable display name shown in the status bar and language picker.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Astro => "Astro",
            Self::Bash => "Bash / Shell",
            Self::C => "C",
            Self::CMake => "CMake",
            Self::Cpp => "C++",
            Self::CSharp => "C#",
            Self::Css => "CSS",
            Self::Csv => "CSV",
            Self::Diff => "Diff",
            Self::Ejs => "EJS",
            Self::Elixir => "Elixir",
            Self::Erb => "ERB",
            Self::Go => "Go",
            Self::GraphQl => "GraphQL",
            Self::Html => "HTML",
            Self::Ini => "INI / Config",
            Self::Java => "Java",
            Self::JavaScript => "JavaScript",
            Self::JsDoc => "JSDoc",
            Self::Json => "JSON",
            Self::Kotlin => "Kotlin",
            Self::Log => "Log",
            Self::Lua => "Lua",
            Self::Make => "Makefile",
            Self::Markdown => "Markdown",
            Self::Php => "PHP",
            Self::Plain => "Plain Text",
            Self::Proto => "Protobuf",
            Self::Python => "Python",
            Self::React => "TSX / React",
            Self::Ruby => "Ruby",
            Self::Rust => "Rust",
            Self::Scala => "Scala",
            Self::Sql => "SQL",
            Self::Svelte => "Svelte",
            Self::Svg => "SVG",
            Self::Swift => "Swift",
            Self::Toml => "TOML",
            Self::TypeScript => "TypeScript",
            Self::Xml => "XML",
            Self::Yaml => "YAML",
            Self::Zig => "Zig",
        }
    }

    /// Registry identifier passed to `EditorState::language(...)` / `set_highlighter(...)`.
    #[must_use]
    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::Astro => "astro",
            Self::Bash => "bash",
            Self::C => "c",
            Self::CMake => "cmake",
            Self::Cpp => "cpp",
            Self::CSharp => "csharp",
            Self::Css => "css",
            Self::Diff => "diff",
            Self::Ejs => "ejs",
            Self::Elixir => "elixir",
            Self::Erb => "erb",
            Self::Go => "go",
            Self::GraphQl => "graphql",
            Self::Html | Self::Svg | Self::Xml => "html",
            Self::Java => "java",
            Self::JavaScript => "javascript",
            Self::JsDoc => "jsdoc",
            Self::Json => "json",
            Self::Kotlin => "kotlin",
            Self::Lua => "lua",
            Self::Make => "make",
            Self::Markdown => "markdown",
            Self::Php => "php",
            Self::Proto => "proto",
            Self::Python => "python",
            Self::React => "tsx",
            Self::Ruby => "ruby",
            Self::Rust => "rust",
            Self::Scala => "scala",
            Self::Sql => "sql",
            Self::Svelte => "svelte",
            Self::Swift => "swift",
            Self::Toml | Self::Ini => "toml",
            Self::TypeScript => "typescript",
            Self::Yaml => "yaml",
            Self::Zig => "zig",
            Self::Csv | Self::Log | Self::Plain => "plain",
        }
    }

    /// Map to `gpui-kit`'s native `Language` enum.
    #[must_use]
    pub const fn to_gpui_language(self) -> Language {
        match self {
            Self::Astro => Language::Astro,
            Self::Bash => Language::Bash,
            Self::C => Language::C,
            Self::CMake => Language::CMake,
            Self::Cpp => Language::Cpp,
            Self::CSharp => Language::CSharp,
            Self::Css => Language::Css,
            Self::Diff => Language::Diff,
            Self::Ejs => Language::Ejs,
            Self::Elixir => Language::Elixir,
            Self::Erb => Language::Erb,
            Self::Go => Language::Go,
            Self::GraphQl => Language::GraphQL,
            Self::Html | Self::Svg | Self::Xml => Language::Html,
            Self::Java => Language::Java,
            Self::JavaScript => Language::JavaScript,
            Self::JsDoc => Language::JsDoc,
            Self::Json => Language::Json,
            Self::Kotlin => Language::Kotlin,
            Self::Lua => Language::Lua,
            Self::Make => Language::Make,
            Self::Markdown => Language::Markdown,
            Self::Php => Language::Php,
            Self::Proto => Language::Proto,
            Self::Python => Language::Python,
            Self::React => Language::Tsx,
            Self::Ruby => Language::Ruby,
            Self::Rust => Language::Rust,
            Self::Scala => Language::Scala,
            Self::Sql => Language::Sql,
            Self::Svelte => Language::Svelte,
            Self::Swift => Language::Swift,
            Self::Toml | Self::Ini => Language::Toml,
            Self::TypeScript => Language::TypeScript,
            Self::Yaml => Language::Yaml,
            Self::Zig => Language::Zig,
            Self::Csv | Self::Log | Self::Plain => Language::Plain,
        }
    }

    /// Suggested default file extension when saving an untitled buffer.
    #[must_use]
    pub const fn default_extension(self) -> &'static str {
        match self {
            Self::Astro => "astro",
            Self::Bash => "sh",
            Self::C => "c",
            Self::CMake => "cmake",
            Self::Cpp => "cpp",
            Self::CSharp => "cs",
            Self::Css => "css",
            Self::Csv => "csv",
            Self::Diff => "diff",
            Self::Ejs => "ejs",
            Self::Elixir => "ex",
            Self::Erb => "erb",
            Self::Go => "go",
            Self::GraphQl => "graphql",
            Self::Html => "html",
            Self::Ini => "ini",
            Self::Java => "java",
            Self::JavaScript => "js",
            Self::JsDoc => "js",
            Self::Json => "json",
            Self::Kotlin => "kt",
            Self::Log => "log",
            Self::Lua => "lua",
            Self::Make => "mk",
            Self::Markdown => "md",
            Self::Php => "php",
            Self::Plain => "txt",
            Self::Proto => "proto",
            Self::Python => "py",
            Self::React => "tsx",
            Self::Ruby => "rb",
            Self::Rust => "rs",
            Self::Scala => "scala",
            Self::Sql => "sql",
            Self::Svelte => "svelte",
            Self::Svg => "svg",
            Self::Swift => "swift",
            Self::Toml => "toml",
            Self::TypeScript => "ts",
            Self::Xml => "xml",
            Self::Yaml => "yaml",
            Self::Zig => "zig",
        }
    }
}

/// Detect language from a file path or filename alone.
#[must_use]
pub fn detect_from_filename(path_or_name: &str) -> SupportedLanguage {
    let path = Path::new(path_or_name);
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path_or_name);
    let lower_name = file_name.to_ascii_lowercase();

    match lower_name.as_str() {
        "makefile" | "gnumakefile" => return SupportedLanguage::Make,
        "cmakelists.txt" => return SupportedLanguage::CMake,
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" => return SupportedLanguage::Bash,
        ".env" | ".gitignore" | ".gitattributes" | ".editorconfig" => {
            return SupportedLanguage::Ini;
        }
        "cargo.lock" => return SupportedLanguage::Toml,
        _ => {}
    }

    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return SupportedLanguage::Plain;
    };

    match ext.to_ascii_lowercase().as_str() {
        "astro" => SupportedLanguage::Astro,
        "sh" | "bash" | "zsh" | "ksh" => SupportedLanguage::Bash,
        "c" | "h" => SupportedLanguage::C,
        "cmake" => SupportedLanguage::CMake,
        "cc" | "cpp" | "cxx" | "hpp" | "hxx" | "hh" => SupportedLanguage::Cpp,
        "cs" => SupportedLanguage::CSharp,
        "css" | "scss" | "less" => SupportedLanguage::Css,
        "csv" | "tsv" => SupportedLanguage::Csv,
        "diff" | "patch" => SupportedLanguage::Diff,
        "ejs" => SupportedLanguage::Ejs,
        "ex" | "exs" => SupportedLanguage::Elixir,
        "erb" => SupportedLanguage::Erb,
        "go" => SupportedLanguage::Go,
        "graphql" | "gql" => SupportedLanguage::GraphQl,
        "html" | "htm" => SupportedLanguage::Html,
        "ini" | "cfg" | "conf" | "config" | "env" | "properties" => SupportedLanguage::Ini,
        "java" => SupportedLanguage::Java,
        "js" | "mjs" | "cjs" => SupportedLanguage::JavaScript,
        "json" | "jsonc" | "jsonl" => SupportedLanguage::Json,
        "kt" | "kts" => SupportedLanguage::Kotlin,
        "log" => SupportedLanguage::Log,
        "lua" => SupportedLanguage::Lua,
        "mk" => SupportedLanguage::Make,
        "md" | "markdown" | "mdown" | "mkd" | "mdx" => SupportedLanguage::Markdown,
        "php" => SupportedLanguage::Php,
        "proto" => SupportedLanguage::Proto,
        "py" | "pyi" | "pyw" => SupportedLanguage::Python,
        "jsx" | "tsx" => SupportedLanguage::React,
        "rb" | "rake" | "gemspec" => SupportedLanguage::Ruby,
        "rs" => SupportedLanguage::Rust,
        "scala" | "sc" => SupportedLanguage::Scala,
        "sql" => SupportedLanguage::Sql,
        "svelte" => SupportedLanguage::Svelte,
        "svg" => SupportedLanguage::Svg,
        "swift" => SupportedLanguage::Swift,
        "toml" => SupportedLanguage::Toml,
        "ts" | "mts" | "cts" => SupportedLanguage::TypeScript,
        "xml" | "plist" | "xhtml" | "csproj" | "pom" => SupportedLanguage::Xml,
        "yaml" | "yml" => SupportedLanguage::Yaml,
        "zig" => SupportedLanguage::Zig,
        _ => SupportedLanguage::Plain,
    }
}

/// Detect language from filename first, then fall back to content/shebang inspection.
#[must_use]
pub fn detect_language(path_or_name: &str, content: &str) -> SupportedLanguage {
    let by_name = detect_from_filename(path_or_name);
    if by_name != SupportedLanguage::Plain {
        return by_name;
    }

    let first_line = content.lines().next().unwrap_or("").trim();
    if let Some(shebang) = first_line.strip_prefix("#!") {
        let lower = shebang.to_ascii_lowercase();
        if lower.contains("python") {
            return SupportedLanguage::Python;
        }
        if lower.contains("bash") || lower.contains("/sh") || lower.contains("zsh") {
            return SupportedLanguage::Bash;
        }
        if lower.contains("node") || lower.contains("deno") || lower.contains("bun") {
            return SupportedLanguage::JavaScript;
        }
        if lower.contains("ruby") {
            return SupportedLanguage::Ruby;
        }
        if lower.contains("lua") {
            return SupportedLanguage::Lua;
        }
        if lower.contains("php") {
            return SupportedLanguage::Php;
        }
    }

    let trimmed = content.trim_start();
    if trimmed.is_empty() {
        return SupportedLanguage::Plain;
    }

    // 1. JSON (strict object or array)
    if (trimmed.starts_with('{') && trimmed.trim_end().ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.trim_end().ends_with(']'))
    {
        if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
            return SupportedLanguage::Json;
        }
    }

    // 2. XML / SVG / HTML / Diff
    let lower_head = trimmed
        .chars()
        .take(256)
        .collect::<String>()
        .to_ascii_lowercase();
    if lower_head.starts_with("<?xml") {
        if lower_head.contains("<svg") {
            return SupportedLanguage::Svg;
        }
        return SupportedLanguage::Xml;
    }
    if lower_head.starts_with("<svg") {
        return SupportedLanguage::Svg;
    }
    if lower_head.starts_with("<!doctype html") || lower_head.starts_with("<html") {
        return SupportedLanguage::Html;
    }
    if trimmed.starts_with("diff --git") || trimmed.starts_with("--- a/") {
        return SupportedLanguage::Diff;
    }

    // 3. Sample first 40 non-empty lines for structured format / language heuristics
    let sample_lines: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(40)
        .collect();
    if sample_lines.is_empty() {
        return SupportedLanguage::Plain;
    }

    // Log files: repeated timestamped / severity lines
    let log_hits = sample_lines
        .iter()
        .filter(|l| {
            let has_level = l.contains(" INFO ")
                || l.contains(" WARN ")
                || l.contains(" ERROR ")
                || l.contains(" DEBUG ")
                || l.contains("[INFO]")
                || l.contains("[WARN]")
                || l.contains("[ERROR]");
            let starts_ts = l.len() >= 19
                && l.as_bytes()[0].is_ascii_digit()
                && l.as_bytes()[4] == b'-'
                && l.as_bytes()[7] == b'-';
            has_level || starts_ts
        })
        .count();
    if log_hits >= 2 && log_hits * 2 >= sample_lines.len().min(6) {
        return SupportedLanguage::Log;
    }

    // SQL statements
    let upper_first = sample_lines[0].to_ascii_uppercase();
    if upper_first.starts_with("SELECT ")
        || upper_first.starts_with("CREATE TABLE")
        || upper_first.starts_with("INSERT INTO")
        || upper_first.starts_with("ALTER TABLE")
        || upper_first.starts_with("WITH ")
    {
        return SupportedLanguage::Sql;
    }

    // Rust / Go / Python / TS/JS signatures
    if sample_lines.iter().any(|l| {
        l.starts_with("fn main(")
            || l.starts_with("pub fn ")
            || l.starts_with("use std::")
            || l.starts_with("#[derive(")
    }) {
        return SupportedLanguage::Rust;
    }
    if sample_lines
        .iter()
        .any(|l| l.starts_with("package main") || l.starts_with("func main("))
    {
        return SupportedLanguage::Go;
    }
    if sample_lines.iter().any(|l| {
        (l.starts_with("def ") && l.ends_with(':'))
            || l.starts_with("from ") && l.contains(" import ")
            || *l == "if __name__ == \"__main__\":"
    }) {
        return SupportedLanguage::Python;
    }
    if sample_lines.iter().any(|l| {
        l.starts_with("export interface ")
            || l.starts_with("interface ") && l.ends_with('{')
            || l.starts_with("export type ")
    }) {
        return SupportedLanguage::TypeScript;
    }

    // Markdown: headings + lists / fences / links
    let md_signals = sample_lines
        .iter()
        .filter(|l| {
            l.starts_with("# ")
                || l.starts_with("## ")
                || l.starts_with("### ")
                || l.starts_with("```")
                || l.starts_with("- [ ] ")
                || l.starts_with("- [x] ")
                || (l.contains("](") && l.contains('['))
        })
        .count();
    if md_signals >= 2 {
        return SupportedLanguage::Markdown;
    }

    // TOML / INI (`[section]` + `key = value`)
    let has_section = sample_lines
        .iter()
        .any(|l| l.starts_with('[') && l.ends_with(']') && l.len() > 2 && !l.contains(' '));
    let kv_eq_hits = sample_lines
        .iter()
        .filter(|l| {
            !l.starts_with('#')
                && !l.starts_with(';')
                && l.split_once('=').is_some_and(|(k, _)| {
                    let kt = k.trim();
                    !kt.is_empty()
                        && kt
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                })
        })
        .count();
    if has_section && kv_eq_hits >= 1 {
        let has_toml_syntax = sample_lines
            .iter()
            .any(|l| l.contains(" = \"") || l.contains(" = [") || l.starts_with("[["));
        return if has_toml_syntax {
            SupportedLanguage::Toml
        } else {
            SupportedLanguage::Ini
        };
    }

    // YAML (`---` or multiple `key: value` lines)
    let yaml_hits = sample_lines
        .iter()
        .filter(|l| {
            !l.starts_with('#')
                && l.split_once(": ").is_some_and(|(k, _)| {
                    let kt = k.trim().trim_start_matches("- ");
                    !kt.is_empty()
                        && kt
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                })
        })
        .count();
    if (sample_lines[0] == "---" && yaml_hits >= 1) || (yaml_hits >= 3 && yaml_hits * 2 >= sample_lines.len()) {
        return SupportedLanguage::Yaml;
    }

    SupportedLanguage::Plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_extensions() {
        assert_eq!(detect_from_filename("main.rs"), SupportedLanguage::Rust);
        assert_eq!(detect_from_filename("app.tsx"), SupportedLanguage::React);
        assert_eq!(detect_from_filename("README.md"), SupportedLanguage::Markdown);
        assert_eq!(detect_from_filename("data.csv"), SupportedLanguage::Csv);
        assert_eq!(detect_from_filename("server.log"), SupportedLanguage::Log);
        assert_eq!(detect_from_filename("Makefile"), SupportedLanguage::Make);
        assert_eq!(detect_from_filename("CMakeLists.txt"), SupportedLanguage::CMake);
    }

    #[test]
    fn detects_shebang_and_json_content() {
        assert_eq!(
            detect_language("script", "#!/usr/bin/env python3\nprint('hi')"),
            SupportedLanguage::Python
        );
        assert_eq!(
            detect_language("Untitled", "{\"hello\": \"world\"}"),
            SupportedLanguage::Json
        );
        assert_eq!(
            detect_language("Untitled", "plain text here"),
            SupportedLanguage::Plain
        );
    }

    #[test]
    fn detects_rich_content_signatures_without_extension() {
        assert_eq!(
            detect_language("notes", "# 标题\n\n- [x] 任务完成\n详见 [文档](https://example.com)"),
            SupportedLanguage::Markdown
        );
        assert_eq!(
            detect_language("query", "SELECT id, name FROM users WHERE active = 1;"),
            SupportedLanguage::Sql
        );
        assert_eq!(
            detect_language("config", "[package]\nname = \"scribolt\"\nversion = \"0.1.0\""),
            SupportedLanguage::Toml
        );
        assert_eq!(
            detect_language("deploy", "name: scribolt\nversion: 0.1.0\nenv: prod\n"),
            SupportedLanguage::Yaml
        );
        assert_eq!(
            detect_language(
                "app",
                "2026-12-02 14:00:01 INFO server started\n2026-12-02 14:00:05 ERROR timeout\n"
            ),
            SupportedLanguage::Log
        );
        assert_eq!(
            detect_language("snippet", "use std::path::Path;\nfn main() {}\n"),
            SupportedLanguage::Rust
        );
    }
}
