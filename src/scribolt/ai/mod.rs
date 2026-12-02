//! Provider-agnostic AI editing engine: configuration, context-aware prompt
//! construction, streaming SSE HTTP client, and line-level diff preview.

pub mod client;
pub mod config;
pub mod diff;
pub mod prompt;

pub use client::{AiStreamEvent, ChatMessage, ChatRole, spawn_stream_chat};
pub use config::{AiConfig, AiProviderKind};
pub use diff::{DiffKind, DiffLine, DiffSummary, compute_line_diff};
pub use prompt::{AiQuickAction, EditorContext, build_chat_messages, build_inline_edit_messages, extract_code_blocks, strip_outer_code_fence};
