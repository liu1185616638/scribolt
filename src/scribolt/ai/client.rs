//! Streaming HTTP client supporting `chat`, `response`, and `message` LLM protocols.
//!
//! Runs on a dedicated OS thread (using `ureq` v3) and streams token deltas over a
//! `futures::channel::mpsc::UnboundedSender<AiStreamEvent>` so the GPUI UI thread
//! never blocks and stays responsive even during long generations.

use crate::scribolt::ai::config::{AiConfig, AiProviderKind};
use crate::scribolt::i18n::tr;
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Chat message role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

/// A single turn in a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

impl ChatMessage {
    #[must_use]
    pub fn new(role: ChatRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

/// Events streamed back from the AI worker thread to GPUI.
#[derive(Debug, Clone)]
pub enum AiStreamEvent {
    Delta(String),
    Done,
    Error(String),
}

/// Handle to cancel an in-flight AI request.
#[derive(Debug, Clone)]
pub struct AiCancelToken {
    cancelled: Arc<AtomicBool>,
}

impl AiCancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

impl Default for AiCancelToken {
    fn default() -> Self {
        Self::new()
    }
}

/// Spawn a streaming completion request on a background thread.
#[must_use]
pub fn spawn_stream_chat(
    config: AiConfig,
    messages: Vec<ChatMessage>,
) -> (UnboundedReceiver<AiStreamEvent>, AiCancelToken) {
    let (tx, rx) = mpsc::unbounded();
    let cancel = AiCancelToken::new();
    let cancel_worker = cancel.clone();

    std::thread::spawn(move || {
        let outcome = match config.provider {
            AiProviderKind::Chat => stream_chat_protocol(&config, &messages, &tx, &cancel_worker),
            AiProviderKind::Response => {
                stream_response_protocol(&config, &messages, &tx, &cancel_worker)
            }
            AiProviderKind::Message => {
                stream_message_protocol(&config, &messages, &tx, &cancel_worker)
            }
            AiProviderKind::Gemini => {
                stream_gemini_protocol(&config, &messages, &tx, &cancel_worker)
            }
        };
        match outcome {
            Ok(()) => {
                let _ = tx.unbounded_send(AiStreamEvent::Done);
            }
            Err(err) => {
                if !cancel_worker.is_cancelled() {
                    let _ = tx.unbounded_send(AiStreamEvent::Error(err.to_string()));
                }
            }
        }
    });

    (rx, cancel)
}

fn build_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .build();
    config.into()
}

/// Protocol `chat`: OpenAI Chat Completions API (`/chat/completions`).
fn stream_chat_protocol(
    config: &AiConfig,
    messages: &[ChatMessage],
    tx: &UnboundedSender<AiStreamEvent>,
    cancel: &AiCancelToken,
) -> anyhow::Result<()> {
    let api_key = match config.resolved_api_key() {
        Some(k) => Some(k),
        None if config.is_local_endpoint() => None,
        None => anyhow::bail!("{}", tr().err_missing_openai_key),
    };

    let base = config.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };

    let body = serde_json::json!({
        "model": config.model.trim(),
        "messages": messages,
        "temperature": config.temperature,
        "max_tokens": config.max_tokens,
        "stream": true,
    });

    let agent = build_agent();
    let mut req = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(key) = api_key {
        req = req.header("Authorization", &format!("Bearer {key}"));
    }
    let response = req.send_json(&body)?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.into_body().read_to_string().unwrap_or_default();
        anyhow::bail!("HTTP {status}: {}", summarize_error_body(&err_body));
    }

    let reader = BufReader::new(response.into_body().into_reader());
    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            continue;
        }
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if let Some(delta) = json
                .pointer("/choices/0/delta/content")
                .and_then(|v| v.as_str())
            {
                if !delta.is_empty()
                    && tx
                        .unbounded_send(AiStreamEvent::Delta(delta.to_string()))
                        .is_err()
                {
                    return Ok(());
                }
            }
        }
    }

    Ok(())
}

/// Protocol `response`: OpenAI Responses API (`/responses`).
fn stream_response_protocol(
    config: &AiConfig,
    messages: &[ChatMessage],
    tx: &UnboundedSender<AiStreamEvent>,
    cancel: &AiCancelToken,
) -> anyhow::Result<()> {
    let api_key = match config.resolved_api_key() {
        Some(k) => Some(k),
        None if config.is_local_endpoint() => None,
        None => anyhow::bail!("{}", tr().err_missing_openai_key),
    };

    let base = config.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/responses") {
        base.to_string()
    } else {
        format!("{base}/responses")
    };

    let instructions: String = messages
        .iter()
        .filter(|m| m.role == ChatRole::System)
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    let input: Vec<serde_json::Value> = messages
        .iter()
        .filter(|m| m.role != ChatRole::System)
        .map(|m| {
            serde_json::json!({
                "role": match m.role {
                    ChatRole::User => "user",
                    ChatRole::Assistant => "assistant",
                    ChatRole::System => "developer",
                },
                "content": m.content,
            })
        })
        .collect();

    let mut body = serde_json::json!({
        "model": config.model.trim(),
        "input": input,
        "temperature": config.temperature,
        "max_output_tokens": config.max_tokens,
        "stream": true,
    });
    if !instructions.trim().is_empty() {
        body["instructions"] = serde_json::Value::String(instructions);
    }

    let agent = build_agent();
    let mut req = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(key) = api_key {
        req = req.header("Authorization", &format!("Bearer {key}"));
    }
    let response = req.send_json(&body)?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.into_body().read_to_string().unwrap_or_default();
        anyhow::bail!("HTTP {status}: {}", summarize_error_body(&err_body));
    }

    let reader = BufReader::new(response.into_body().into_reader());
    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            continue;
        }
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            let event_type = json.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match event_type {
                "response.output_text.delta" => {
                    if let Some(delta) = json.get("delta").and_then(|v| v.as_str()) {
                        if !delta.is_empty()
                            && tx
                                .unbounded_send(AiStreamEvent::Delta(delta.to_string()))
                                .is_err()
                        {
                            return Ok(());
                        }
                    }
                }
                "response.failed" | "error" => {
                    let msg = json
                        .pointer("/error/message")
                        .or_else(|| json.pointer("/response/error/message"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Responses stream failed");
                    anyhow::bail!("{msg}");
                }
                "response.completed" => break,
                _ => {}
            }
        }
    }

    Ok(())
}

/// Protocol `message`: Anthropic Messages API (`/v1/messages` or `/messages`).
fn stream_message_protocol(
    config: &AiConfig,
    messages: &[ChatMessage],
    tx: &UnboundedSender<AiStreamEvent>,
    cancel: &AiCancelToken,
) -> anyhow::Result<()> {
    let api_key = match config.resolved_api_key() {
        Some(k) => Some(k),
        None if config.is_local_endpoint() => None,
        None => anyhow::bail!("{}", tr().err_missing_anthropic_key),
    };

    let base = config.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/messages") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    };

    let system_text: String = messages
        .iter()
        .filter(|m| m.role == ChatRole::System)
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    let non_system: Vec<&ChatMessage> = messages
        .iter()
        .filter(|m| m.role != ChatRole::System)
        .collect();

    let body = serde_json::json!({
        "model": config.model.trim(),
        "max_tokens": config.max_tokens,
        "temperature": config.temperature,
        "system": system_text,
        "messages": non_system,
        "stream": true,
    });

    let agent = build_agent();
    let mut req = agent
        .post(&url)
        .header("anthropic-version", "2023-06-01")
        .header("Content-Type", "application/json");
    if let Some(key) = api_key {
        req = req.header("x-api-key", &key);
    }
    let response = req.send_json(&body)?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.into_body().read_to_string().unwrap_or_default();
        anyhow::bail!("HTTP {status}: {}", summarize_error_body(&err_body));
    }

    let reader = BufReader::new(response.into_body().into_reader());
    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let line = line?;
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if json.get("type").and_then(|v| v.as_str()) == Some("content_block_delta") {
                if let Some(delta) = json.pointer("/delta/text").and_then(|v| v.as_str()) {
                    if !delta.is_empty()
                        && tx
                            .unbounded_send(AiStreamEvent::Delta(delta.to_string()))
                            .is_err()
                    {
                        return Ok(());
                    }
                }
            }
        }
    }

    Ok(())
}

/// Protocol `gemini`: Google Gemini native streaming API (`:streamGenerateContent?alt=sse`).
fn stream_gemini_protocol(
    config: &AiConfig,
    messages: &[ChatMessage],
    tx: &UnboundedSender<AiStreamEvent>,
    cancel: &AiCancelToken,
) -> anyhow::Result<()> {
    let api_key = match config.resolved_api_key() {
        Some(k) => Some(k),
        None if config.is_local_endpoint() => None,
        None => anyhow::bail!("{}", tr().err_missing_gemini_key),
    };

    let base = config.base_url.trim().trim_end_matches('/');
    let model = config.model.trim();
    let url = if base.contains(":streamGenerateContent") {
        if base.contains("alt=sse") {
            base.to_string()
        } else if base.contains('?') {
            format!("{base}&alt=sse")
        } else {
            format!("{base}?alt=sse")
        }
    } else if base.ends_with("/v1beta") || base.ends_with("/v1") {
        format!("{base}/models/{model}:streamGenerateContent?alt=sse")
    } else {
        format!("{base}/v1beta/models/{model}:streamGenerateContent?alt=sse")
    };

    let system_text: String = messages
        .iter()
        .filter(|m| m.role == ChatRole::System)
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");

    let contents: Vec<serde_json::Value> = messages
        .iter()
        .filter(|m| m.role != ChatRole::System)
        .map(|m| {
            let role = match m.role {
                ChatRole::Assistant => "model",
                ChatRole::User | ChatRole::System => "user",
            };
            serde_json::json!({
                "role": role,
                "parts": [{ "text": m.content }],
            })
        })
        .collect();

    let mut body = serde_json::json!({
        "contents": contents,
        "generationConfig": {
            "temperature": config.temperature,
            "maxOutputTokens": config.max_tokens,
        }
    });
    if !system_text.trim().is_empty() {
        body["systemInstruction"] = serde_json::json!({
            "parts": [{ "text": system_text }]
        });
    }

    let agent = build_agent();
    let mut req = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(key) = api_key {
        req = req.header("x-goog-api-key", &key);
    }
    let response = req.send_json(&body)?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.into_body().read_to_string().unwrap_or_default();
        anyhow::bail!("HTTP {status}: {}", summarize_error_body(&err_body));
    }

    let reader = BufReader::new(response.into_body().into_reader());
    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let line = line?;
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if let Some(parts) = json
                .pointer("/candidates/0/content/parts")
                .and_then(|v| v.as_array())
            {
                for part in parts {
                    if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                        if !text.is_empty()
                            && tx
                                .unbounded_send(AiStreamEvent::Delta(text.to_string()))
                                .is_err()
                        {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

fn summarize_error_body(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = json
            .pointer("/error/message")
            .or_else(|| json.pointer("/message"))
            .and_then(|v| v.as_str())
        {
            return msg.to_string();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "Empty error response".to_string()
    } else if trimmed.len() > 240 {
        format!("{}...", &trimmed[..240])
    } else {
        trimmed.to_string()
    }
}
