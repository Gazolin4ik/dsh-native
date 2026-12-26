//! Rust host for DSH Native.
//!
//! The first host milestone resolves the active LLM provider from the DSH
//! profile and streams OpenAI-compatible chat completions.

pub mod client;
pub mod config;
pub mod tools;

pub use client::{ApiMessage, ChatEvent, ToolCall, run_turn};
pub use config::{LlmConfig, discover_llm_config};
