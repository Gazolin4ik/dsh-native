use std::env;

use dsh_host::{ApiMessage, ChatEvent, discover_llm_config, run_turn};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = discover_llm_config()?;
    let client = reqwest::Client::new();
    let mut messages = vec![ApiMessage::user(
        "Проверь содержимое папки dist через инструмент pwsh и скажи, что там.",
    )];
    let cwd = env::current_dir()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        run_turn(&client, &config, &mut messages, &cwd, tx).await
    });

    while let Some(event) = rx.recv().await {
        match &event {
            ChatEvent::Delta { content, reasoning } => {
                println!("DELTA content={content:?} reasoning={reasoning:?}");
            }
            ChatEvent::ToolCalls(calls) => {
                println!("TOOL_CALLS {calls:?}");
            }
            ChatEvent::ToolResult { call, output } => {
                println!("TOOL_RESULT {} => {}", call.name, output);
            }
            ChatEvent::Done => {
                println!("DONE");
                break;
            }
            ChatEvent::Error(error) => {
                println!("ERROR {error}");
                break;
            }
        }
    }
    task.await??;
    Ok(())
}
