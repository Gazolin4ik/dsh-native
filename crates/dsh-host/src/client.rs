use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use reqwest::Client;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use crate::config::LlmConfig;
use crate::tools::{execute_tool, tool_definitions};

/// One message in the OpenAI-compatible chat format.
#[derive(Debug, Clone, Serialize)]
pub struct ApiMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ApiToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ApiMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    pub fn assistant_tool_calls(content: String, calls: Vec<ToolCall>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: if content.is_empty() { None } else { Some(content) },
            tool_calls: Some(calls.into_iter().map(ApiToolCall::from).collect()),
            tool_call_id: None,
        }
    }

    pub fn tool_result(call_id: String, content: String) -> Self {
        Self {
            role: "tool".to_string(),
            content: Some(content),
            tool_calls: None,
            tool_call_id: Some(call_id),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: ApiFunctionCall,
}

impl From<ToolCall> for ApiToolCall {
    fn from(call: ToolCall) -> Self {
        Self {
            id: call.id,
            kind: "function".to_string(),
            function: ApiFunctionCall {
                name: call.name,
                arguments: call.arguments,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiFunctionCall {
    pub name: String,
    pub arguments: String,
}

/// A tool call assembled from streaming `delta.tool_calls` chunks.
#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Events emitted by the Rust host while running one user turn.
#[derive(Debug, Clone)]
pub enum ChatEvent {
    Delta { content: String, reasoning: String },
    ToolCalls(Vec<ToolCall>),
    ToolResult { call: ToolCall, output: String },
    Done,
    Error(String),
}

/// Run one user turn: stream the model, execute requested tools, feed the
/// results back to the model, and repeat until the model returns a final answer.
pub async fn run_turn(
    client: &Client,
    config: &LlmConfig,
    messages: &mut Vec<ApiMessage>,
    cwd: &Path,
    tx: UnboundedSender<ChatEvent>,
) -> Result<()> {
    let tools = tool_definitions();
    match run_turn_inner(client, config, messages, &tools, cwd, &tx).await {
        Ok(()) => {
            eprintln!("[dsh-host] turn finished");
            Ok(())
        }
        Err(err) => {
            eprintln!("[dsh-host] turn error: {err:#}");
            let _ = tx.send(ChatEvent::Error(format!("{err:#}")));
            Err(err)
        }
    }
}

async fn run_turn_inner(
    client: &Client,
    config: &LlmConfig,
    messages: &mut Vec<ApiMessage>,
    tools: &[Value],
    cwd: &Path,
    tx: &UnboundedSender<ChatEvent>,
) -> Result<()> {
    for iteration in 0..8 {
        eprintln!("[dsh-host] iteration {iteration}: requesting model");
        let (content, _reasoning, calls) =
            stream_once(client, config, messages, tools, tx).await?;
        eprintln!(
            "[dsh-host] iteration {iteration}: content={} chars, tool_calls={}",
            content.chars().count(),
            calls.len()
        );
        if calls.is_empty() {
            let _ = tx.send(ChatEvent::Done);
            return Ok(());
        }

        messages.push(ApiMessage::assistant_tool_calls(content, calls.clone()));
        let _ = tx.send(ChatEvent::ToolCalls(calls.clone()));

        for call in calls {
            let output = execute_tool(&call, cwd).await;
            eprintln!(
                "[dsh-host] tool {} returned {} chars",
                call.name,
                output.chars().count()
            );
            let _ = tx.send(ChatEvent::ToolResult {
                call: call.clone(),
                output: output.clone(),
            });
            messages.push(ApiMessage::tool_result(call.id, output));
        }
    }

    Err(anyhow!("tool loop limit reached (8 iterations)"))
}

async fn stream_once(
    client: &Client,
    config: &LlmConfig,
    messages: &[ApiMessage],
    tools: &[Value],
    tx: &UnboundedSender<ChatEvent>,
) -> Result<(String, String, Vec<ToolCall>)> {
    let url = format!("{}/chat/completions", config.base_url);
    let mut body = json!({
        "model": config.model,
        "messages": messages,
        "stream": true,
        "tools": tools,
        "tool_choice": "auto",
    });
    if let Some(effort) = &config.reasoning_effort {
        body["reasoning_effort"] = json!(effort);
    }

    let response = client
        .post(&url)
        .bearer_auth(&config.api_key)
        .json(&body)
        .send()
        .await
        .with_context(|| format!("POST {url}"))?;

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(anyhow!("LLM HTTP {status}: {}", text.trim()));
    }

    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut tool_calls: BTreeMap<usize, ToolCall> = BTreeMap::new();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("reading LLM response stream")?;
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(newline) = buffer.find('\n') {
            let line = buffer[..newline].trim_end_matches('\r').to_string();
            buffer.drain(..=newline);
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                return Ok((content, reasoning, tool_calls.into_values().collect()));
            }
            let Ok(value) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            let Some(delta) = value
                .get("choices")
                .and_then(Value::as_array)
                .and_then(|choices| choices.first())
                .and_then(|choice| choice.get("delta"))
            else {
                continue;
            };

            let content_delta = delta
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let reasoning_delta = delta
                .get("reasoning_content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !content_delta.is_empty() {
                content.push_str(content_delta);
            }
            if !reasoning_delta.is_empty() {
                reasoning.push_str(reasoning_delta);
            }
            if !content_delta.is_empty() || !reasoning_delta.is_empty() {
                let _ = tx.send(ChatEvent::Delta {
                    content: content_delta.to_string(),
                    reasoning: reasoning_delta.to_string(),
                });
            }

            if let Some(items) = delta.get("tool_calls").and_then(Value::as_array) {
                for item in items {
                    let index = item.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let entry = tool_calls.entry(index).or_insert_with(|| ToolCall {
                        id: String::new(),
                        name: String::new(),
                        arguments: String::new(),
                    });
                    if let Some(id) = item.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry.id = id.to_string();
                        }
                    }
                    if let Some(function) = item.get("function") {
                        if let Some(name) = function.get("name").and_then(Value::as_str) {
                            if !name.is_empty() {
                                entry.name = name.to_string();
                            }
                        }
                        if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                            entry.arguments.push_str(arguments);
                        }
                    }
                }
            }
        }
    }

    Ok((content, reasoning, tool_calls.into_values().collect()))
}
