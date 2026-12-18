use crate::ai::{build_roblox_system_prompt, run_agent_provider_completion, AgentToolEvent};
use crate::models::FileApprovalDecision;
use crate::opencode::run_opencode_turn;
use crate::routes::build_router;
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use clap::Subcommand;
use std::io::{self, BufRead, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

#[derive(Subcommand, Debug)]
pub enum CliCommand {
    /// Interactive terminal AI chat + live Roblox DEX bridge & workspace file approval
    Cli {
        /// Chat ID to resume (defaults to latest chat)
        #[arg(long)]
        chat: Option<String>,
        /// Override provider ID (e.g. opencode, cli_claude, cli_codex, cli_gemini, router9, openrouter_oauth)
        #[arg(long)]
        provider: Option<String>,
        /// Override model name
        #[arg(long)]
        model: Option<String>,
        /// Link local workspace directory for AI file read/write tools
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Local HTTP bridge port for Roblox connector (default from settings: 18840)
        #[arg(long)]
        port: Option<u16>,
        /// Auto-approve writes strictly inside the linked workspace directory
        #[arg(long, default_value_t = false)]
        auto_approve: bool,
    },
    /// Send a single prompt from the terminal and print the response
    Ask {
        /// Prompt text to send to the AI
        prompt: String,
        /// Chat ID to use (defaults to latest chat)
        #[arg(long)]
        chat: Option<String>,
        /// Override provider ID
        #[arg(long)]
        provider: Option<String>,
        /// Override model name
        #[arg(long)]
        model: Option<String>,
        /// Link local workspace directory
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Auto-approve writes inside linked workspace
        #[arg(long, default_value_t = false)]
        auto_approve: bool,
    },
    /// Run headless HTTP/SSE + Roblox bridge server without opening the desktop window
    Serve {
        /// Port to listen on (default from settings: 18840)
        #[arg(long)]
        port: Option<u16>,
    },
    /// Run pure 1:1 9Router-compatible Local AI Gateway (/v1/chat/completions, /v1/messages, /v1/responses, /v1/models)
    Router {
        /// Port to listen on (default: 20128)
        #[arg(long, default_value_t = 20128)]
        port: u16,
    },
    /// Configure external CLI tools (claude, codex, opencode) to use Ryzex Local Gateway
    Connect {
        /// Comma-separated tools or `all` (claude,codex,opencode)
        #[arg(long, default_value = "all")]
        tools: String,
        /// Custom gateway URL (defaults to http://127.0.0.1:20128)
        #[arg(long)]
        url: Option<String>,
        /// Optional model override (e.g. combo/coding-free or cli_claude/sonnet)
        #[arg(long)]
        model: Option<String>,
        /// Restore backed-up configs (*.bak-ryzex)
        #[arg(long, default_value_t = false)]
        reset: bool,
    },
    /// Show current configuration of external CLI tools (claude, codex, opencode)
    Show,
    /// Show Gateway usage statistics and Combo fallback routes
    Stats,
    /// Show status of official CLI agents, 9Router bridge, saved providers, and recent chats
    Status,
    /// Log in to an AI provider without manually pasting API keys
    Login {
        /// Target: openrouter | claude | codex | gemini | opencode | 9router
        target: String,
    },
    /// Run JSON-RPC 2.0 MCP server over stdio to expose live Roblox DEX tools to official CLIs
    Mcp {
        /// Target chat ID inside running Ryzex server
        #[arg(long)]
        chat: String,
        /// Local Ryzex server URL (e.g. http://127.0.0.1:18840)
        #[arg(long)]
        server: String,
        /// Session token for Ryzex local API
        #[arg(long)]
        token: String,
    },
}

async fn start_background_bridge(state: &AppState, preferred_port: u16) -> Result<u16> {
    let listener = match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], preferred_port))).await
    {
        Ok(l) => l,
        Err(_) => TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?,
    };
    let port = listener.local_addr()?.port();
    *state.bound_port.lock().expect("port lock") = port;
    let router = build_router(state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Ok(port)
}

fn select_or_prepare_chat(
    state: &AppState,
    chat_opt: Option<&str>,
    provider_opt: Option<&str>,
    model_opt: Option<&str>,
    workspace_opt: Option<&PathBuf>,
    auto_approve: bool,
) -> Result<crate::models::ChatSummary> {
    let mut chat = if let Some(cid) = chat_opt {
        state
            .store
            .get_chat(cid)?
            .map(|(c, _)| c)
            .ok_or_else(|| anyhow!("chat not found: {cid}"))?
    } else {
        let list = state.store.list_chats()?;
        if let Some(first) = list.into_iter().next() {
            first
        } else {
            state.store.create_chat(Some("CLI Chat"), None, None)?
        }
    };

    if provider_opt.is_some() || model_opt.is_some() {
        if let Some(updated) =
            state
                .store
                .update_chat_meta(&chat.id, None, provider_opt, model_opt, None)?
        {
            chat = updated;
        }
    }

    if let Some(ws) = workspace_opt {
        let ws_str = ws.to_string_lossy().to_string();
        if !ws.is_dir() {
            return Err(anyhow!("workspace directory does not exist: {ws_str}"));
        }
        let policy = if auto_approve {
            Some("auto_workspace")
        } else {
            None
        };
        if let Some(updated) =
            state
                .store
                .update_chat_workspace(&chat.id, Some(&ws_str), policy)?
        {
            chat = updated;
        }
    } else if auto_approve && chat.workspace_dir.is_some() {
        if let Some(updated) =
            state
                .store
                .update_chat_workspace(&chat.id, None, Some("auto_workspace"))?
        {
            chat = updated;
        }
    }

    Ok(chat)
}

async fn execute_cli_turn(
    state: &AppState,
    chat_id: &str,
    user_text: &str,
    auto_approve: bool,
) -> Result<()> {
    let (chat, snapshot) = state
        .store
        .get_chat(chat_id)?
        .ok_or_else(|| anyhow!("chat not found"))?;
    let settings = state.store.get_settings().unwrap_or_default();

    state
        .store
        .append_message(chat_id, "user", user_text, &[], None, None, None)?;

    let prior_history = state.store.list_messages(chat_id).unwrap_or_default();
    let cancel = CancellationToken::new();

    // Terminal approval handler task watching SSE file_approval_requested
    let approval_state = state.clone();
    let approval_chat = chat_id.to_string();
    let approval_cancel = cancel.clone();
    let mut sse_rx = state.sse_tx.subscribe();
    let approval_task = tokio::spawn(async move {
        while !approval_cancel.is_cancelled() {
            let ev = tokio::select! {
                _ = approval_cancel.cancelled() => break,
                msg = sse_rx.recv() => match msg {
                    Ok(e) => e,
                    Err(_) => break,
                }
            };
            if ev.event == "file_approval_requested"
                && ev.chat_id.as_deref() == Some(approval_chat.as_str())
            {
                let apr_id = ev.data["approval_id"].as_str().unwrap_or("").to_string();
                let action = ev.data["action"].as_str().unwrap_or("write_file");
                let req_path = ev.data["requested_path"].as_str().unwrap_or("");
                let reason = ev.data["reason"].as_str().unwrap_or("");
                let bytes = ev.data["bytes"].as_u64().unwrap_or(0);

                if auto_approve {
                    let _ = approval_state.resolve_approval(
                        &approval_chat,
                        &apr_id,
                        FileApprovalDecision {
                            decision: "approve_once".into(),
                            override_dir: None,
                            override_filename: None,
                            note: None,
                        },
                    );
                    eprintln!("\n[auto-approved] {action} -> {req_path} ({bytes} B)");
                    continue;
                }

                eprintln!("\n────────────────────────────────────────────────");
                eprintln!("[ขออนุญาต] {action}: {req_path} ({bytes} bytes)");
                if !reason.is_empty() {
                    eprintln!("เหตุผล: {reason}");
                }
                if let Some(diff) = ev.data["diff_preview"].as_str() {
                    eprintln!("{diff}");
                }
                eprint!("อนุญาตหรือไม่? [y=ครั้งนี้ / a=อนุญาตโฟลเดอร์นี้อัตโนมัติ / n=ปฏิเสธ]: ");
                let _ = io::stderr().flush();

                let answer = tokio::task::spawn_blocking(|| {
                    let mut line = String::new();
                    let _ = io::stdin().read_line(&mut line);
                    line.trim().to_ascii_lowercase()
                })
                .await
                .unwrap_or_default();

                let decision = match answer.as_str() {
                    "y" | "yes" => "approve_once",
                    "a" | "always" => "approve_and_trust",
                    _ => "deny",
                };
                let _ = approval_state.resolve_approval(
                    &approval_chat,
                    &apr_id,
                    FileApprovalDecision {
                        decision: decision.into(),
                        override_dir: None,
                        override_filename: None,
                        note: None,
                    },
                );
            }
        }
    });

    let provider_id = chat.provider_id.clone();
    let model = chat.model.clone();
    let (pool_accounts, pool_cooldown_hint) = crate::account_pool::select_candidate_accounts(
        &state.store,
        &provider_id,
        &model,
        &settings.account_rotation_strategy,
        &state.account_rr_cursor,
    );

    let result: Result<String> = if provider_id == "opencode" {
        if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
            Err(anyhow!(pool_cooldown_hint.unwrap()))
        } else {
            let candidates: Vec<Option<crate::models::AiAccountRecord>> =
                if !pool_accounts.is_empty() {
                    pool_accounts.into_iter().map(Some).collect()
                } else {
                    vec![None]
                };
            let mut final_res: Result<String> = Err(anyhow!("no OpenCode account available"));
            for (attempt_idx, acc_opt) in candidates.iter().enumerate() {
                if let Some(acc) = acc_opt {
                    if attempt_idx > 0 {
                        eprintln!("\n[failover] switching to '{}'...", acc.label);
                    }
                }
                let prof_path = acc_opt
                    .as_ref()
                    .map(|a| a.profile_dir.trim())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                match run_opencode_turn(
                    state,
                    &settings,
                    &chat,
                    snapshot.as_ref(),
                    user_text,
                    &[],
                    &[],
                    &model,
                    prof_path.as_deref(),
                    cancel.clone(),
                    |delta| {
                        print!("{delta}");
                        let _ = io::stdout().flush();
                    },
                )
                .await
                {
                    Ok(o) => {
                        if let Some(acc) = acc_opt {
                            let _ = state.store.record_account_success(&acc.id, &model);
                        }
                        final_res = Ok(o.text);
                        break;
                    }
                    Err(err) => {
                        let err_s = err.to_string();
                        if let Some(acc) = acc_opt {
                            let dec = crate::account_pool::classify_fallback_error(
                                None,
                                &err_s,
                                acc.backoff_level,
                            );
                            if dec.should_fallback {
                                let _ = state.store.record_account_error(
                                    &acc.id,
                                    &model,
                                    dec.cooldown_ms,
                                    dec.new_backoff_level,
                                    dec.model_scoped,
                                    &err_s,
                                );
                                final_res = Err(err);
                                if attempt_idx + 1 < candidates.len() {
                                    continue;
                                }
                                break;
                            }
                        }
                        final_res = Err(err);
                        break;
                    }
                }
            }
            final_res
        }
    } else if crate::cli_agents::is_cli_agent_provider(&provider_id) {
        if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
            Err(anyhow!(pool_cooldown_hint.unwrap()))
        } else {
            let candidates: Vec<Option<crate::models::AiAccountRecord>> =
                if !pool_accounts.is_empty() {
                    pool_accounts.into_iter().map(Some).collect()
                } else {
                    vec![None]
                };
            let mut final_res: Result<String> = Err(anyhow!("no CLI account available"));
            for (attempt_idx, acc_opt) in candidates.iter().enumerate() {
                if let Some(acc) = acc_opt {
                    if attempt_idx > 0 {
                        eprintln!("\n[failover] switching to '{}'...", acc.label);
                    }
                }
                let prof_path = acc_opt
                    .as_ref()
                    .map(|a| a.profile_dir.trim())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                match crate::cli_agents::run_cli_agent_turn(
                    state,
                    &settings,
                    &chat,
                    snapshot.as_ref(),
                    &provider_id,
                    &model,
                    user_text,
                    &[],
                    &[],
                    prof_path.as_deref(),
                    cancel.clone(),
                    |delta| {
                        print!("{delta}");
                        let _ = io::stdout().flush();
                    },
                )
                .await
                {
                    Ok(o) => {
                        if let Some(acc) = acc_opt {
                            let _ = state.store.record_account_success(&acc.id, &model);
                        }
                        final_res = Ok(o.text);
                        break;
                    }
                    Err(err) => {
                        let err_s = err.to_string();
                        if let Some(acc) = acc_opt {
                            let dec = crate::account_pool::classify_fallback_error(
                                None,
                                &err_s,
                                acc.backoff_level,
                            );
                            if dec.should_fallback {
                                let _ = state.store.record_account_error(
                                    &acc.id,
                                    &model,
                                    dec.cooldown_ms,
                                    dec.new_backoff_level,
                                    dec.model_scoped,
                                    &err_s,
                                );
                                final_res = Err(err);
                                if attempt_idx + 1 < candidates.len() {
                                    continue;
                                }
                                break;
                            }
                        }
                        final_res = Err(err);
                        break;
                    }
                }
            }
            final_res
        }
    } else {
        let prov = state
            .store
            .get_provider(&provider_id)?
            .ok_or_else(|| anyhow!("provider `{provider_id}` not found — run `ryzex-dex-ai status`"))?;
        if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
            Err(anyhow!(pool_cooldown_hint.unwrap()))
        } else {
            let skills = state.store.list_skills().unwrap_or_default();
            let sys = build_roblox_system_prompt(
                &chat,
                if settings.include_snapshot_in_prompt {
                    snapshot.as_ref()
                } else {
                    None
                },
                &settings.custom_system_prompt,
                &settings.custom_system_prompt_mode,
                &skills,
                &[],
            );
            let candidates: Vec<(Option<crate::models::AiAccountRecord>, crate::models::ProviderConfig)> =
                if !pool_accounts.is_empty() {
                    pool_accounts
                        .into_iter()
                        .map(|acc| {
                            let mut p = prov.clone();
                            if let Ok(key) = crate::vault::decrypt_secret(&acc.secret_enc) {
                                if !key.trim().is_empty() {
                                    p.api_key = key;
                                }
                            }
                            (Some(acc), p)
                        })
                        .collect()
                } else {
                    let mut p = prov.clone();
                    if let Ok(dec) = crate::vault::decrypt_secret(&p.api_key) {
                        p.api_key = dec;
                    }
                    vec![(None, p)]
                };

            let mut final_res: Result<String> = Err(anyhow!("no account available"));
            for (attempt_idx, (acc_opt, eff_prov)) in candidates.iter().enumerate() {
                if let Some(acc) = acc_opt {
                    if attempt_idx > 0 {
                        eprintln!("\n[failover] switching to '{}'...", acc.label);
                    }
                }
                match run_agent_provider_completion(
                    state,
                    chat_id,
                    eff_prov,
                    &model,
                    &sys,
                    &prior_history,
                    cancel.clone(),
                    |delta| {
                        print!("{delta}");
                        let _ = io::stdout().flush();
                    },
                    |ev| match ev {
                        AgentToolEvent::Started { running_label, .. } => {
                            eprintln!("\n[tool] {running_label}...");
                        }
                        AgentToolEvent::Finished(rec) => {
                            eprintln!(
                                "[tool] {} ({}ms) -> {}",
                                rec.done_label, rec.duration_ms, rec.summary
                            );
                        }
                        _ => {}
                    },
                )
                .await
                {
                    Ok(o) => {
                        if let Some(acc) = acc_opt {
                            let _ = state.store.record_account_success(&acc.id, &model);
                        }
                        final_res = Ok(o.text);
                        break;
                    }
                    Err(err) => {
                        let err_s = err.to_string();
                        if let Some(acc) = acc_opt {
                            let dec = crate::account_pool::classify_fallback_error(
                                None,
                                &err_s,
                                acc.backoff_level,
                            );
                            if dec.should_fallback {
                                let _ = state.store.record_account_error(
                                    &acc.id,
                                    &model,
                                    dec.cooldown_ms,
                                    dec.new_backoff_level,
                                    dec.model_scoped,
                                    &err_s,
                                );
                                final_res = Err(err);
                                if attempt_idx + 1 < candidates.len() {
                                    continue;
                                }
                                break;
                            }
                        }
                        final_res = Err(err);
                        break;
                    }
                }
            }
            final_res
        }
    };

    cancel.cancel();
    let _ = approval_task.await;
    println!();

    match result {
        Ok(text) => {
            let _ = state.store.append_message(
                chat_id,
                "assistant",
                &text,
                &[],
                Some(&provider_id),
                Some(&model),
                None,
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

pub async fn run_cli_command(cmd: CliCommand, state: AppState) -> Result<()> {
    match cmd {
        CliCommand::Mcp {
            chat,
            server,
            token,
        } => crate::mcp_server::run_stdio_mcp_server(&chat, &server, &token).await,

        CliCommand::Status => {
            let (oc, clis, r9) = tokio::join!(
                crate::opencode::probe_opencode_status(&state),
                crate::cli_agents::probe_all_cli_agents(),
                crate::router9::probe_router9_status(&state),
            );
            let providers = state.store.list_providers().unwrap_or_default();
            let chats = state.store.list_chats().unwrap_or_default();

            println!("=== Ryzex DEX AI v{} ===", env!("CARGO_PKG_VERSION"));
            println!("\n[Official CLI Agents (No API Key)]");
            println!(
                "  - opencode   : {} ({} models)",
                if oc.available {
                    format!("installed v{}", oc.version)
                } else {
                    "not installed".into()
                },
                oc.models.len()
            );
            for c in clis {
                let st = if !c.available {
                    format!("not installed ({})", c.install_command)
                } else if c.logged_in_hint {
                    format!("ready v{} (login: {})", c.version, c.login_command)
                } else {
                    format!("installed v{} — run `{}`", c.version, c.login_command)
                };
                println!("  - {:10} : {}", c.id, st);
            }

            println!("\n[9Router Local Bridge]");
            println!(
                "  - {} ({}, {} total / {} Ryzex-matched models)",
                r9.base_url,
                if r9.running {
                    "ONLINE"
                } else if r9.installed {
                    "installed (stopped)"
                } else {
                    "not installed"
                },
                r9.models.len(),
                r9.matched_models.len()
            );

            println!("\n[Saved API / OAuth Providers ({})]", providers.len());
            for p in providers {
                println!(
                    "  - {} [{}] ({} models, default: {})",
                    p.id,
                    p.name,
                    p.models.len(),
                    p.default_model
                );
            }

            println!("\n[Recent Chats ({})]", chats.len());
            for c in chats.iter().take(5) {
                println!(
                    "  - {} | {} | provider={}:{} | workspace={}",
                    c.id,
                    c.title,
                    c.provider_id,
                    c.model,
                    c.workspace_dir.as_deref().unwrap_or("(none)")
                );
            }
            Ok(())
        }

        CliCommand::Login { target } => {
            let t = target.trim().to_ascii_lowercase();
            match t.as_str() {
                "openrouter" => {
                    let mut rx = state.sse_tx.subscribe();
                    let url =
                        crate::oauth::start_openrouter_pkce_login(state.clone(), None, None)
                            .await?;
                    println!("Opened browser for OpenRouter OAuth PKCE:\n  {url}");
                    println!("Waiting for callback (up to 5 minutes)...");
                    while let Ok(ev) = rx.recv().await {
                        if ev.event == "oauth_completed" {
                            println!("OpenRouter connected and models synced successfully.");
                            return Ok(());
                        }
                        if ev.event == "oauth_failed" {
                            return Err(anyhow!(
                                "OpenRouter login failed: {}",
                                ev.data["error"].as_str().unwrap_or("unknown")
                            ));
                        }
                    }
                    Ok(())
                }
                "claude" | "cli_claude" | "codex" | "cli_codex" | "gemini" | "cli_gemini"
                | "opencode" => {
                    let bin_name = match t.as_str() {
                        "claude" | "cli_claude" => "claude",
                        "codex" | "cli_codex" => "codex",
                        "gemini" | "cli_gemini" => "gemini",
                        _ => "opencode",
                    };
                    let extra_args: &[&str] = match bin_name {
                        "claude" | "codex" => &["login"],
                        "opencode" => &["auth", "login"],
                        _ => &[],
                    };
                    let status = std::process::Command::new(bin_name)
                        .args(extra_args)
                        .status()
                        .with_context(|| format!("failed to launch `{bin_name}`"))?;
                    if !status.success() {
                        return Err(anyhow!("`{bin_name}` login exited with {status}"));
                    }
                    Ok(())
                }
                "9router" => {
                    let (_, _, count) = crate::router9::connect_router9_auto(&state, "all").await?;
                    println!("Auto-connected 9Router on :20128 and synced {count} models/combos.");
                    let _ = open::that("http://127.0.0.1:20128/dashboard");
                    Ok(())
                }
                other => Err(anyhow!(
                    "unknown login target `{other}`. Supported: openrouter, claude, codex, gemini, opencode, 9router"
                )),
            }
        }

        CliCommand::Router { port } => {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let listener = TcpListener::bind(addr)
                .await
                .with_context(|| format!("failed to bind Ryzex Gateway on {addr}"))?;
            let bound = listener.local_addr()?.port();
            *state.bound_port.lock().expect("port lock") = bound;
            let raw_key = state
                .store
                .reveal_first_or_key_secret(None)
                .ok()
                .flatten()
                .map(|(_, k)| k)
                .unwrap_or_else(|| state.api_token.clone());
            println!("=== Ryzex Native AI Router (1:1 Gateway) ===");
            println!("  Endpoint    : http://127.0.0.1:{bound}/v1");
            println!("  Anthropic   : http://127.0.0.1:{bound}/v1/messages");
            println!("  Responses   : http://127.0.0.1:{bound}/v1/responses");
            println!("  API Key     : {raw_key}");
            println!("  RTK Saver   : enabled (auto-compresses verbose tool outputs)");
            let app = crate::gateway::build_v1_router(state.clone()).with_state(state.clone());
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
            Ok(())
        }

        CliCommand::Connect {
            tools,
            url,
            model,
            reset,
        } => {
            let home = crate::cli_connect::default_home_dir()?;
            let selected: Vec<&str> = if tools.trim().eq_ignore_ascii_case("all") {
                vec!["claude", "codex", "opencode"]
            } else {
                tools.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
            };
            if reset {
                for t in selected {
                    let ok = crate::cli_connect::reset_tool_in_home(&home, t)?;
                    println!("[reset] {t}: {}", if ok { "restored backup" } else { "no backup/changes" });
                }
                return Ok(());
            }
            let gw_url = url.unwrap_or_else(|| "http://127.0.0.1:20128".into());
            let (_, raw_key) = match state.store.reveal_first_or_key_secret(None)? {
                Some(pair) => pair,
                None => state.store.create_gateway_api_key("cli-connect", true)?,
            };
            for t in selected {
                let view = crate::cli_connect::connect_tool_in_home(
                    &home,
                    t,
                    &gw_url,
                    &raw_key,
                    model.as_deref(),
                )?;
                println!(
                    "[connected] {:18} -> {} (key {}, backup={})",
                    view.label, view.base_url, view.masked_key, view.has_backup
                );
            }
            Ok(())
        }

        CliCommand::Show => {
            let home = crate::cli_connect::default_home_dir()?;
            let views = crate::cli_connect::inspect_all_tools_in_home(&home);
            println!("=== External CLI Tool Configurations ===");
            for v in views {
                println!(
                    "  - {:18} : {} | path={} | url={} | model={} | key={}",
                    v.label,
                    if v.configured { "CONNECTED" } else { "not configured" },
                    v.config_path,
                    if v.base_url.is_empty() { "-" } else { &v.base_url },
                    if v.model.is_empty() { "-" } else { &v.model },
                    if v.masked_key.is_empty() { "-" } else { &v.masked_key },
                );
            }
            Ok(())
        }

        CliCommand::Stats => {
            let st = state.store.compute_gateway_stats()?;
            let combos = state.store.list_combos().unwrap_or_default();
            println!("=== Ryzex Gateway Stats ===");
            println!(
                "  Requests : {} total ({} ok / {} err), avg latency {}ms",
                st.total_requests, st.success_requests, st.error_requests, st.avg_latency_ms
            );
            println!(
                "  Tokens   : {} in + {} out | RTK saved ~{} tokens",
                st.total_input_tokens, st.total_output_tokens, st.total_saved_tokens
            );
            println!("\n=== Combos ({}) ===", combos.len());
            for c in combos {
                let chain: Vec<String> = c
                    .entries
                    .iter()
                    .map(|e| format!("{}:{}", e.provider_id, e.model))
                    .collect();
                println!("  - combo/{} [{}] -> {}", c.name, c.strategy, chain.join(" -> "));
            }
            Ok(())
        }

        CliCommand::Serve { port } => {
            let settings = state.store.get_settings().unwrap_or_default();
            let preferred = port.unwrap_or(settings.bridge_port);
            let addr = SocketAddr::from(([127, 0, 0, 1], preferred));
            let listener = TcpListener::bind(addr)
                .await
                .with_context(|| format!("failed to bind {addr}"))?;
            let bound = listener.local_addr()?;
            *state.bound_port.lock().expect("port lock") = bound.port();

            println!("Ryzex DEX AI server listening on http://{bound}");
            println!("Session Token: {}", state.api_token);
            if let Ok(chats) = state.store.list_chats() {
                if let Some(first) = chats.first() {
                    println!(
                        "Roblox Loader: loadstring(game:HttpGet(\"http://{bound}/api/roblox/loader?token={}\"))()",
                        first.roblox_token
                    );
                }
            }
            let app = build_router(state.clone());
            let shutdown_state = state.clone();
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    shutdown_state.shutdown_all_async().await;
                })
                .await?;
            Ok(())
        }

        CliCommand::Ask {
            prompt,
            chat,
            provider,
            model,
            workspace,
            auto_approve,
        } => {
            let settings = state.store.get_settings().unwrap_or_default();
            let _port = start_background_bridge(&state, settings.bridge_port).await?;
            let active = select_or_prepare_chat(
                &state,
                chat.as_deref(),
                provider.as_deref(),
                model.as_deref(),
                workspace.as_ref(),
                auto_approve,
            )?;
            let res = execute_cli_turn(&state, &active.id, &prompt, auto_approve).await;
            state.shutdown_all_async().await;
            res
        }

        CliCommand::Cli {
            chat,
            provider,
            model,
            workspace,
            port,
            auto_approve,
        } => {
            let settings = state.store.get_settings().unwrap_or_default();
            let bound_port = start_background_bridge(&state, port.unwrap_or(settings.bridge_port))
                .await?;
            let active = select_or_prepare_chat(
                &state,
                chat.as_deref(),
                provider.as_deref(),
                model.as_deref(),
                workspace.as_ref(),
                auto_approve,
            )?;

            println!("=== Ryzex DEX AI CLI ===");
            println!("Chat      : {} ({})", active.title, active.id);
            println!("Provider  : {}:{}", active.provider_id, active.model);
            println!(
                "Workspace : {} (policy: {})",
                active.workspace_dir.as_deref().unwrap_or("(not linked)"),
                active.workspace_write_policy
            );
            println!(
                "Loader    : loadstring(game:HttpGet(\"http://127.0.0.1:{bound_port}/api/roblox/loader?token={}\"))()",
                active.roblox_token
            );
            println!("Commands  : /exit, /loader, /status, /workspace <dir>\n");

            let stdin = io::stdin();
            loop {
                print!("ryzex> ");
                let _ = io::stdout().flush();
                let mut line = String::new();
                if stdin.lock().read_line(&mut line)? == 0 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "/exit" || trimmed == "/quit" {
                    break;
                }
                if trimmed == "/loader" {
                    println!(
                        "loadstring(game:HttpGet(\"http://127.0.0.1:{bound_port}/api/roblox/loader?token={}\"))()",
                        active.roblox_token
                    );
                    continue;
                }
                if trimmed == "/status" {
                    if let Ok(Some((cur, _))) = state.store.get_chat(&active.id) {
                        println!(
                            "connected={} instances={} workspace={} policy={}",
                            cur.connected,
                            cur.instance_count,
                            cur.workspace_dir.as_deref().unwrap_or("(none)"),
                            cur.workspace_write_policy
                        );
                    }
                    continue;
                }
                if let Some(dir) = trimmed.strip_prefix("/workspace ") {
                    let dir = dir.trim();
                    if std::path::Path::new(dir).is_dir() {
                        let _ = state
                            .store
                            .update_chat_workspace(&active.id, Some(dir), None);
                        println!("Linked workspace: {dir}");
                    } else {
                        println!("Directory not found: {dir}");
                    }
                    continue;
                }

                if let Err(e) = execute_cli_turn(&state, &active.id, trimmed, auto_approve).await {
                    eprintln!("Error: {e}");
                }
            }
            state.shutdown_all_async().await;
            Ok(())
        }
    }
}
