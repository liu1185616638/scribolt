//! AI protocol configuration (`chat`, `response`, `message`) and environment variable fallback.

use crate::scribolt::i18n::tr;
use serde::{Deserialize, Serialize};

/// Supported mainstream LLM API protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AiProviderKind {
    /// OpenAI Chat Completions protocol (`/chat/completions`).
    #[default]
    #[serde(rename = "chat", alias = "open_ai_compatible", alias = "ollama")]
    Chat,
    /// OpenAI Responses protocol (`/responses`).
    #[serde(rename = "response")]
    Response,
    /// Anthropic Messages protocol (`/v1/messages`).
    #[serde(rename = "message", alias = "anthropic")]
    Message,
    /// Google Gemini native protocol (`:streamGenerateContent`).
    #[serde(rename = "gemini", alias = "google")]
    Gemini,
}

impl AiProviderKind {
    pub const ALL: &'static [Self] = &[Self::Chat, Self::Response, Self::Message, Self::Gemini];

    /// Short canonical protocol key used for persistence.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Response => "response",
            Self::Message => "message",
            Self::Gemini => "gemini",
        }
    }

    /// Industry-standard display label shown in the protocol selector dropdown.
    #[must_use]
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::Chat => "OpenAI Chat (/chat/completions)",
            Self::Response => "OpenAI Responses (/responses)",
            Self::Message => "Anthropic Messages (/v1/messages)",
            Self::Gemini => "Google Gemini (generateContent)",
        }
    }

    #[must_use]
    pub fn from_protocol_name(name: &str) -> Self {
        let lower = name.trim().to_ascii_lowercase();
        if lower == "response" || lower.contains("responses") || lower.contains("/responses") {
            Self::Response
        } else if lower == "message"
            || lower.contains("anthropic")
            || lower.contains("/messages")
        {
            Self::Message
        } else if lower == "gemini"
            || lower.contains("gemini")
            || lower.contains("generatecontent")
        {
            Self::Gemini
        } else {
            Self::Chat
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Chat => 0,
            Self::Response => 1,
            Self::Message => 2,
            Self::Gemini => 3,
        }
    }

    #[must_use]
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Response,
            2 => Self::Message,
            3 => Self::Gemini,
            _ => Self::Chat,
        }
    }
}

/// Persisted AI configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AiConfig {
    pub provider: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub system_prompt: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProviderKind::Chat,
            base_url: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
            api_key: String::new(),
            temperature: 0.2,
            max_tokens: 4096,
            system_prompt: "You are Scribolt AI, a fast, precise editing and coding assistant embedded inside a lightweight native text editor. Keep edits clean, minimal, and faithful to the user's intent.".to_string(),
        }
    }
}

impl AiConfig {
    /// Whether `base_url` points to a local server (where an API key may be optional).
    #[must_use]
    pub fn is_local_endpoint(&self) -> bool {
        let lower = self.base_url.trim().to_ascii_lowercase();
        lower.starts_with("http://localhost")
            || lower.starts_with("http://127.0.0.1")
            || lower.starts_with("http://[::1]")
    }

    /// Resolve the active API key: explicit config value first, then standard
    /// environment variables matching the protocol.
    #[must_use]
    pub fn resolved_api_key(&self) -> Option<String> {
        let trimmed = self.api_key.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
        let env_candidates: &[&str] = match self.provider {
            AiProviderKind::Chat | AiProviderKind::Response => &[
                "SCRIBOLT_AI_API_KEY",
                "OPENAI_API_KEY",
                "DEEPSEEK_API_KEY",
                "DASHSCOPE_API_KEY",
                "OPENROUTER_API_KEY",
            ],
            AiProviderKind::Message => &["SCRIBOLT_AI_API_KEY", "ANTHROPIC_API_KEY"],
            AiProviderKind::Gemini => &[
                "SCRIBOLT_AI_API_KEY",
                "GEMINI_API_KEY",
                "GOOGLE_API_KEY",
            ],
        };
        for key in env_candidates {
            if let Ok(val) = std::env::var(key) {
                let v = val.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
        None
    }

    /// Return whether enough credentials/endpoint details exist to issue requests.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        if self.base_url.trim().is_empty() || self.model.trim().is_empty() {
            return false;
        }
        self.is_local_endpoint() || self.resolved_api_key().is_some()
    }

    /// Short status label shown in the status bar / AI panel header.
    #[must_use]
    pub fn status_label(&self) -> String {
        let s = tr();
        if self.model.trim().is_empty() {
            s.ai_unconfigured.to_string()
        } else if self.is_ready() {
            format!("AI: {}", self.model)
        } else {
            format!("AI: {} ({})", self.model, s.ai_no_key_suffix)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_and_deserializes_three_protocols() {
        assert_eq!(AiProviderKind::default(), AiProviderKind::Chat);
        assert_eq!(
            serde_json::to_string(&AiProviderKind::Chat).unwrap(),
            "\"chat\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderKind::Response).unwrap(),
            "\"response\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderKind::Message).unwrap(),
            "\"message\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderKind::Gemini).unwrap(),
            "\"gemini\""
        );
        for kind in AiProviderKind::ALL {
            assert_eq!(
                AiProviderKind::from_protocol_name(kind.display_label()),
                *kind
            );
            assert_eq!(AiProviderKind::from_index(kind.index()), *kind);
        }
        // Legacy aliases stay backward compatible
        assert_eq!(
            serde_json::from_str::<AiProviderKind>("\"open_ai_compatible\"").unwrap(),
            AiProviderKind::Chat
        );
        assert_eq!(
            serde_json::from_str::<AiProviderKind>("\"anthropic\"").unwrap(),
            AiProviderKind::Message
        );
    }
}
