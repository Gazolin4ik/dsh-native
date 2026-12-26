//! Native Rust core for DeepSeek Harness.
//!
//! The first milestone reads the existing DSH v4 session store directly:
//! projection-cache metadata for the session list and zstd-compressed JSONL
//! event streams for the conversation itself.

pub mod session;
pub mod workspace;

pub use session::{
    ChatMessage, DshPaths, MessageBlock, Role, Session, SessionSummary,
    append_turn, create_session, load_session, load_session_summaries,
};
pub use workspace::{WorkspaceInfo, WorkspaceRegistry, load_workspace_registry};
