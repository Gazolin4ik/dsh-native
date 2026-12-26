use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::Value;

/// Locations of the installed DSH Desktop data.
#[derive(Debug, Clone)]
pub struct DshPaths {
    pub harness_dir: PathBuf,
    pub sessions_dir: PathBuf,
    pub projection_cache_dir: PathBuf,
    pub workspace_registry: PathBuf,
}

impl DshPaths {
    /// Resolve the DSH data directory from `DSH_HOME` or the default Desktop
    /// location under `%APPDATA%`.
    pub fn discover() -> Self {
        let harness_dir = std::env::var_os("DSH_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let appdata = std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                appdata.join("dsh-desktop").join("harness")
            });

        Self {
            sessions_dir: harness_dir.join("sessions"),
            projection_cache_dir: harness_dir
                .join("storages")
                .join("session_projcache")
                .join("sessions"),
            workspace_registry: harness_dir
                .join("storages")
                .join("workspace.json"),
            harness_dir,
        }
    }
}

/// Workspace metadata from DSH's `storages/workspace.json`.
#[derive(Debug, Clone)]
pub struct WorkspaceInfo {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub session_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceRegistry {
    pub default_workspace_id: Option<String>,
    pub workspaces: Vec<WorkspaceInfo>,
}

impl WorkspaceRegistry {
    pub fn default_workspace(&self) -> Option<&WorkspaceInfo> {
        self.default_workspace_id
            .as_deref()
            .and_then(|id| self.workspaces.iter().find(|workspace| workspace.id == id))
            .or_else(|| self.workspaces.first())
    }
}

/// Load workspace titles and default workspace from `workspace.json`.
pub fn load_workspace_registry(paths: &DshPaths) -> Result<WorkspaceRegistry> {
    let text = std::fs::read_to_string(&paths.workspace_registry)
        .with_context(|| format!("reading {}", paths.workspace_registry.display()))?;
    let root: Value = serde_json::from_str(&text)?;
    let default_workspace_id = root
        .get("global")
        .and_then(|global| global.get("defaultWorkspaceId"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let mut workspaces = Vec::new();
    if let Some(table) = root
        .get("tables")
        .and_then(|tables| tables.get("workspaces"))
        .and_then(Value::as_object)
    {
        for (id, workspace) in table {
            let Some(path) = workspace.get("path").and_then(Value::as_str) else {
                continue;
            };
            let title = workspace
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| {
                    std::path::Path::new(path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(path)
                })
                .to_string();
            let session_ids = workspace
                .get("sessionIds")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            workspaces.push(WorkspaceInfo {
                id: id.clone(),
                path: PathBuf::from(path),
                title,
                session_ids,
            });
        }
    }
    Ok(WorkspaceRegistry {
        default_workspace_id,
        workspaces,
    })
}
