//! Context-aware prompt templates, quick-action presets, and fenced code extraction.

use crate::scribolt::ai::client::{ChatMessage, ChatRole};
use crate::scribolt::i18n::tr;
use crate::scribolt::languages::SupportedLanguage;

/// Maximum document context characters attached to a chat turn to keep latency low.
const MAX_CHAT_CONTEXT_CHARS: usize = 24_000;

/// Built-in one-click AI editing presets shown in the Inline AI Bar (`Ctrl+K`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiQuickAction {
    Polish,
    FixIssues,
    Translate,
    Explain,
    Structure,
    ContinueWriting,
}

impl AiQuickAction {
    pub const ALL: &'static [Self] = &[
        Self::Polish,
        Self::FixIssues,
        Self::Translate,
        Self::Explain,
        Self::Structure,
        Self::ContinueWriting,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        let s = tr();
        match self {
            Self::Polish => s.qa_polish,
            Self::FixIssues => s.qa_fix,
            Self::Translate => s.qa_translate,
            Self::Explain => s.qa_explain,
            Self::Structure => s.qa_format,
            Self::ContinueWriting => s.qa_continue,
        }
    }

    #[must_use]
    pub const fn instruction(self) -> &'static str {
        match self {
            Self::Polish => {
                "Polish and improve clarity, readability, and style while preserving exact meaning and formatting conventions."
            }
            Self::FixIssues => {
                "Fix bugs, syntax errors, typos, and edge-case issues. Keep changes clean and minimal."
            }
            Self::Translate => {
                "If the text is primarily Chinese, translate it naturally into English; otherwise translate it naturally into Simplified Chinese. Preserve code syntax and markdown formatting."
            }
            Self::Explain => {
                "Add concise, helpful explanatory comments or summary notes clarifying what this content/code does."
            }
            Self::Structure => {
                "Reorganize, clean up indentation, and improve structure for maximum readability."
            }
            Self::ContinueWriting => {
                "Continue naturally from the end of the provided text/code, matching its tone, language, and style."
            }
        }
    }
}

/// Snapshot of the active editor tab passed into AI prompt builders.
#[derive(Debug, Clone)]
pub struct EditorContext {
    pub file_name: String,
    pub language: SupportedLanguage,
    pub target_text: String,
    pub is_selection: bool,
    pub total_lines: usize,
}

/// Build the message list for an Inline AI Edit (`Ctrl+K`) request.
///
/// Instructs the LLM to return **only** the final replacement text without prose
/// wrappers so the diff preview and one-click Apply are exact and clean.
#[must_use]
pub fn build_inline_edit_messages(
    system_prompt: &str,
    instruction: &str,
    ctx: &EditorContext,
) -> Vec<ChatMessage> {
    let scope = if ctx.is_selection {
        "selected snippet"
    } else {
        "entire document"
    };

    let sys = format!(
        "{system_prompt}\n\n\
         You are performing a direct inline edit on a {scope} from file `{}` (language: {}).\n\
         Rules:\n\
         1. Return ONLY the complete edited replacement text for the target {scope}.\n\
         2. Do NOT wrap your answer in markdown code fences unless the original file is Markdown and fences belong in the output.\n\
         3. Do NOT include explanations, preambles, or sign-offs.",
        ctx.file_name,
        ctx.language.display_name()
    );

    let user = if ctx.target_text.trim().is_empty() {
        format!(
            "File: {} ({})\nThe buffer is currently empty.\n\nInstruction:\n{}",
            ctx.file_name,
            ctx.language.display_name(),
            instruction.trim()
        )
    } else {
        format!(
            "File: {} ({})\nInstruction: {}\n\n--- TARGET CONTENT ---\n{}\n--- END TARGET CONTENT ---",
            ctx.file_name,
            ctx.language.display_name(),
            instruction.trim(),
            ctx.target_text
        )
    };

    vec![
        ChatMessage::new(ChatRole::System, sys),
        ChatMessage::new(ChatRole::User, user),
    ]
}

/// Build the message list for the AI Assistant Side Panel (`Ctrl+L`), attaching
/// the active editor context cleanly into the system prompt.
#[must_use]
pub fn build_chat_messages(
    system_prompt: &str,
    history: &[ChatMessage],
    ctx: Option<&EditorContext>,
) -> Vec<ChatMessage> {
    let mut messages = Vec::with_capacity(history.len() + 1);

    let sys = match ctx {
        Some(editor) if !editor.target_text.trim().is_empty() => {
            let truncated = truncate_chars(&editor.target_text, MAX_CHAT_CONTEXT_CHARS);
            let scope = if editor.is_selection {
                "Current Selection"
            } else {
                "Active File Content"
            };
            format!(
                "{system_prompt}\n\n\
                 Active editor context:\n\
                 - File: `{}`\n\
                 - Language: {}\n\
                 - Total Lines: {}\n\
                 - Scope: {scope}\n\n\
                 ```{}\n{}\n```\n\n\
                 When suggesting concrete edits, provide clean fenced code blocks so the user can apply them in one click.",
                editor.file_name,
                editor.language.display_name(),
                editor.total_lines,
                editor.language.registry_name(),
                truncated
            )
        }
        Some(editor) => format!(
            "{system_prompt}\n\nActive file: `{}` ({}), currently empty.",
            editor.file_name,
            editor.language.display_name()
        ),
        None => system_prompt.to_string(),
    };

    messages.push(ChatMessage::new(ChatRole::System, sys));
    for msg in history {
        if msg.role != ChatRole::System {
            messages.push(msg.clone());
        }
    }
    messages
}

/// If the model still wrapped an inline edit in a single outer ```...``` fence,
/// unwrap it so the buffer stays clean.
#[must_use]
pub fn strip_outer_code_fence(text: &str, language: SupportedLanguage) -> String {
    if language == SupportedLanguage::Markdown {
        return text.to_string();
    }
    let trimmed = text.trim();
    if !trimmed.starts_with("```") || !trimmed.ends_with("```") {
        return text.to_string();
    }
    let Some(first_newline) = trimmed.find('\n') else {
        return text.to_string();
    };
    let after_open = &trimmed[first_newline + 1..];
    let Some(body) = after_open.strip_suffix("```") else {
        return text.to_string();
    };
    // Only unwrap if there are no inner closing fences inside the body.
    if body.contains("\n```") {
        return text.to_string();
    }
    body.strip_suffix('\n').unwrap_or(body).to_string()
}

/// Extract fenced code blocks from an AI chat reply so the UI can offer one-click
/// "Apply to Editor" / "Insert" buttons.
#[must_use]
pub fn extract_code_blocks(markdown: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut current = String::new();

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if in_fence {
                blocks.push(current.trim_end_matches('\n').to_string());
                current.clear();
                in_fence = false;
            } else {
                in_fence = true;
            }
        } else if in_fence {
            current.push_str(line);
            current.push('\n');
        }
    }
    blocks
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}\n... [truncated]")
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_single_outer_code_fence_for_code_files() {
        let raw = "```rust\nfn hello() {}\n```";
        assert_eq!(
            strip_outer_code_fence(raw, SupportedLanguage::Rust),
            "fn hello() {}"
        );
        // Markdown documents keep fences intact
        assert_eq!(
            strip_outer_code_fence(raw, SupportedLanguage::Markdown),
            raw
        );
    }

    #[test]
    fn extracts_code_blocks_from_reply() {
        let reply = "Here is the fix:\n```python\nprint('ok')\n```\nDone!";
        let blocks = extract_code_blocks(reply);
        assert_eq!(blocks, vec!["print('ok')"]);
    }
}
