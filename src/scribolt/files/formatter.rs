//! Built-in fast, zero-external-binary document formatters for JSON, XML/HTML/SVG,
//! SQL, CSS, brace-delimited code languages, and whitespace-sensitive configs/scripts.
//!
//! Rich/binary documents (DOC/DOCX, XLS/XLSX, PPT/PPTX, PDF, Images) as well as
//! Diff/Log/CSV/plain prose are intentionally excluded from code formatting.

use crate::scribolt::languages::SupportedLanguage;
use serde::Serialize;

/// Return whether the given language (or plain buffer containing valid JSON/XML)
/// supports built-in code/data formatting.
#[must_use]
pub fn can_format_language(lang: SupportedLanguage, sample_text: &str) -> bool {
    match lang {
        SupportedLanguage::Json
        | SupportedLanguage::Xml
        | SupportedLanguage::Svg
        | SupportedLanguage::Html
        | SupportedLanguage::Css
        | SupportedLanguage::Sql
        | SupportedLanguage::Rust
        | SupportedLanguage::JavaScript
        | SupportedLanguage::TypeScript
        | SupportedLanguage::React
        | SupportedLanguage::C
        | SupportedLanguage::Cpp
        | SupportedLanguage::CSharp
        | SupportedLanguage::Java
        | SupportedLanguage::Kotlin
        | SupportedLanguage::Go
        | SupportedLanguage::Swift
        | SupportedLanguage::Zig
        | SupportedLanguage::Scala
        | SupportedLanguage::Php
        | SupportedLanguage::GraphQl
        | SupportedLanguage::Proto
        | SupportedLanguage::Astro
        | SupportedLanguage::Svelte
        | SupportedLanguage::Ejs
        | SupportedLanguage::Erb
        | SupportedLanguage::Python
        | SupportedLanguage::Yaml
        | SupportedLanguage::Toml
        | SupportedLanguage::Ini
        | SupportedLanguage::Bash
        | SupportedLanguage::Lua
        | SupportedLanguage::Ruby
        | SupportedLanguage::Elixir
        | SupportedLanguage::CMake
        | SupportedLanguage::Make
        | SupportedLanguage::Markdown
        | SupportedLanguage::JsDoc => true,
        SupportedLanguage::Plain => {
            let t = sample_text.trim();
            looks_like_json(t) || t.starts_with("<?xml") || t.starts_with('<') && t.ends_with('>')
        }
        // Never auto-format logs, diffs, or CSV tables
        SupportedLanguage::Csv | SupportedLanguage::Diff | SupportedLanguage::Log => false,
    }
}

fn looks_like_json(trimmed: &str) -> bool {
    ((trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']')))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
}

/// Format a document according to its detected [`SupportedLanguage`].
pub fn format_document(
    lang: SupportedLanguage,
    input: &str,
    tab_size: usize,
) -> anyhow::Result<String> {
    let indent_width = tab_size.clamp(2, 8);
    match lang {
        SupportedLanguage::Json => format_json_with_indent(input, indent_width),
        SupportedLanguage::Xml | SupportedLanguage::Svg | SupportedLanguage::Html => {
            Ok(format_markup(input, indent_width))
        }
        SupportedLanguage::Css => Ok(format_css(input, indent_width)),
        SupportedLanguage::Sql => Ok(format_sql(input, indent_width)),
        SupportedLanguage::Rust
        | SupportedLanguage::JavaScript
        | SupportedLanguage::TypeScript
        | SupportedLanguage::React
        | SupportedLanguage::C
        | SupportedLanguage::Cpp
        | SupportedLanguage::CSharp
        | SupportedLanguage::Java
        | SupportedLanguage::Kotlin
        | SupportedLanguage::Go
        | SupportedLanguage::Swift
        | SupportedLanguage::Zig
        | SupportedLanguage::Scala
        | SupportedLanguage::Php
        | SupportedLanguage::GraphQl
        | SupportedLanguage::Proto
        | SupportedLanguage::JsDoc => Ok(format_brace_code(input, indent_width)),
        SupportedLanguage::Astro
        | SupportedLanguage::Svelte
        | SupportedLanguage::Ejs
        | SupportedLanguage::Erb
        | SupportedLanguage::Python
        | SupportedLanguage::Yaml
        | SupportedLanguage::Toml
        | SupportedLanguage::Ini
        | SupportedLanguage::Bash
        | SupportedLanguage::Lua
        | SupportedLanguage::Ruby
        | SupportedLanguage::Elixir
        | SupportedLanguage::CMake
        | SupportedLanguage::Markdown => Ok(format_whitespace_safe(input, false)),
        SupportedLanguage::Make => Ok(format_whitespace_safe(input, true)),
        SupportedLanguage::Plain => {
            let trimmed = input.trim();
            if looks_like_json(trimmed) {
                format_json_with_indent(input, indent_width)
            } else if trimmed.starts_with("<?xml")
                || (trimmed.starts_with('<') && trimmed.ends_with('>'))
            {
                Ok(format_markup(input, indent_width))
            } else {
                anyhow::bail!("Unsupported format for plain text")
            }
        }
        SupportedLanguage::Csv | SupportedLanguage::Diff | SupportedLanguage::Log => {
            anyhow::bail!("Formatting is not enabled for this file type")
        }
    }
}

/// Pretty-print JSON with 2-space indentation.
pub fn format_json_pretty(input: &str) -> anyhow::Result<String> {
    format_json_with_indent(input, 2)
}

/// Pretty-print JSON with configurable space indentation.
pub fn format_json_with_indent(input: &str, spaces: usize) -> anyhow::Result<String> {
    let value: serde_json::Value = serde_json::from_str(input)?;
    let indent_str = " ".repeat(spaces.clamp(1, 8));
    let mut buf = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent_str.as_bytes());
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    value.serialize(&mut ser)?;
    Ok(String::from_utf8(buf)?)
}

/// Minify JSON into compact single-line form.
pub fn format_json_minify(input: &str) -> anyhow::Result<String> {
    let value: serde_json::Value = serde_json::from_str(input)?;
    Ok(serde_json::to_string(&value)?)
}

/// Trim trailing spaces/tabs from every line while preserving line breaks.
#[must_use]
pub fn trim_trailing_whitespace(input: &str) -> String {
    let ends_with_newline = input.ends_with('\n');
    let mut out: String = input
        .lines()
        .map(|line| line.trim_end_matches([' ', '\t', '\r']))
        .collect::<Vec<_>>()
        .join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    out
}

/// Safe cleanup for indentation-sensitive languages (Python, YAML, TOML, Markdown, Make).
fn format_whitespace_safe(input: &str, preserve_tabs: bool) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;

    for raw in normalized.lines() {
        let trimmed_end = raw.trim_end_matches([' ', '\t']);
        if trimmed_end.is_empty() {
            blank_run += 1;
            if blank_run <= 2 {
                lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        if preserve_tabs {
            lines.push(trimmed_end.to_string());
        } else {
            // Convert leading tabs only if present
            let leading_tabs = trimmed_end.bytes().take_while(|&b| b == b'\t').count();
            if leading_tabs > 0 {
                let mut s = "    ".repeat(leading_tabs);
                s.push_str(&trimmed_end[leading_tabs..]);
                lines.push(s);
            } else {
                lines.push(trimmed_end.to_string());
            }
        }
    }

    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Re-indent brace-delimited programming languages (Rust, JS/TS, C/C++, Java, Go, C#, etc.)
/// while respecting string literals and line/block comments.
fn format_brace_code(input: &str, indent_size: usize) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<String> = Vec::new();
    let mut depth: isize = 0;
    let mut in_block_comment = false;
    let mut blank_run = 0usize;

    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 2 {
                out.push(String::new());
            }
            continue;
        }
        blank_run = 0;

        // Preserve block comment internal alignment gracefully
        if in_block_comment {
            let prefix = " ".repeat((depth.max(0) as usize) * indent_size);
            if trimmed.starts_with('*') {
                out.push(format!("{prefix} {trimmed}"));
            } else {
                out.push(format!("{prefix}{trimmed}"));
            }
            if trimmed.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }

        // Count leading closing braces/brackets/parens on this line so `}` aligns with opener
        let leading_closes = trimmed
            .chars()
            .take_while(|&c| matches!(c, '}' | ']' | ')'))
            .count() as isize;

        let line_depth = (depth - leading_closes).max(0) as usize;
        let is_switch_label = trimmed.starts_with("case ")
            || trimmed.starts_with("default:")
            || trimmed.starts_with("default :");
        let effective_depth = if is_switch_label && line_depth > 0 {
            line_depth - 1
        } else {
            line_depth
        };

        let indent = " ".repeat(effective_depth * indent_size);
        out.push(format!("{indent}{trimmed}"));

        // Scan line outside strings and comments to update nesting depth for subsequent lines
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        let mut in_str: Option<u8> = None;
        let mut delta: isize = 0;

        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = in_str {
                if b == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if b == q {
                    in_str = None;
                }
                i += 1;
                continue;
            }
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                break;
            }
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                if let Some(rel_end) = trimmed[i + 2..].find("*/") {
                    i = i + 2 + rel_end + 2;
                    continue;
                } else {
                    in_block_comment = true;
                    break;
                }
            }
            if matches!(b, b'"' | b'\'' | b'`') {
                in_str = Some(b);
                i += 1;
                continue;
            }
            match b {
                b'{' | b'[' | b'(' => delta += 1,
                b'}' | b']' | b')' => delta -= 1,
                _ => {}
            }
            i += 1;
        }

        depth = (depth + delta).max(0);
    }

    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let mut res = out.join("\n");
    if !res.is_empty() {
        res.push('\n');
    }
    res
}

/// Format XML / SVG / HTML with clean tag indentation while keeping simple leaf
/// elements (`<name>value</name>`) on a single line.
fn format_markup(input: &str, indent_size: usize) -> String {
    let tokens = tokenize_markup(input);
    let mut out = String::new();
    let mut depth: usize = 0;
    let mut i = 0;

    while i < tokens.len() {
        let tok = tokens[i].trim();
        if tok.is_empty() {
            i += 1;
            continue;
        }

        if tok.starts_with("</") {
            depth = depth.saturating_sub(1);
            out.push_str(&" ".repeat(depth * indent_size));
            out.push_str(tok);
            out.push('\n');
            i += 1;
            continue;
        }

        if tok.starts_with("<?")
            || tok.starts_with("<!")
            || tok.ends_with("/>")
            || is_html_void_tag(tok)
        {
            out.push_str(&" ".repeat(depth * indent_size));
            out.push_str(tok);
            out.push('\n');
            i += 1;
            continue;
        }

        if tok.starts_with('<') {
            // Keep inline `<tag>short text</tag>` together on one line
            if i + 2 < tokens.len()
                && !tokens[i + 1].trim().starts_with('<')
                && tokens[i + 2].trim().starts_with("</")
            {
                let text = tokens[i + 1].trim();
                let close = tokens[i + 2].trim();
                if !text.contains('\n') && text.len() <= 100 {
                    out.push_str(&" ".repeat(depth * indent_size));
                    out.push_str(tok);
                    out.push_str(text);
                    out.push_str(close);
                    out.push('\n');
                    i += 3;
                    continue;
                }
            }
            // Empty `<tag></tag>` on one line
            if i + 1 < tokens.len() && tokens[i + 1].trim().starts_with("</") {
                out.push_str(&" ".repeat(depth * indent_size));
                out.push_str(tok);
                out.push_str(tokens[i + 1].trim());
                out.push('\n');
                i += 2;
                continue;
            }
            out.push_str(&" ".repeat(depth * indent_size));
            out.push_str(tok);
            out.push('\n');
            depth += 1;
            i += 1;
            continue;
        }

        out.push_str(&" ".repeat(depth * indent_size));
        out.push_str(tok);
        out.push('\n');
        i += 1;
    }

    out
}

fn tokenize_markup(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '<' {
            let start = i;
            if input[byte_index_of(&chars, i)..].starts_with("<!--") {
                i += 4;
                while i + 2 < chars.len()
                    && !(chars[i] == '-' && chars[i + 1] == '-' && chars[i + 2] == '>')
                {
                    i += 1;
                }
                i = (i + 3).min(chars.len());
            } else {
                let mut quote: Option<char> = None;
                i += 1;
                while i < chars.len() {
                    let c = chars[i];
                    if let Some(q) = quote {
                        if c == q {
                            quote = None;
                        }
                    } else if c == '"' || c == '\'' {
                        quote = Some(c);
                    } else if c == '>' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            if !s.trim().is_empty() {
                tokens.push(s);
            }
        } else {
            let start = i;
            while i < chars.len() && chars[i] != '<' {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            if !s.trim().is_empty() {
                tokens.push(s);
            }
        }
    }
    tokens
}

fn byte_index_of(chars: &[char], char_idx: usize) -> usize {
    chars[..char_idx].iter().map(|c| c.len_utf8()).sum()
}

fn is_html_void_tag(tok: &str) -> bool {
    let inner = tok
        .trim_start_matches('<')
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        inner.as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Format CSS / SCSS stylesheets cleanly across blocks and declarations.
fn format_css(input: &str, indent_size: usize) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut buf = String::new();

    let flush_buf = |buf: &mut String, out: &mut String, depth: usize, indent_size: usize| {
        let t = buf.trim();
        if !t.is_empty() {
            out.push_str(&" ".repeat(depth * indent_size));
            out.push_str(t);
            out.push('\n');
        }
        buf.clear();
    };

    while i < chars.len() {
        let c = chars[i];
        // Preserve strings
        if c == '"' || c == '\'' {
            let q = c;
            buf.push(c);
            i += 1;
            while i < chars.len() {
                buf.push(chars[i]);
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    buf.push(chars[i]);
                } else if chars[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Preserve /* comments */
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            flush_buf(&mut buf, &mut out, depth, indent_size);
            let mut comment = String::from("/*");
            i += 2;
            while i < chars.len() {
                if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    comment.push_str("*/");
                    i += 2;
                    break;
                }
                comment.push(chars[i]);
                i += 1;
            }
            out.push_str(&" ".repeat(depth * indent_size));
            out.push_str(comment.trim());
            out.push('\n');
            continue;
        }
        match c {
            '{' => {
                let selector = buf.trim();
                out.push_str(&" ".repeat(depth * indent_size));
                if !selector.is_empty() {
                    out.push_str(selector);
                    out.push(' ');
                }
                out.push_str("{\n");
                buf.clear();
                depth += 1;
            }
            ';' => {
                buf.push(';');
                flush_buf(&mut buf, &mut out, depth, indent_size);
            }
            '}' => {
                flush_buf(&mut buf, &mut out, depth, indent_size);
                depth = depth.saturating_sub(1);
                out.push_str(&" ".repeat(depth * indent_size));
                out.push_str("}\n");
                if depth == 0 {
                    out.push('\n');
                }
            }
            '\r' | '\n' => {
                if !buf.ends_with(' ') && !buf.is_empty() {
                    buf.push(' ');
                }
            }
            _ => buf.push(c),
        }
        i += 1;
    }
    flush_buf(&mut buf, &mut out, depth, indent_size);
    let trimmed = out.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

/// Format SQL queries by normalizing major clauses onto clean lines.
fn format_sql(input: &str, indent_size: usize) -> String {
    let clauses = [
        "SELECT",
        "FROM",
        "WHERE",
        "LEFT OUTER JOIN",
        "RIGHT OUTER JOIN",
        "FULL OUTER JOIN",
        "INNER JOIN",
        "LEFT JOIN",
        "RIGHT JOIN",
        "FULL JOIN",
        "CROSS JOIN",
        "JOIN",
        "GROUP BY",
        "ORDER BY",
        "HAVING",
        "LIMIT",
        "OFFSET",
        "UNION ALL",
        "UNION",
        "INSERT INTO",
        "VALUES",
        "UPDATE",
        "SET",
        "DELETE FROM",
    ];
    let sub_clauses = ["AND", "OR"];

    let collapsed = collapse_sql_whitespace(input);
    let mut out = String::new();
    let indent = " ".repeat(indent_size);
    let bytes = collapsed.as_bytes();
    let mut i = 0;
    let mut in_single = false;

    while i < bytes.len() {
        if bytes[i] == b'\'' {
            in_single = !in_single;
            out.push('\'');
            i += 1;
            continue;
        }
        if !in_single {
            let rest = &collapsed[i..];
            let at_word_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            if at_word_boundary {
                let mut matched = None;
                for kw in &clauses {
                    if starts_with_sql_keyword(rest, kw) {
                        matched = Some((*kw, false));
                        break;
                    }
                }
                if matched.is_none() {
                    for kw in &sub_clauses {
                        if starts_with_sql_keyword(rest, kw) {
                            matched = Some((*kw, true));
                            break;
                        }
                    }
                }
                if let Some((kw, is_sub)) = matched {
                    let trimmed_end = out.trim_end_matches(' ').len();
                    out.truncate(trimmed_end);
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    if is_sub {
                        out.push_str(&indent);
                    }
                    out.push_str(kw);
                    i += kw.len();
                    continue;
                }
            }
            if bytes[i] == b';' {
                out.push(';');
                out.push_str("\n\n");
                i += 1;
                while i < bytes.len() && bytes[i] == b' ' {
                    i += 1;
                }
                continue;
            }
        }
        let ch = collapsed[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    let trimmed = out.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

fn collapse_sql_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_single = false;
    let mut prev_space = false;
    for ch in input.chars() {
        if ch == '\'' {
            in_single = !in_single;
            out.push(ch);
            prev_space = false;
        } else if !in_single && ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn starts_with_sql_keyword(rest: &str, kw: &str) -> bool {
    if rest.len() < kw.len() || !rest.is_char_boundary(kw.len()) {
        return false;
    }
    if !rest[..kw.len()].eq_ignore_ascii_case(kw) {
        return false;
    }
    rest.as_bytes()
        .get(kw.len())
        .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_minifies_json() {
        let raw = r#"{"b":1,"a":[2,3]}"#;
        let pretty = format_json_pretty(raw).unwrap();
        assert!(pretty.contains('\n'));
        let mini = format_json_minify(&pretty).unwrap();
        assert!(!mini.contains('\n'));
        let v1: serde_json::Value = serde_json::from_str(raw).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&mini).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn formats_xml_sql_css_and_rust() {
        let xml = "<root><item id=\"1\"><name>闪墨</name></item></root>";
        let fmt_xml = format_document(SupportedLanguage::Xml, xml, 2).unwrap();
        assert!(fmt_xml.contains("  <item id=\"1\">\n    <name>闪墨</name>\n  </item>"));

        let sql = "select id, name from users where active = 1 and age > 18 order by id;";
        let fmt_sql = format_document(SupportedLanguage::Sql, sql, 2).unwrap();
        assert!(fmt_sql.contains("SELECT id, name\nFROM users\nWHERE active = 1\n  AND age > 18\nORDER BY id;"));

        let css = "body{color:red;margin:0;}";
        let fmt_css = format_document(SupportedLanguage::Css, css, 2).unwrap();
        assert!(fmt_css.contains("body {\n  color:red;\n  margin:0;\n}"));

        let rust = "fn main() {\nlet x = 1;\nif x > 0 {\nprintln!(\"{}\", x);\n}\n}";
        let fmt_rs = format_document(SupportedLanguage::Rust, rust, 4).unwrap();
        assert!(fmt_rs.contains("    if x > 0 {\n        println!(\"{}\", x);\n    }"));
    }

    #[test]
    fn blocks_formatting_for_non_code_types() {
        assert!(!can_format_language(SupportedLanguage::Csv, "a,b\n1,2"));
        assert!(!can_format_language(SupportedLanguage::Log, "2026-12-02 INFO ok"));
        assert!(!can_format_language(SupportedLanguage::Diff, "--- a\n+++ b"));
        assert!(!can_format_language(SupportedLanguage::Plain, "普通中文笔记段落"));
        assert!(can_format_language(SupportedLanguage::Plain, "{\"ok\": true}"));
        assert!(can_format_language(SupportedLanguage::Rust, "fn main() {}"));
    }
}
