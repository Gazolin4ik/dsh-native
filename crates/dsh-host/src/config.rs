use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_yaml::Value;

/// Resolved OpenAI-compatible provider configuration.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    pub reasoning_effort: Option<String>,
}

/// Read the active model/provider from the DSH profile, resolve the API key
/// from the environment or `.credentials.yaml`, and return a ready config.
pub fn discover_llm_config() -> Result<LlmConfig> {
    let harness_dir = harness_dir();
    let profile_dir = env::var_os("DSH_PROFILE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| harness_dir.join("profiles").join("desktop"));
    let patch_path = profile_dir.join("cordis.patch.yml");
    let patch_text = fs::read_to_string(&patch_path)
        .with_context(|| format!("reading {}", patch_path.display()))?;
    let root: Value = serde_yaml::from_str(&patch_text)
        .with_context(|| format!("parsing {}", patch_path.display()))?;
    let entries = root
        .as_sequence()
        .ok_or_else(|| anyhow!("cordis.patch.yml is not a YAML sequence"))?;

    let mut selected_provider: Option<String> = None;
    let mut selected_model: Option<String> = None;
    let mut reasoning_effort: Option<String> = None;

    for entry in entries {
        let id = entry.get("id").and_then(Value::as_str);
        if id == Some("agent-default-model") {
            if let Some(config) = entry.get("config") {
                selected_provider = config
                    .get("provider")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                selected_model = config
                    .get("model")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                reasoning_effort = config
                    .get("reasoningEffort")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
            }
        }
    }

    let llm_entry = entries
        .iter()
        .find(|entry| {
            entry.get("id").and_then(Value::as_str) == Some("llm-pi-ai")
                || entry.get("name").and_then(Value::as_str)
                    == Some("@deepseek-ai/dsh-llm-pi-ai")
        })
        .ok_or_else(|| anyhow!("llm-pi-ai provider entry not found in cordis.patch.yml"))?;
    let providers = llm_entry
        .get("config")
        .and_then(|config| config.get("providers"))
        .ok_or_else(|| anyhow!("providers map not found in llm-pi-ai config"))?;

    let provider_name = selected_provider.unwrap_or_else(|| "compute-cheap".to_string());
    let provider = providers
        .get(&provider_name)
        .ok_or_else(|| anyhow!("provider '{provider_name}' not found in cordis.patch.yml"))?;
    let api = provider
        .get("api")
        .and_then(Value::as_str)
        .unwrap_or("openai-completions");
    if api != "openai-completions" {
        return Err(anyhow!(
            "provider '{provider_name}' uses unsupported API '{api}' (expected openai-completions)"
        ));
    }
    let base_url = provider
        .get("baseURL")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("baseURL missing for provider '{provider_name}'"))?
        .trim_end_matches('/')
        .to_string();
    let api_key_env = provider
        .get("apiKeyEnv")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("apiKeyEnv missing for provider '{provider_name}'"))?;
    let api_key = env::var(api_key_env)
        .ok()
        .filter(|key| !key.trim().is_empty())
        .or_else(|| read_credential_ref(&harness_dir, api_key_env))
        .ok_or_else(|| {
            anyhow!("API key '{api_key_env}' not found in environment or .credentials.yaml")
        })?;

    let model = selected_model
        .or_else(|| {
            provider
                .get("models")
                .and_then(Value::as_sequence)
                .and_then(|models| models.first())
                .and_then(|model| model.get("id"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .ok_or_else(|| anyhow!("model not specified for provider '{provider_name}'"))?;

    Ok(LlmConfig {
        provider: provider_name,
        model,
        base_url,
        api_key,
        reasoning_effort,
    })
}

fn harness_dir() -> PathBuf {
    env::var_os("DSH_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let appdata = env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            appdata.join("dsh-desktop").join("harness")
        })
}

fn read_credential_ref(harness_dir: &Path, name: &str) -> Option<String> {
    let path = harness_dir.join(".credentials.yaml");
    let text = fs::read_to_string(path).ok()?;
    let root: Value = serde_yaml::from_str(&text).ok()?;
    root.get("refs")
        .and_then(|refs| refs.get(name))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}
