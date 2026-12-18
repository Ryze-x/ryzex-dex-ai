use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedToolView {
    pub tool: String,
    pub label: String,
    pub config_path: String,
    pub configured: bool,
    pub base_url: String,
    pub masked_key: String,
    pub model: String,
    pub has_backup: bool,
}

fn backup_once(path: &Path) {
    if !path.is_file() {
        return;
    }
    let bak = PathBuf::from(format!("{}.bak-ryzex", path.display()));
    if !bak.exists() {
        let _ = std::fs::copy(path, bak);
    }
}

fn restore_backup(path: &Path) -> bool {
    let bak = PathBuf::from(format!("{}.bak-ryzex", path.display()));
    if bak.is_file() {
        if std::fs::copy(&bak, path).is_ok() {
            let _ = std::fs::remove_file(&bak);
            return true;
        }
    }
    false
}

fn has_backup_file(path: &Path) -> bool {
    PathBuf::from(format!("{}.bak-ryzex", path.display())).is_file()
}

pub fn default_home_dir() -> Result<PathBuf> {
    dirs::home_dir().ok_or_else(|| anyhow!("could not determine user home directory"))
}

pub fn tool_config_path(home: &Path, tool: &str) -> Result<PathBuf> {
    match tool {
        "claude" => Ok(home.join(".claude").join("settings.json")),
        "codex" => Ok(home.join(".codex").join("config.toml")),
        "opencode" => Ok(home.join(".config").join("opencode").join("opencode.json")),
        other => Err(anyhow!(
            "unsupported tool '{other}' (supported: claude, codex, opencode)"
        )),
    }
}

pub fn connect_tool_in_home(
    home: &Path,
    tool: &str,
    gateway_base_url: &str,
    api_key: &str,
    model_override: Option<&str>,
) -> Result<ConnectedToolView> {
    let base_root = gateway_base_url.trim().trim_end_matches('/');
    let base_v1 = if base_root.ends_with("/v1") {
        base_root.to_string()
    } else {
        format!("{base_root}/v1")
    };
    let path = tool_config_path(home, tool)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    backup_once(&path);

    match tool {
        "claude" => {
            let mut doc: Value = if path.is_file() {
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}))
            } else {
                json!({})
            };
            if !doc.is_object() {
                doc = json!({});
            }
            let env_obj = doc
                .as_object_mut()
                .unwrap()
                .entry("env")
                .or_insert_with(|| json!({}));
            if !env_obj.is_object() {
                *env_obj = json!({});
            }
            let env_map = env_obj.as_object_mut().unwrap();
            // Claude Code appends /v1/messages on top of ANTHROPIC_BASE_URL
            env_map.insert("ANTHROPIC_BASE_URL".into(), json!(base_root));
            env_map.insert("ANTHROPIC_AUTH_TOKEN".into(), json!(api_key));
            if let Some(m) = model_override.map(str::trim).filter(|s| !s.is_empty()) {
                env_map.insert("ANTHROPIC_MODEL".into(), json!(m));
            }
            std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
        }
        "codex" => {
            let mdl = model_override
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("cli_codex/gpt-5.3-codex");
            let toml = format!(
                "# Managed by Ryzex DEX AI Router\n\
                 model_provider = \"ryzex\"\n\
                 model = \"{mdl}\"\n\n\
                 [model_providers.ryzex]\n\
                 name = \"Ryzex Local Gateway\"\n\
                 base_url = \"{base_v1}\"\n\
                 env_key = \"RYZEX_GATEWAY_KEY\"\n\
                 wire_api = \"responses\"\n"
            );
            std::fs::write(&path, toml)?;
            let auth_path = home.join(".codex").join("auth.json");
            backup_once(&auth_path);
            let mut auth_doc: Value = if auth_path.is_file() {
                std::fs::read_to_string(&auth_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}))
            } else {
                json!({})
            };
            if let Some(obj) = auth_doc.as_object_mut() {
                obj.insert("OPENAI_API_KEY".into(), json!(api_key));
                obj.insert("RYZEX_GATEWAY_KEY".into(), json!(api_key));
            }
            std::fs::write(&auth_path, serde_json::to_string_pretty(&auth_doc)?)?;
        }
        "opencode" => {
            let mut doc: Value = if path.is_file() {
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}))
            } else {
                json!({})
            };
            if !doc.is_object() {
                doc = json!({});
            }
            let mdl = model_override
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("combo/default");
            let root = doc.as_object_mut().unwrap();
            let provs = root.entry("provider").or_insert_with(|| json!({}));
            if !provs.is_object() {
                *provs = json!({});
            }
            provs.as_object_mut().unwrap().insert(
                "ryzex".into(),
                json!({
                    "npm": "@ai-sdk/openai-compatible",
                    "name": "Ryzex Local Gateway",
                    "options": {
                        "baseURL": base_v1,
                        "apiKey": api_key
                    },
                    "models": {
                        mdl: { "name": mdl }
                    }
                }),
            );
            root.insert("model".into(), json!(format!("ryzex/{mdl}")));
            std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
        }
        _ => return Err(anyhow!("unsupported tool: {tool}")),
    }

    inspect_tool_in_home(home, tool)
}

pub fn reset_tool_in_home(home: &Path, tool: &str) -> Result<bool> {
    let path = tool_config_path(home, tool)?;
    let restored = restore_backup(&path);
    if tool == "codex" {
        let auth = home.join(".codex").join("auth.json");
        let _ = restore_backup(&auth);
    }
    if restored {
        return Ok(true);
    }
    // No backup existed: scrub ryzex keys cleanly
    match tool {
        "claude" if path.is_file() => {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(mut doc) = serde_json::from_str::<Value>(&raw) {
                    if let Some(env) = doc.get_mut("env").and_then(|v| v.as_object_mut()) {
                        env.remove("ANTHROPIC_BASE_URL");
                        env.remove("ANTHROPIC_AUTH_TOKEN");
                        env.remove("ANTHROPIC_MODEL");
                        std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
                        return Ok(true);
                    }
                }
            }
        }
        "opencode" if path.is_file() => {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(mut doc) = serde_json::from_str::<Value>(&raw) {
                    if let Some(provs) = doc.get_mut("provider").and_then(|v| v.as_object_mut()) {
                        provs.remove("ryzex");
                    }
                    std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
                    return Ok(true);
                }
            }
        }
        _ => {}
    }
    Ok(false)
}

pub fn inspect_tool_in_home(home: &Path, tool: &str) -> Result<ConnectedToolView> {
    let path = tool_config_path(home, tool)?;
    let label = match tool {
        "claude" => "Claude Code",
        "codex" => "OpenAI Codex CLI",
        "opencode" => "OpenCode CLI",
        _ => tool,
    }
    .to_string();
    let has_backup = has_backup_file(&path);
    let mut configured = false;
    let mut base_url = String::new();
    let mut masked_key = String::new();
    let mut model = String::new();

    if path.is_file() {
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        match tool {
            "claude" => {
                if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
                    base_url = doc["env"]["ANTHROPIC_BASE_URL"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    let k = doc["env"]["ANTHROPIC_AUTH_TOKEN"].as_str().unwrap_or("");
                    masked_key = crate::vault::mask_secret(k);
                    model = doc["env"]["ANTHROPIC_MODEL"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    configured = !base_url.is_empty();
                }
            }
            "codex" => {
                for line in raw.lines() {
                    let t = line.trim();
                    if let Some(rest) = t.strip_prefix("base_url") {
                        if let Some((_, val)) = rest.split_once('=') {
                            base_url = val.trim().trim_matches('"').to_string();
                        }
                    } else if let Some(rest) = t.strip_prefix("model") {
                        if !rest.starts_with('_') {
                            if let Some((_, val)) = rest.split_once('=') {
                                model = val.trim().trim_matches('"').to_string();
                            }
                        }
                    }
                }
                let auth_path = home.join(".codex").join("auth.json");
                if let Ok(araw) = std::fs::read_to_string(&auth_path) {
                    if let Ok(adoc) = serde_json::from_str::<Value>(&araw) {
                        let k = adoc["RYZEX_GATEWAY_KEY"]
                            .as_str()
                            .or_else(|| adoc["OPENAI_API_KEY"].as_str())
                            .unwrap_or("");
                        masked_key = crate::vault::mask_secret(k);
                    }
                }
                configured = raw.contains("model_provider = \"ryzex\"") || !base_url.is_empty();
            }
            "opencode" => {
                if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
                    if let Some(ryz) = doc["provider"].get("ryzex") {
                        base_url = ryz["options"]["baseURL"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let k = ryz["options"]["apiKey"].as_str().unwrap_or("");
                        masked_key = crate::vault::mask_secret(k);
                        configured = !base_url.is_empty();
                    }
                    model = doc["model"].as_str().unwrap_or("").to_string();
                }
            }
            _ => {}
        }
    }

    Ok(ConnectedToolView {
        tool: tool.to_string(),
        label,
        config_path: path.to_string_lossy().to_string(),
        configured,
        base_url,
        masked_key,
        model,
        has_backup,
    })
}

pub fn inspect_all_tools_in_home(home: &Path) -> Vec<ConnectedToolView> {
    ["claude", "codex", "opencode"]
        .iter()
        .filter_map(|t| inspect_tool_in_home(home, t).ok())
        .collect()
}
