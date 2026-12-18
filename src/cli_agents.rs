use crate::ai::summarize_snapshot_for_llm;
use crate::models::{AppSettings, AttachmentItem, ChatSummary};
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn apply_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliAgentStatus {
    pub id: String,              // "cli_claude" | "cli_codex" | "cli_gemini"
    pub name: String,            // Display name
    pub vendor: String,          // "Anthropic" | "OpenAI" | "Google"
    pub binary_name: String,     // "claude" | "codex" | "gemini"
    pub available: bool,
    pub logged_in_hint: bool,    // Heuristic check of local official CLI auth config
    pub binary_path: String,
    pub version: String,
    pub login_command: String,
    pub install_command: String,
    pub models: Vec<String>,
    pub default_model: String,
    pub mcp_supported: bool,
}

pub fn is_cli_agent_provider(provider_id: &str) -> bool {
    matches!(provider_id, "cli_claude" | "cli_codex" | "cli_gemini")
}

struct CliAgentSpec {
    id: &'static str,
    name: &'static str,
    vendor: &'static str,
    binary_name: &'static str,
    login_command: &'static str,
    install_command: &'static str,
    default_model: &'static str,
    models: &'static [&'static str],
    mcp_supported: bool,
}

const CLI_SPECS: &[CliAgentSpec] = &[
    CliAgentSpec {
        id: "cli_claude",
        name: "Claude Code CLI (Pro/Max)",
        vendor: "Anthropic",
        binary_name: "claude",
        login_command: "claude login",
        install_command: "npm i -g @anthropic-ai/claude-code",
        default_model: "sonnet",
        models: &[
            "sonnet",
            "opus",
            "haiku",
            "claude-sonnet-4-5",
            "claude-opus-4-1",
        ],
        mcp_supported: true,
    },
    CliAgentSpec {
        id: "cli_codex",
        name: "OpenAI Codex CLI (Plus/Pro)",
        vendor: "OpenAI",
        binary_name: "codex",
        login_command: "codex login",
        install_command: "npm i -g @openai/codex",
        default_model: "gpt-5.3-codex",
        models: &["gpt-5.3-codex", "gpt-5.2-codex", "gpt-5-mini", "o4-mini"],
        mcp_supported: false,
    },
    CliAgentSpec {
        id: "cli_gemini",
        name: "Gemini CLI (Google Account)",
        vendor: "Google",
        binary_name: "gemini",
        login_command: "gemini",
        install_command: "npm i -g @google/gemini-cli",
        default_model: "gemini-2.5-pro",
        models: &[
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
        ],
        mcp_supported: false,
    },
];

pub fn resolve_cli_binary(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let cands = [
                PathBuf::from(&appdata).join("npm").join(format!("{name}.cmd")),
                PathBuf::from(&appdata).join("npm").join(format!("{name}.exe")),
            ];
            for c in cands {
                if c.is_file() {
                    return Some(c);
                }
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let cands = [
                PathBuf::from(&home).join(".local/bin").join(format!("{name}.exe")),
                PathBuf::from(&home).join(".claude/local").join(format!("{name}.exe")),
                PathBuf::from(&home).join("AppData/Local/Programs").join(name).join(format!("{name}.exe")),
            ];
            for c in cands {
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let exts: &[&str] = if cfg!(windows) {
            &[".exe", ".cmd", ".bat", ""]
        } else {
            &[""]
        };
        for dir in path_var.split(sep) {
            for ext in exts {
                let candidate = Path::new(dir).join(format!("{name}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn build_cli_command(bin: &Path, args: &[String]) -> Command {
    let ext = bin
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut cmd = if cfg!(windows) && (ext == "cmd" || ext == "bat") {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(bin);
        for a in args {
            c.arg(a);
        }
        c
    } else {
        let mut c = Command::new(bin);
        for a in args {
            c.arg(a);
        }
        c
    };
    apply_no_window(&mut cmd);
    cmd
}

fn check_local_auth_hint(agent_id: &str) -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    match agent_id {
        "cli_claude" => {
            home.join(".claude").join(".credentials.json").is_file()
                || home.join(".claude.json").is_file()
        }
        "cli_codex" => {
            home.join(".codex").join("auth.json").is_file()
                || home.join(".codex").join("config.toml").is_file()
        }
        "cli_gemini" => {
            home.join(".gemini").join("oauth_creds.json").is_file()
                || home.join(".gemini").join("settings.json").is_file()
        }
        _ => false,
    }
}

pub async fn probe_all_cli_agents() -> Vec<CliAgentStatus> {
    let mut out = Vec::with_capacity(CLI_SPECS.len());
    for spec in CLI_SPECS {
        let bin = resolve_cli_binary(spec.binary_name);
        let (available, binary_path, version) = if let Some(ref p) = bin {
            let args = vec!["--version".to_string()];
            let ver = match tokio::time::timeout(
                std::time::Duration::from_secs(4),
                build_cli_command(p, &args).output(),
            )
            .await
            {
                Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                _ => String::new(),
            };
            (true, p.to_string_lossy().to_string(), ver)
        } else {
            (false, String::new(), String::new())
        };

        out.push(CliAgentStatus {
            id: spec.id.into(),
            name: spec.name.into(),
            vendor: spec.vendor.into(),
            binary_name: spec.binary_name.into(),
            available,
            logged_in_hint: available && check_local_auth_hint(spec.id),
            binary_path,
            version,
            login_command: spec.login_command.into(),
            install_command: spec.install_command.into(),
            models: spec.models.iter().map(|s| (*s).to_string()).collect(),
            default_model: spec.default_model.into(),
            mcp_supported: spec.mcp_supported,
        });
    }
    out
}

/// Launch a visible interactive terminal window so the user can complete official CLI login
/// (e.g. `claude login`, `codex login`, `gemini`, `opencode auth login`), optionally isolated
/// into a dedicated `profile_dir` so unlimited accounts can be logged in without overwriting each other.
pub fn launch_cli_login_terminal(agent_id: &str) -> Result<String> {
    launch_cli_login_terminal_with_profile(agent_id, None)
}

pub fn apply_cli_profile_env(cmd: &mut Command, agent_id: &str, profile_dir: Option<&Path>) {
    let Some(dir) = profile_dir else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    match agent_id {
        "cli_claude" | "claude" => {
            cmd.env("CLAUDE_CONFIG_DIR", dir);
        }
        "cli_codex" | "codex" => {
            cmd.env("CODEX_HOME", dir);
        }
        "cli_gemini" | "gemini" => {
            cmd.env("GEMINI_CLI_HOME", dir);
        }
        "opencode" => {
            let cfg = dir.join("config");
            let data = dir.join("data");
            let _ = std::fs::create_dir_all(&cfg);
            let _ = std::fs::create_dir_all(&data);
            cmd.env("XDG_CONFIG_HOME", cfg);
            cmd.env("XDG_DATA_HOME", data);
        }
        _ => {}
    }
}

pub fn launch_cli_login_terminal_with_profile(
    agent_id: &str,
    profile_dir: Option<&Path>,
) -> Result<String> {
    let cmd_str = match agent_id {
        "cli_claude" | "claude" => "claude login",
        "cli_codex" | "codex" => "codex login",
        "cli_gemini" | "gemini" => "gemini",
        "opencode" => "opencode auth login",
        other => return Err(anyhow!("unsupported CLI agent id: {other}")),
    };

    #[cfg(windows)]
    {
        let mut ps_script = String::new();
        if let Some(dir) = profile_dir {
            let _ = std::fs::create_dir_all(dir);
            let escaped = dir.to_string_lossy().replace('\'', "''");
            match agent_id {
                "cli_claude" | "claude" => {
                    ps_script.push_str(&format!("$env:CLAUDE_CONFIG_DIR='{escaped}'; "));
                }
                "cli_codex" | "codex" => {
                    ps_script.push_str(&format!("$env:CODEX_HOME='{escaped}'; "));
                }
                "cli_gemini" | "gemini" => {
                    ps_script.push_str(&format!("$env:GEMINI_CLI_HOME='{escaped}'; "));
                }
                "opencode" => {
                    let cfg = dir.join("config");
                    let data = dir.join("data");
                    let _ = std::fs::create_dir_all(&cfg);
                    let _ = std::fs::create_dir_all(&data);
                    let esc_cfg = cfg.to_string_lossy().replace('\'', "''");
                    let esc_data = data.to_string_lossy().replace('\'', "''");
                    ps_script.push_str(&format!(
                        "$env:XDG_CONFIG_HOME='{esc_cfg}'; $env:XDG_DATA_HOME='{esc_data}'; "
                    ));
                }
                _ => {}
            }
            ps_script.push_str(&format!(
                "Write-Host 'Ryzex Isolated Profile: {escaped}' -ForegroundColor Cyan; "
            ));
        }
        ps_script.push_str(cmd_str);

        std::process::Command::new("cmd.exe")
            .args([
                "/C",
                "start",
                "Ryzex CLI Login",
                "powershell.exe",
                "-NoExit",
                "-Command",
                &ps_script,
            ])
            .spawn()
            .with_context(|| format!("failed to open login terminal for `{cmd_str}`"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = (cmd_str, profile_dir);
    }

    Ok(cmd_str.to_string())
}

pub struct CliAgentTurnOutput {
    pub text: String,
    pub usage: Option<Value>,
}

fn build_cli_prompt_bundle(
    state: &AppState,
    settings: &AppSettings,
    chat: &ChatSummary,
    snapshot: Option<&Value>,
    user_prompt: &str,
    attachments: &[AttachmentItem],
    pinned_skill_ids: &[String],
) -> String {
    let mut buf = String::new();
    buf.push_str("# Ryzex DEX AI Runtime Context\n");
    if !settings.custom_system_prompt.trim().is_empty() {
        buf.push_str(settings.custom_system_prompt.trim());
        buf.push_str("\n\n");
    } else {
        buf.push_str("You are an expert Roblox Luau developer inside Ryzex DEX AI Desktop. Reply in Thai (unless the user writes in English), keep answers concise and accurate, and put runnable Luau inside ```lua code fences.\n\n");
    }

    if let Some(ref g) = chat.game {
        buf.push_str(&format!(
            "- Game: {} (PlaceId: {}, GameId: {}, Creator: {})\n",
            g.name, g.place_id, g.game_id, g.creator
        ));
    }
    if let Some(ref p) = chat.player {
        buf.push_str(&format!(
            "- Player: {} (@{}, UserId: {})\n",
            p.display_name, p.username, p.user_id
        ));
    }
    if let Some(ref ws) = chat.workspace_dir {
        if !ws.trim().is_empty() {
            buf.push_str(&format!(
                "- Linked Workspace Folder: {} (policy: {})\n",
                ws.trim(),
                chat.workspace_write_policy
            ));
        }
    }

    if settings.include_snapshot_in_prompt {
        if let Some(snap) = snapshot {
            buf.push_str("\n## DataModel Snapshot Summary\n");
            buf.push_str(&summarize_snapshot_for_llm(snap, 260));
            buf.push('\n');
        }
    }

    let all_skills = state.store.list_skills().unwrap_or_default();
    let active_skills: Vec<_> = all_skills
        .iter()
        .filter(|s| {
            let pinned = pinned_skill_ids
                .iter()
                .any(|pid| pid == &s.id || pid.eq_ignore_ascii_case(s.name.trim()));
            ((s.enabled && s.always_active) || pinned) && !s.content.trim().is_empty()
        })
        .collect();
    if !active_skills.is_empty() {
        buf.push_str("\n## Active Skills\n");
        for sk in active_skills {
            buf.push_str(&format!("### {}\n{}\n\n", sk.name.trim(), sk.content.trim()));
        }
    }

    for att in attachments {
        if att.kind == "code" {
            if let Some(ref txt) = att.content_text {
                buf.push_str(&format!("\n### Attached File: {}\n```\n{}\n```\n", att.name, txt));
            }
        }
    }

    buf.push_str("\n## User Request\n");
    buf.push_str(user_prompt);
    buf
}

#[allow(clippy::too_many_arguments)]
pub async fn run_cli_agent_turn<F>(
    state: &AppState,
    settings: &AppSettings,
    chat: &ChatSummary,
    snapshot: Option<&Value>,
    provider_id: &str,
    model: &str,
    user_prompt: &str,
    attachments: &[AttachmentItem],
    pinned_skill_ids: &[String],
    profile_dir: Option<&Path>,
    cancel: CancellationToken,
    mut on_delta: F,
) -> Result<CliAgentTurnOutput>
where
    F: FnMut(&str),
{
    let spec = CLI_SPECS
        .iter()
        .find(|s| s.id == provider_id)
        .ok_or_else(|| anyhow!("unknown CLI provider: {provider_id}"))?;

    let bin = resolve_cli_binary(spec.binary_name).ok_or_else(|| {
        anyhow!(
            "ไม่พบคำสั่ง `{}` ในเครื่อง (ติดตั้งด้วย `{}` แล้วล็อกอินด้วย `{}`)",
            spec.binary_name,
            spec.install_command,
            spec.login_command
        )
    })?;

    let prompt_text = build_cli_prompt_bundle(
        state,
        settings,
        chat,
        snapshot,
        user_prompt,
        attachments,
        pinned_skill_ids,
    );

    let effective_model = if model.trim().is_empty() {
        spec.default_model
    } else {
        model.trim()
    };

    let mut args: Vec<String> = Vec::new();
    match provider_id {
        "cli_claude" => {
            args.push("-p".into());
            args.push("--output-format".into());
            args.push("stream-json".into());
            args.push("--verbose".into());
            args.push("--model".into());
            args.push(effective_model.into());
            let base_url = state.effective_base_url();
            if let Ok(mcp_cfg) = crate::mcp_server::write_mcp_config_file(
                &state.data_dir,
                &chat.id,
                &base_url,
                &state.api_token,
            ) {
                args.push("--mcp-config".into());
                args.push(mcp_cfg.to_string_lossy().to_string());
            }
            args.push(prompt_text);
        }
        "cli_codex" => {
            args.push("exec".into());
            args.push("--json".into());
            if !effective_model.is_empty() {
                args.push("-m".into());
                args.push(effective_model.into());
            }
            args.push(prompt_text);
        }
        "cli_gemini" => {
            args.push("-p".into());
            args.push(prompt_text);
            args.push("--output-format".into());
            args.push("stream-json".into());
            if !effective_model.is_empty() {
                args.push("-m".into());
                args.push(effective_model.into());
            }
        }
        _ => return Err(anyhow!("unsupported CLI provider: {provider_id}")),
    }

    let mut cmd = build_cli_command(&bin, &args);
    apply_cli_profile_env(&mut cmd, provider_id, profile_dir);
    if let Some(ref ws) = chat.workspace_dir {
        if !ws.trim().is_empty() && Path::new(ws.trim()).is_dir() {
            cmd.current_dir(ws.trim());
        }
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn `{}`", spec.binary_name))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("missing stdout from CLI agent"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow!("missing stderr from CLI agent"))?;

    let stderr_task = tokio::spawn(async move {
        let mut r = BufReader::new(stderr).lines();
        let mut lines = Vec::new();
        while let Ok(Some(l)) = r.next_line().await {
            lines.push(l);
        }
        lines.join("\n")
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut full_text = String::new();
    let mut usage: Option<Value> = None;

    loop {
        let line_opt = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(anyhow!("cancelled"));
            }
            next = reader.next_line() => next.context("failed reading CLI stdout")?,
        };
        let Some(line) = line_opt else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if let Some(piece) = extract_cli_json_text(&v) {
                if !piece.is_empty() {
                    // For final result frames that duplicate streamed text, avoid doubling
                    let is_dup = v["type"].as_str() == Some("result")
                        && !full_text.is_empty()
                        && full_text.contains(piece.trim());
                    if !is_dup {
                        full_text.push_str(&piece);
                        on_delta(&piece);
                    }
                }
            }
            if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
                usage = Some(u.clone());
            }
            if v["type"].as_str() == Some("error") || v["is_error"].as_bool() == Some(true) {
                if let Some(msg) = v["error"]["message"]
                    .as_str()
                    .or_else(|| v["message"].as_str())
                    .or_else(|| v["result"].as_str())
                {
                    if full_text.trim().is_empty() {
                        return Err(anyhow!("{msg}"));
                    }
                }
            }
        } else {
            full_text.push_str(trimmed);
            full_text.push('\n');
            on_delta(trimmed);
            on_delta("\n");
        }
    }

    let status = child.wait().await?;
    let err_text = stderr_task.await.unwrap_or_default();
    if !status.success() && full_text.trim().is_empty() {
        return Err(anyhow!(
            "{} exited with {}: {}",
            spec.binary_name,
            status,
            err_text.trim()
        ));
    }

    Ok(CliAgentTurnOutput {
        text: full_text,
        usage,
    })
}

fn extract_cli_json_text(v: &Value) -> Option<String> {
    let ev_type = v["type"].as_str().unwrap_or("");
    match ev_type {
        // Claude stream-json assistant message or text delta
        "assistant" => {
            if let Some(arr) = v["message"]["content"].as_array() {
                let mut out = String::new();
                for block in arr {
                    if block["type"].as_str() == Some("text") {
                        if let Some(t) = block["text"].as_str() {
                            out.push_str(t);
                        }
                    }
                }
                if !out.is_empty() {
                    return Some(out);
                }
            }
            v["text"].as_str().map(str::to_string)
        }
        "content_block_delta" => v["delta"]["text"].as_str().map(str::to_string),
        "message" => {
            if v["role"].as_str() == Some("assistant") {
                v["content"].as_str().map(str::to_string)
            } else {
                None
            }
        }
        // Codex exec --json item.completed / agent_message
        "item.completed" => {
            if v["item"]["type"].as_str() == Some("agent_message") {
                v["item"]["text"].as_str().map(str::to_string)
            } else {
                None
            }
        }
        "response.output_text.delta" | "text" => v["delta"]
            .as_str()
            .or_else(|| v["text"].as_str())
            .or_else(|| v["part"]["text"].as_str())
            .map(str::to_string),
        "result" => v["result"].as_str().map(str::to_string),
        _ => None,
    }
}
