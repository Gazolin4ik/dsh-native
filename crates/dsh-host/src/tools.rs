use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::process::Command;

use crate::client::ToolCall;

/// Tool definitions exposed to the model. The first Rust-host milestone
/// provides a PowerShell runner plus small native file helpers.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "pwsh",
                "description": "Run a PowerShell command in the session working directory and return stdout/stderr.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "PowerShell command to run" },
                        "description": { "type": "string", "description": "Short description of what the command does" }
                    },
                    "required": ["command"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a UTF-8 text file. Relative paths are resolved against the session working directory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "File path to read" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Write UTF-8 text to a file, creating parent directories if needed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "File path to write" },
                        "content": { "type": "string", "description": "Complete file content" }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_dir",
                "description": "List entries in a directory. Relative paths are resolved against the session working directory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Directory path, defaults to the session working directory" }
                    }
                }
            }
        }),
    ]
}

/// Execute one model tool call and return a text result for the next LLM turn.
pub async fn execute_tool(call: &ToolCall, cwd: &Path) -> String {
    let arguments: Value = match serde_json::from_str(&call.arguments) {
        Ok(value) => value,
        Err(err) => return format!("error: invalid JSON arguments for '{}': {err}", call.name),
    };

    match call.name.as_str() {
        "pwsh" => run_pwsh(&arguments, cwd).await,
        "read_file" => read_file(&arguments, cwd),
        "write_file" => write_file(&arguments, cwd),
        "list_dir" => list_dir(&arguments, cwd),
        other => format!("error: unknown tool '{other}'"),
    }
}

async fn run_pwsh(arguments: &Value, cwd: &Path) -> String {
    let Some(command) = arguments.get("command").and_then(Value::as_str) else {
        return "error: pwsh requires a 'command' string".to_string();
    };
    let child = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", command])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    match tokio::time::timeout(Duration::from_secs(120), child).await {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            format!(
                "exit_code: {}\nstdout:\n{}\nstderr:\n{}",
                output.status.code().unwrap_or(-1),
                truncate(&stdout, 12_000),
                truncate(&stderr, 4_000),
            )
        }
        Ok(Err(err)) => format!("error: failed to start powershell.exe: {err}"),
        Err(_) => "error: pwsh command timed out after 120 seconds".to_string(),
    }
}

fn read_file(arguments: &Value, cwd: &Path) -> String {
    let Some(path) = arguments.get("path").and_then(Value::as_str) else {
        return "error: read_file requires a 'path' string".to_string();
    };
    let path = resolve_path(cwd, path);
    match fs::read_to_string(&path) {
        Ok(text) => truncate(&text, 16_000),
        Err(err) => format!("error: reading {}: {err}", path.display()),
    }
}

fn write_file(arguments: &Value, cwd: &Path) -> String {
    let Some(path) = arguments.get("path").and_then(Value::as_str) else {
        return "error: write_file requires a 'path' string".to_string();
    };
    let Some(content) = arguments.get("content").and_then(Value::as_str) else {
        return "error: write_file requires a 'content' string".to_string();
    };
    let path = resolve_path(cwd, path);
    if let Some(parent) = path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            return format!("error: creating {}: {err}", parent.display());
        }
    }
    match fs::write(&path, content) {
        Ok(()) => format!("wrote {} bytes to {}", content.len(), path.display()),
        Err(err) => format!("error: writing {}: {err}", path.display()),
    }
}

fn list_dir(arguments: &Value, cwd: &Path) -> String {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .map(|path| resolve_path(cwd, path))
        .unwrap_or_else(|| cwd.to_path_buf());
    let entries = match fs::read_dir(&path) {
        Ok(entries) => entries,
        Err(err) => return format!("error: listing {}: {err}", path.display()),
    };
    let mut lines = Vec::new();
    for entry in entries.flatten() {
        let kind = if entry.path().is_dir() { "dir " } else { "file" };
        lines.push(format!("{kind} {}", entry.file_name().to_string_lossy()));
    }
    lines.sort();
    truncate(&lines.join("\n"), 8_000)
}

fn resolve_path(cwd: &Path, path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        cwd.join(candidate)
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str(&format!("\n… truncated {} chars", count - max_chars));
    out
}
