use crate::ai::summarize_snapshot_for_llm;
use crate::models::{AppSettings, AttachmentItem, ChatSummary, OpenCodeStatus};
use crate::state::{AppState, ManagedOpenCodeServer};
use anyhow::{anyhow, Context, Result};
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

pub fn resolve_opencode_binary(configured: &str) -> Option<PathBuf> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let candidates = [
                PathBuf::from(&appdata).join("npm/node_modules/opencode-ai/bin/opencode.exe"),
                PathBuf::from(&appdata).join("npm/opencode.cmd"),
            ];
            for c in candidates {
                if c.is_file() {
                    return Some(c);
                }
            }
        }
        if let Ok(userprofile) = std::env::var("USERPROFILE") {
            let c = PathBuf::from(userprofile).join(".opencode/bin/opencode.exe");
            if c.is_file() {
                return Some(c);
            }
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let names: &[&str] = if cfg!(windows) {
            &["opencode.exe", "opencode.cmd", "opencode"]
        } else {
            &["opencode"]
        };
        for dir in path_var.split(sep) {
            for name in names {
                let candidate = Path::new(dir).join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn build_opencode_command(bin: &Path, args: &[String]) -> Command {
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

pub async fn probe_opencode_status(state: &AppState) -> OpenCodeStatus {
    let settings = state.store.get_settings().unwrap_or_default();
    let srv_guard = state.opencode_server.lock().await;
    let server_running = srv_guard.is_some();
    let server_url = srv_guard
        .as_ref()
        .map(|s| s.url.clone())
        .unwrap_or_else(|| settings.opencode_server_url.clone());
    drop(srv_guard);

    let Some(bin) = resolve_opencode_binary(&settings.opencode_bin) else {
        return OpenCodeStatus {
            available: false,
            binary_path: String::new(),
            version: String::new(),
            mode: settings.opencode_mode,
            server_running,
            server_url,
            models: vec![],
            error: Some("ไม่พบคำสั่ง opencode ในเครื่อง (ติดตั้งด้วย npm i -g opencode-ai หรือระบุ path ในตั้งค่า)".into()),
        };
    };

    let ver_args = vec!["--version".to_string()];
    let version = match build_opencode_command(&bin, &ver_args).output().await {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => String::new(),
    };

    let cached = state.opencode_models_cache.lock().expect("oc cache").clone();
    let models = if !cached.is_empty() {
        cached
    } else {
        let fresh = fetch_opencode_models(&bin).await.unwrap_or_default();
        if !fresh.is_empty() {
            *state.opencode_models_cache.lock().expect("oc cache") = fresh.clone();
        }
        fresh
    };

    OpenCodeStatus {
        available: true,
        binary_path: bin.to_string_lossy().to_string(),
        version,
        mode: settings.opencode_mode,
        server_running,
        server_url,
        models,
        error: None,
    }
}

pub async fn fetch_opencode_models(bin: &Path) -> Result<Vec<String>> {
    let args = vec!["models".to_string()];
    let out = build_opencode_command(bin, &args)
        .output()
        .await
        .context("failed to execute `opencode models`")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!("opencode models failed: {}", err.trim()));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let models: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.contains('/') && !l.starts_with("INFO") && !l.starts_with("WARN"))
        .map(str::to_string)
        .collect();
    Ok(models)
}

pub async fn start_opencode_server(state: &AppState, port: u16) -> Result<String> {
    let mut guard = state.opencode_server.lock().await;
    if let Some(ref srv) = *guard {
        return Ok(srv.url.clone());
    }
    let settings = state.store.get_settings().unwrap_or_default();
    let bin = resolve_opencode_binary(&settings.opencode_bin)
        .ok_or_else(|| anyhow!("ไม่พบ opencode binary"))?;
    let p = if port == 0 { 4096 } else { port };
    let args = vec![
        "serve".to_string(),
        "--hostname".to_string(),
        "127.0.0.1".to_string(),
        "--port".to_string(),
        p.to_string(),
    ];
    let mut cmd = build_opencode_command(&bin, &args);
    if !settings.opencode_workspace.trim().is_empty() && Path::new(&settings.opencode_workspace).is_dir() {
        cmd.current_dir(&settings.opencode_workspace);
    }
    cmd.stdout(Stdio::null()).stderr(Stdio::null());
    let child = cmd.spawn().context("failed to spawn `opencode serve`")?;
    let url = format!("http://127.0.0.1:{p}");
    *guard = Some(ManagedOpenCodeServer {
        child,
        url: url.clone(),
    });
    Ok(url)
}

pub async fn stop_opencode_server(state: &AppState) -> Result<()> {
    let mut guard = state.opencode_server.lock().await;
    if let Some(mut srv) = guard.take() {
        let _ = srv.child.kill().await;
    }
    Ok(())
}

pub struct OpenCodeTurnOutput {
    pub text: String,
    pub session_id: Option<String>,
    pub usage: Option<Value>,
}

#[allow(clippy::too_many_arguments)]
pub async fn run_opencode_turn<F>(
    state: &AppState,
    settings: &AppSettings,
    chat: &ChatSummary,
    snapshot: Option<&Value>,
    user_prompt: &str,
    attachments: &[AttachmentItem],
    pinned_skill_ids: &[String],
    model: &str,
    profile_dir: Option<&Path>,
    cancel: CancellationToken,
    mut on_delta: F,
) -> Result<OpenCodeTurnOutput>
where
    F: FnMut(&str),
{
    let bin = resolve_opencode_binary(&settings.opencode_bin)
        .ok_or_else(|| anyhow!("ไม่พบ opencode binary ในเครื่อง"))?;

    let ctx_dir = state.data_dir.join("opencode_context");
    std::fs::create_dir_all(&ctx_dir).ok();

    let mut attached_files: Vec<PathBuf> = Vec::new();
    let custom_prompt = settings.custom_system_prompt.trim();
    if !custom_prompt.is_empty() {
        let prompt_path = ctx_dir.join(format!("{}_system_prompt.md", chat.id));
        if std::fs::write(&prompt_path, custom_prompt).is_ok() {
            attached_files.push(prompt_path);
        }
    }
    let all_skills = state.store.list_skills().unwrap_or_default();
    let root_skills: Vec<_> = all_skills
        .iter()
        .filter(|s| {
            let pinned = pinned_skill_ids
                .iter()
                .any(|pid| pid == &s.id || pid.eq_ignore_ascii_case(s.name.trim()));
            (s.enabled || pinned) && !s.content.trim().is_empty()
        })
        .cloned()
        .collect();
    let root_ids: Vec<String> = root_skills.iter().map(|s| s.id.clone()).collect();
    let linked_refs = crate::store::resolve_linked_skills(&root_ids, &all_skills);

    if !root_skills.is_empty() {
        let mut sk_md = String::from("# Enabled Workspace Skills\n");
        for sk in &root_skills {
            sk_md.push_str(&format!("\n## {}\n", sk.name.trim()));
            let child_links: Vec<String> =
                crate::store::resolve_linked_skills(&[sk.id.clone()], &all_skills)
                    .into_iter()
                    .map(|l| l.name)
                    .collect();
            if !child_links.is_empty() {
                sk_md.push_str(&format!("_Linked references: {}_\n", child_links.join(", ")));
            }
            if !sk.description.trim().is_empty() {
                sk_md.push_str(&format!("_{}_\n", sk.description.trim()));
            }
            sk_md.push_str(sk.content.trim());
            sk_md.push('\n');
        }
        for ref_sk in &linked_refs {
            if ref_sk.content.trim().is_empty() {
                continue;
            }
            sk_md.push_str(&format!(
                "\n## Linked Reference: {}\n",
                ref_sk.name.trim()
            ));
            if !ref_sk.description.trim().is_empty() {
                sk_md.push_str(&format!("_{}_\n", ref_sk.description.trim()));
            }
            sk_md.push_str(ref_sk.content.trim());
            sk_md.push('\n');
        }
        let sk_path = ctx_dir.join(format!("{}_skills.md", chat.id));
        if std::fs::write(&sk_path, sk_md).is_ok() {
            attached_files.push(sk_path);
        }
    }
    let chat_msgs = state.store.list_messages(&chat.id).unwrap_or_default();
    if let (Some(compact_md), _) = crate::ai::effective_history_window(&chat_msgs) {
        let compact_path = ctx_dir.join(format!("{}_compact.md", chat.id));
        if std::fs::write(&compact_path, format!("# Compacted Earlier Conversation Summary\n\n{compact_md}")).is_ok() {
            attached_files.push(compact_path);
        }
    }
    if settings.include_snapshot_in_prompt {
        let mut ctx_text = String::new();
        ctx_text.push_str("# Ryzex DEX AI Runtime Context\n");
        if let Some(ref g) = chat.game {
            ctx_text.push_str(&format!(
                "- Game: {} (PlaceId: {}, GameId: {}, Creator: {})\n",
                g.name, g.place_id, g.game_id, g.creator
            ));
        }
        if let Some(ref p) = chat.player {
            ctx_text.push_str(&format!(
                "- Player: {} (@{}, UserId: {})\n",
                p.display_name, p.username, p.user_id
            ));
        }
        if let Some(snap) = snapshot {
            ctx_text.push_str("\n## DataModel Snapshot\n");
            ctx_text.push_str(&summarize_snapshot_for_llm(snap, 320));
        }
        let ctx_path = ctx_dir.join(format!("{}_runtime.md", chat.id));
        if std::fs::write(&ctx_path, ctx_text).is_ok() {
            attached_files.push(ctx_path);
        }
    }

    for (idx, att) in attachments.iter().enumerate() {
        let safe_name: String = att
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if att.kind == "code" {
            if let Some(ref txt) = att.content_text {
                let p = ctx_dir.join(format!("{}_{}_{}", chat.id, idx, safe_name));
                if std::fs::write(&p, txt).is_ok() {
                    attached_files.push(p);
                }
            }
        } else if att.kind == "image" {
            if let Some(ref du) = att.data_url {
                if let Some((_, b64)) = du.split_once(',') {
                    use base64::Engine as _;
                    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                        let p = ctx_dir.join(format!("{}_{}_{}", chat.id, idx, safe_name));
                        if std::fs::write(&p, bytes).is_ok() {
                            attached_files.push(p);
                        }
                    }
                }
            }
        }
    }

    let mut args = vec![
        "run".to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];

    if !model.trim().is_empty() {
        args.push("-m".to_string());
        args.push(model.trim().to_string());
    }

    if let Some(ref oc_sid) = chat.opencode_session_id {
        if !oc_sid.trim().is_empty() {
            args.push("--session".to_string());
            args.push(oc_sid.trim().to_string());
        }
    }

    if settings.opencode_mode == "server" {
        let srv_url = {
            let guard = state.opencode_server.lock().await;
            guard
                .as_ref()
                .map(|s| s.url.clone())
                .unwrap_or_else(|| settings.opencode_server_url.clone())
        };
        if srv_url.starts_with("http://") || srv_url.starts_with("https://") {
            args.push("--attach".to_string());
            args.push(srv_url);
        }
    }

    let effective_dir = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .or_else(|| {
            let s = settings.opencode_workspace.trim();
            if !s.is_empty() && Path::new(s).is_dir() {
                Some(s)
            } else {
                None
            }
        });
    if let Some(ws_dir) = effective_dir {
        args.push("--dir".to_string());
        args.push(ws_dir.to_string());
    }

    for f in &attached_files {
        args.push("-f".to_string());
        args.push(f.to_string_lossy().to_string());
    }

    let final_prompt = format!(
        "[Ryzex DEX AI Workspace] ตอบเป็นภาษาไทย (หรือภาษาเดียวกับผู้ใช้) หากมีโค้ด Luau ให้ครอบด้วย ```lua\n\n{}",
        user_prompt
    );
    // Stop variadic `-f` flag from swallowing the positional prompt as a file path
    args.push("--".to_string());
    args.push(final_prompt);

    let mut cmd = build_opencode_command(&bin, &args);
    crate::cli_agents::apply_cli_profile_env(&mut cmd, "opencode", profile_dir);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().context("failed to launch `opencode run`")?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("missing opencode stdout"))?;
    let stderr = child.stderr.take().ok_or_else(|| anyhow!("missing opencode stderr"))?;

    let stderr_handle = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        let mut errs = Vec::new();
        while let Ok(Some(line)) = reader.next_line().await {
            errs.push(line);
        }
        errs.join("\n")
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut full_text = String::new();
    let mut detected_session: Option<String> = None;
    let mut usage: Option<Value> = None;

    loop {
        let line_opt = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(anyhow!("cancelled"));
            }
            next = reader.next_line() => next.context("failed reading opencode output")?,
        };
        let Some(line) = line_opt else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if detected_session.is_none() {
                if let Some(sid) = v["sessionID"].as_str().or_else(|| v["sessionId"].as_str()) {
                    detected_session = Some(sid.to_string());
                }
            }
            let ev_type = v["type"].as_str().unwrap_or("");
            if ev_type == "text" {
                let piece = v["part"]["text"]
                    .as_str()
                    .or_else(|| v["text"].as_str())
                    .unwrap_or("");
                if !piece.is_empty() {
                    if !full_text.is_empty() && !full_text.ends_with('\n') && !piece.starts_with('\n') {
                        // OpenCode sometimes emits separate text parts per step
                    }
                    full_text.push_str(piece);
                    on_delta(piece);
                }
            } else if ev_type == "tool_use" {
                let tool = v["part"]["tool"].as_str().unwrap_or("tool");
                let note = format!("\n> *OpenCode tool:* `{tool}`\n");
                full_text.push_str(&note);
                on_delta(&note);
            } else if ev_type == "step_finish" {
                if let Some(tokens) = v["part"].get("tokens") {
                    usage = Some(tokens.clone());
                }
            } else if ev_type == "error" {
                let msg = v["error"]["message"]
                    .as_str()
                    .or_else(|| v["message"].as_str())
                    .unwrap_or("OpenCode error");
                return Err(anyhow!("{msg}"));
            }
        } else {
            // Fallback for plain text lines
            full_text.push_str(trimmed);
            full_text.push('\n');
            on_delta(trimmed);
            on_delta("\n");
        }
    }

    let status = child.wait().await?;
    let stderr_text = stderr_handle.await.unwrap_or_default();
    if !status.success() && full_text.trim().is_empty() {
        return Err(anyhow!(
            "OpenCode exited with status {}: {}",
            status,
            stderr_text.trim()
        ));
    }

    Ok(OpenCodeTurnOutput {
        text: full_text,
        session_id: detected_session,
        usage,
    })
}
