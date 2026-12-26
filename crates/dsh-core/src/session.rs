use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub use crate::workspace::DshPaths;

/// Lightweight session metadata shown in the session list.
#[derive(Debug, Clone)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub turns: u64,
    pub steps: u64,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub blank: bool,
    pub file_path: PathBuf,
}

/// A fully loaded conversation.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub agent_preset: Option<String>,
    pub provider: Option<String>,
    pub file_path: PathBuf,
    pub last_seq: Option<u64>,
    pub last_turn: u64,
    pub turns: u64,
    pub steps: u64,
    pub total_tokens: Option<u64>,
    pub cache_hit_pct: Option<u8>,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Tool,
    System,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: String,
    pub role: Role,
    pub time_ms: i64,
    pub turn: Option<u64>,
    pub step: Option<u64>,
    pub usage_tokens: Option<u64>,
    pub blocks: Vec<MessageBlock>,
}

#[derive(Debug, Clone)]
pub enum MessageBlock {
    Text(String),
    Reasoning(String),
    ToolCall {
        id: String,
        name: String,
        arguments: String,
    },
    ToolResult {
        call_id: String,
        name: Option<String>,
        text: String,
    },
}

#[derive(Debug, Deserialize)]
struct ProjectionFile {
    #[allow(dead_code)]
    version: Option<u32>,
    record: ProjectionRecord,
}

#[derive(Debug, Deserialize)]
struct ProjectionRecord {
    identity: ProjectionIdentity,
    rows: HashMap<String, ProjectionRow>,
}

#[derive(Debug, Deserialize)]
struct ProjectionIdentity {
    #[serde(rename = "createdAt")]
    created_at: i64,
    cwd: String,
}

#[derive(Debug, Deserialize)]
struct ProjectionRow {
    val: Value,
}

/// Load the session list from DSH's projection cache. This avoids
/// decompressing every JSONL stream just to show the sidebar.
pub fn load_session_summaries(paths: &DshPaths) -> Result<Vec<SessionSummary>> {
    let session_files = find_session_files(&paths.sessions_dir)?;
    let cache_files = read_dir_json_files(&paths.projection_cache_dir)?;

    let mut summaries = Vec::with_capacity(cache_files.len());
    for cache_path in cache_files {
        let Some(id) = cache_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(session_file) = session_files.get(id) else {
            continue;
        };

        let raw = match fs::read_to_string(&cache_path) {
            Ok(raw) => raw,
            Err(_) => continue,
        };
        let parsed: ProjectionFile = match serde_json::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(_) => continue,
        };

        let rows = &parsed.record.rows;
        let title = rows
            .get("title")
            .and_then(|row| row.val.as_str())
            .filter(|title| !title.trim().is_empty())
            .unwrap_or("Без названия")
            .to_string();

        let list_meta = rows.get("sessionListMetadata").map(|row| &row.val);
        let blank = list_meta
            .and_then(|v| v.get("blank"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let last_prompt_at = list_meta
            .and_then(|v| v.get("lastPromptAt"))
            .and_then(Value::as_i64);

        let stats = rows.get("sessionStats").map(|row| &row.val);
        let turns = stats
            .and_then(|v| v.get("turns"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let steps = stats
            .and_then(|v| v.get("steps"))
            .and_then(Value::as_u64)
            .unwrap_or(0);

        let model_selection = rows
            .get("modelSelection")
            .and_then(|row| row.val.get("lastUsed"));
        let model = model_selection
            .and_then(|v| v.get("model"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let provider = model_selection
            .and_then(|v| v.get("provider"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        let cwd = rows
            .get("workingDirectory")
            .and_then(|row| row.val.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&parsed.record.identity.cwd));

        let updated_at_ms = last_prompt_at
            .unwrap_or(parsed.record.identity.created_at)
            .max(parsed.record.identity.created_at);

        summaries.push(SessionSummary {
            id: id.to_string(),
            title,
            cwd,
            created_at_ms: parsed.record.identity.created_at,
            updated_at_ms,
            turns,
            steps,
            model,
            provider,
            blank,
            file_path: session_file.clone(),
        });
    }

    summaries.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
    Ok(summaries)
}

/// Load one full session from its compressed JSONL stream.
pub fn load_session(summary: &SessionSummary) -> Result<Session> {
    let bytes = fs::read(&summary.file_path)
        .with_context(|| format!("reading {}", summary.file_path.display()))?;
    let decompressed = decode_zstd_frames(&bytes)?;

    let mut session = Session {
        id: summary.id.clone(),
        title: summary.title.clone(),
        cwd: summary.cwd.clone(),
        created_at_ms: summary.created_at_ms,
        updated_at_ms: summary.updated_at_ms,
        agent_preset: None,
        provider: summary.provider.clone(),
        file_path: summary.file_path.clone(),
        last_seq: None,
        last_turn: 0,
        turns: summary.turns,
        steps: summary.steps,
        total_tokens: None,
        cache_hit_pct: None,
        messages: Vec::new(),
    };

    let mut tool_names: HashMap<String, String> = HashMap::new();
    let mut seq_id: u64 = 0;
    let mut sum_total_tokens: u64 = 0;
    let mut sum_input_tokens: u64 = 0;
    let mut sum_cache_read: u64 = 0;
    let mut has_usage = false;

    for line in decompressed.split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(kind) = record.get("type").and_then(Value::as_str) else {
            continue;
        };
        let data = record.get("data").unwrap_or(&Value::Null);
        let time_ms = record.get("time").and_then(Value::as_i64).unwrap_or(0);
        if let Some(seq) = record.get("seq").and_then(Value::as_u64) {
            session.last_seq = Some(session.last_seq.map_or(seq, |last| last.max(seq)));
        }
        if matches!(kind, "turn/start" | "turn/end") {
            if let Some(turn) = data.get("turn").and_then(Value::as_u64) {
                session.last_turn = session.last_turn.max(turn);
            }
        }

        match kind {
            "session" => {
                if let Some(id) = record.get("id").and_then(Value::as_str) {
                    session.id = id.to_string();
                }
                if let Some(cwd) = record.get("cwd").and_then(Value::as_str) {
                    session.cwd = PathBuf::from(cwd);
                }
                if let Some(created) = record.get("createdAt").and_then(Value::as_i64) {
                    session.created_at_ms = created;
                }
                session.agent_preset = record
                    .get("agentPreset")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
            }
            "session/title" => {
                if session.title == "Новая сессия" || session.title.trim().is_empty() {
                    if let Some(title) = data.get("title").and_then(Value::as_str) {
                        if !title.trim().is_empty() {
                            session.title = title.to_string();
                        }
                    }
                }
            }
            "user/message" => {
                let blocks = parse_content_blocks(data.get("content"));
                if !blocks.is_empty() {
                    seq_id += 1;
                    session.messages.push(ChatMessage {
                        id: data
                            .get("id")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| format!("user-{seq_id}")),
                        role: Role::User,
                        time_ms,
                        turn: None,
                        step: None,
                        usage_tokens: None,
                        blocks,
                    });
                }
            }
            "assistant/message" => {
                let message = data.get("message").unwrap_or(&Value::Null);
                let blocks = parse_content_blocks(message.get("content"));
                for block in &blocks {
                    if let MessageBlock::ToolCall { id, name, .. } = block {
                        if !id.is_empty() {
                            tool_names.insert(id.clone(), name.clone());
                        }
                    }
                }
                let (usage_total, usage_input, usage_cache) =
                    extract_usage(data.get("usage"));
                if let Some(t) = usage_total {
                    sum_total_tokens = sum_total_tokens.saturating_add(t);
                    has_usage = true;
                }
                if let Some(i) = usage_input {
                    sum_input_tokens = sum_input_tokens.saturating_add(i);
                }
                if let Some(c) = usage_cache {
                    sum_cache_read = sum_cache_read.saturating_add(c);
                }
                if !blocks.is_empty() {
                    seq_id += 1;
                    session.messages.push(ChatMessage {
                        id: format!("assistant-{seq_id}"),
                        role: Role::Assistant,
                        time_ms,
                        turn: data.get("turn").and_then(Value::as_u64),
                        step: data.get("step").and_then(Value::as_u64),
                        usage_tokens: usage_total,
                        blocks,
                    });
                }
            }
            "tool/result" => {
                let message = data.get("message").unwrap_or(&Value::Null);
                let call_id = message
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let text = content_text(message.get("content"));
                if !text.trim().is_empty() {
                    seq_id += 1;
                    session.messages.push(ChatMessage {
                        id: format!("tool-{seq_id}"),
                        role: Role::Tool,
                        time_ms,
                        turn: data.get("turn").and_then(Value::as_u64),
                        step: data.get("step").and_then(Value::as_u64),
                        usage_tokens: None,
                        blocks: vec![MessageBlock::ToolResult {
                            name: tool_names.get(&call_id).cloned(),
                            call_id,
                            text,
                        }],
                    });
                }
            }
            _ => {}
        }
    }

    session.turns = session.turns.max(session.last_turn);
    if has_usage && sum_total_tokens > 0 {
        session.total_tokens = Some(sum_total_tokens);
    }
    if sum_input_tokens > 0 && sum_cache_read > 0 {
        let pct = ((sum_cache_read as f64 / sum_input_tokens as f64) * 100.0)
            .clamp(0.0, 100.0)
            .round() as u8;
        session.cache_hit_pct = Some(pct);
    }

    Ok(session)
}

/// DSH appends one zstd frame per write, so a session file is a stream of
/// concatenated frames. `StreamingDecoder` stops after the first frame; the
/// lower-level `FrameDecoder` can decode all of them.
fn decode_zstd_frames(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut capacity = bytes.len().saturating_mul(8).max(64 * 1024);
    loop {
        let mut output = Vec::with_capacity(capacity);
        let mut decoder = ruzstd::decoding::FrameDecoder::new();
        match decoder.decode_all_to_vec(bytes, &mut output) {
            Ok(()) => return Ok(output),
            Err(ruzstd::decoding::errors::FrameDecoderError::TargetTooSmall) => {
                capacity = capacity.saturating_mul(2);
            }
            Err(err) => {
                return Err(anyhow!("decompressing session JSONL: {err:?}"));
            }
        }
    }
}

fn parse_content_blocks(content: Option<&Value>) -> Vec<MessageBlock> {
    let Some(items) = content.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut blocks = Vec::new();
    for item in items {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "text" => {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        blocks.push(MessageBlock::Text(text.to_string()));
                    }
                }
            }
            "reasoning" => {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        blocks.push(MessageBlock::Reasoning(text.to_string()));
                    }
                }
            }
            "tool-call" => {
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string();
                let arguments = match item.get("arguments") {
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                blocks.push(MessageBlock::ToolCall {
                    id,
                    name,
                    arguments,
                });
            }
            _ => {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        blocks.push(MessageBlock::Text(text.to_string()));
                    }
                }
            }
        }
    }
    blocks
}

fn content_text(content: Option<&Value>) -> String {
    let Some(items) = content.and_then(Value::as_array) else {
        return String::new();
    };
    let mut parts = Vec::new();
    for item in items {
        if let Some(text) = item.get("text").and_then(Value::as_str) {
            parts.push(text);
        }
    }
    parts.join("\n")
}

fn find_session_files(sessions_dir: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut result = HashMap::new();
    visit_dir(sessions_dir, &mut |path| {
        if path.file_name().and_then(|s| s.to_str()) == Some("session.v4.jsonl.zstd") {
            if let Some(id) = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
            {
                result.insert(id.to_string(), path.to_path_buf());
            }
        }
    })?;
    Ok(result)
}

fn read_dir_json_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut result = Vec::new();
    let entries = fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            result.push(path);
        }
    }
    Ok(result)
}

fn visit_dir(dir: &Path, visitor: &mut impl FnMut(&Path)) -> Result<()> {
    let entries = fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_dir(&path, visitor)?;
        } else {
            visitor(&path);
        }
    }
    Ok(())
}

/// Create a new DSH v4 session in the workspace, register it in `workspace.json`
/// and write a minimal projection-cache entry so DSH Native can list it.
pub fn create_session(
    paths: &DshPaths,
    workspace_path: &Path,
    provider: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
) -> Result<SessionSummary> {
    let now = now_ms();
    let id = format!("session-{}", Uuid::new_v4());
    let workspace_dir = paths
        .sessions_dir
        .join(encode_workspace_dir(workspace_path));
    let session_dir = workspace_dir.join(&id);
    fs::create_dir_all(&session_dir)
        .with_context(|| format!("creating {}", session_dir.display()))?;
    let file_path = session_dir.join("session.v4.jsonl.zstd");

    let header = json!({
        "type": "session",
        "version": 4,
        "id": id,
        "createdAt": now,
        "cwd": workspace_path,
        "isSeeded": false,
        "delegationDepth": 0,
        "agentPreset": "standard"
    });
    let title_event = json!({
        "type": "session/title",
        "seq": 0,
        "time": now,
        "data": { "title": "Новая сессия", "messageSeqs": [], "source": { "kind": "fallback" } }
    });
    let jsonl = format!("{header}\n{title_event}\n");
    let compressed = ruzstd::encoding::compress_to_vec(
        jsonl.as_bytes(),
        ruzstd::encoding::CompressionLevel::Fastest,
    );
    fs::write(&file_path, compressed)
        .with_context(|| format!("writing {}", file_path.display()))?;

    let title = "Новая сессия".to_string();
    let summary = SessionSummary {
        id: id.clone(),
        title: title.clone(),
        cwd: workspace_path.to_path_buf(),
        created_at_ms: now,
        updated_at_ms: now,
        turns: 0,
        steps: 0,
        model: model.map(ToOwned::to_owned),
        provider: provider.map(ToOwned::to_owned),
        blank: true,
        file_path,
    };

    write_projection_cache(
        paths,
        &summary,
        &title,
        now,
        provider.unwrap_or("compute-cheap"),
        model.unwrap_or("unknown"),
        reasoning_effort.unwrap_or("max"),
    )?;
    register_session_in_workspace(paths, workspace_path, &id)?;
    Ok(summary)
}

/// Append a completed turn (user, assistant and tool messages) to the session
/// JSONL stream as one new zstd frame and refresh the projection cache.
pub fn append_turn(session: &mut Session, new_messages: &[ChatMessage]) -> Result<()> {
    if new_messages.is_empty() {
        return Ok(());
    }
    let now = now_ms();
    let turn = session.last_turn + 1;
    let mut seq = session.last_seq.map(|last| last + 1).unwrap_or(0);
    let mut events = Vec::new();
    let derived_title = if session.title == "Новая сессия" || session.title.trim().is_empty() {
        derive_title(new_messages)
    } else {
        None
    };
    if let Some(title) = &derived_title {
        events.push(json!({
            "type": "session/title",
            "seq": seq,
            "time": now,
            "data": { "title": title, "messageSeqs": [], "source": { "kind": "fallback" } }
        }));
        seq += 1;
    }

    events.push(json!({
        "type": "turn/start", "seq": seq, "time": now, "data": { "turn": turn }
    }));
    seq += 1;
    events.push(json!({
        "type": "step/start", "seq": seq, "time": now, "data": { "turn": turn, "step": 1 }
    }));
    seq += 1;

    for message in new_messages {
        match message.role {
            Role::User => {
                events.push(json!({
                    "type": "user/message",
                    "seq": seq,
                    "time": message.time_ms.max(now),
                    "data": {
                        "content": dsh_content(&message.blocks),
                        "source": { "kind": "user" },
                        "role": "user",
                        "id": message.id
                    }
                }));
                seq += 1;
            }
            Role::Assistant => {
                events.push(json!({
                    "type": "assistant/message",
                    "seq": seq,
                    "time": message.time_ms.max(now),
                    "data": {
                        "turn": turn,
                        "step": 1,
                        "message": { "role": "assistant", "content": dsh_content(&message.blocks) },
                        "usage": null,
                        "stream": false
                    }
                }));
                seq += 1;
            }
            Role::Tool => {
                for block in &message.blocks {
                    if let MessageBlock::ToolResult { call_id, text, .. } = block {
                        events.push(json!({
                            "type": "tool/result",
                            "seq": seq,
                            "time": message.time_ms.max(now),
                            "data": {
                                "turn": turn,
                                "step": 1,
                                "message": {
                                    "role": "tool",
                                    "source": { "kind": "tool", "callId": call_id },
                                    "toolCallId": call_id,
                                    "content": [{ "type": "text", "text": text }]
                                }
                            }
                        }));
                        seq += 1;
                    }
                }
            }
            Role::System => {}
        }
    }

    events.push(json!({
        "type": "step/end", "seq": seq, "time": now, "data": { "turn": turn, "step": 1 }
    }));
    seq += 1;
    events.push(json!({
        "type": "turn/end", "seq": seq, "time": now, "data": { "turn": turn, "reason": { "kind": "completed" } }
    }));

    let mut jsonl = String::new();
    for event in &events {
        jsonl.push_str(&serde_json::to_string(event)?);
        jsonl.push('\n');
    }
    let compressed = ruzstd::encoding::compress_to_vec(
        jsonl.as_bytes(),
        ruzstd::encoding::CompressionLevel::Fastest,
    );
    let mut file = OpenOptions::new()
        .append(true)
        .open(&session.file_path)
        .with_context(|| format!("opening {} for append", session.file_path.display()))?;
    file.write_all(&compressed)
        .with_context(|| format!("appending to {}", session.file_path.display()))?;

    session.last_seq = Some(seq);
    session.last_turn = turn;
    session.updated_at_ms = now;

    if let Some(title) = derived_title {
        session.title = title;
    }
    let summary = SessionSummary {
        id: session.id.clone(),
        title: session.title.clone(),
        cwd: session.cwd.clone(),
        created_at_ms: session.created_at_ms,
        updated_at_ms: now,
        turns: turn,
        steps: session.messages.len() as u64 + new_messages.len() as u64,
        model: None,
        provider: session.provider.clone(),
        blank: false,
        file_path: session.file_path.clone(),
    };
    let paths = DshPaths::discover();
    write_projection_cache(
        &paths,
        &summary,
        &session.title,
        now,
        session.provider.as_deref().unwrap_or("compute-cheap"),
        "unknown",
        "max",
    )?;
    Ok(())
}

fn dsh_content(blocks: &[MessageBlock]) -> Vec<Value> {
    let mut content = Vec::new();
    for block in blocks {
        match block {
            MessageBlock::Text(text) => content.push(json!({ "type": "text", "text": text })),
            MessageBlock::Reasoning(text) => {
                content.push(json!({ "type": "reasoning", "text": text }))
            }
            MessageBlock::ToolCall {
                id,
                name,
                arguments,
            } => content.push(json!({
                "type": "tool-call", "id": id, "name": name, "arguments": arguments
            })),
            MessageBlock::ToolResult { text, .. } => {
                content.push(json!({ "type": "text", "text": text }))
            }
        }
    }
    content
}

fn derive_title(messages: &[ChatMessage]) -> Option<String> {
    for message in messages {
        if message.role != Role::User {
            continue;
        }
        for block in &message.blocks {
            if let MessageBlock::Text(text) = block {
                let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !clean.is_empty() {
                    return Some(clean.chars().take(60).collect());
                }
            }
        }
    }
    None
}

fn write_projection_cache(
    paths: &DshPaths,
    summary: &SessionSummary,
    title: &str,
    now: i64,
    provider: &str,
    model: &str,
    reasoning_effort: &str,
) -> Result<()> {
    let cache_dir = &paths.projection_cache_dir;
    fs::create_dir_all(cache_dir).ok();
    let path = cache_dir.join(format!("{}.json", summary.id));
    let mut value: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| {
            json!({
                "version": 7,
                "record": {
                    "identity": {
                        "formatVersion": 4,
                        "createdAt": summary.created_at_ms,
                        "cwd": summary.cwd,
                        "isSeeded": false,
                        "inheritedEventCount": 0
                    },
                    "rows": {}
                }
            })
        });
    let Some(rows) = value
        .get_mut("record")
        .and_then(|record| record.get_mut("rows"))
        .and_then(Value::as_object_mut)
    else {
        return Ok(());
    };
    rows.insert("title".to_string(), json!({ "ver": 1, "seq": 0, "val": title }));
    rows.insert(
        "sessionListMetadata".to_string(),
        json!({ "ver": 1, "seq": 0, "val": { "blank": summary.blank, "lastPromptAt": now } }),
    );
    rows.insert(
        "sessionStats".to_string(),
        json!({ "ver": 1, "seq": 0, "val": { "turns": summary.turns, "steps": summary.steps } }),
    );
    rows.insert(
        "workingDirectory".to_string(),
        json!({ "ver": 3, "seq": 0, "val": summary.cwd }),
    );
    rows.entry("modelSelection".to_string()).or_insert_with(|| {
        json!({
            "ver": 3, "seq": 0,
            "val": {
                "lastUsed": {
                    "provider": provider,
                    "model": model,
                    "reasoningEffort": reasoning_effort
                },
                "pending": null
            }
        })
    });
    fs::write(&path, serde_json::to_string_pretty(&value)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn register_session_in_workspace(paths: &DshPaths, workspace_path: &Path, id: &str) -> Result<()> {
    let path = &paths.workspace_registry;
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut root: Value = serde_json::from_str(&text)?;
    let Some(workspaces) = root
        .get_mut("tables")
        .and_then(|tables| tables.get_mut("workspaces"))
        .and_then(Value::as_object_mut)
    else {
        return Ok(());
    };
    let wanted = workspace_path.to_string_lossy().to_lowercase();
    for workspace in workspaces.values_mut() {
        let matches = workspace
            .get("path")
            .and_then(Value::as_str)
            .map(|path| path.to_lowercase() == wanted)
            .unwrap_or(false);
        if matches {
            if let Some(ids) = workspace.get_mut("sessionIds").and_then(Value::as_array_mut) {
                if !ids.iter().any(|value| value.as_str() == Some(id)) {
                    ids.push(Value::String(id.to_string()));
                }
            }
            break;
        }
    }
    fs::write(path, serde_json::to_string_pretty(&root)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn encode_workspace_dir(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::from("--");
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else if ch.is_ascii() {
            if !out.ends_with('-') {
                out.push('-');
            }
        } else {
            out.push_str(&format!("~{:04X}", ch as u32));
        }
    }
    out.push_str("--");
    out
}

fn extract_usage(usage: Option<&Value>) -> (Option<u64>, Option<u64>, Option<u64>) {
    let Some(u) = usage.filter(|v| v.is_object()) else {
        return (None, None, None);
    };
    let read_u64 = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| u.get(*k).and_then(Value::as_u64))
    };
    let input = read_u64(&["inputTokens", "promptTokens", "input_tokens", "prompt_tokens"]);
    let output = read_u64(&[
        "outputTokens",
        "completionTokens",
        "output_tokens",
        "completion_tokens",
    ]);
    let cache = read_u64(&[
        "cacheReadTokens",
        "cachedTokens",
        "cache_read_input_tokens",
        "prompt_cache_hit_tokens",
    ]);
    let total = read_u64(&["totalTokens", "total_tokens"]).or_else(|| match (input, output) {
        (Some(i), Some(o)) => Some(i.saturating_add(o)),
        (Some(i), None) => Some(i),
        (None, Some(o)) => Some(o),
        (None, None) => None,
    });
    (total, input, cache)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_workspace_dir_like_dsh() {
        let path = Path::new(
            r"C:\Users\zinin\OneDrive\Документы\deepseek-harness\default-workspace",
        );
        assert_eq!(
            encode_workspace_dir(path),
            "--C-Users-zinin-OneDrive-~0414~043E~043A~0443~043C~0435~043D~0442~044B-deepseek-harness-default-workspace--"
        );
    }
}
