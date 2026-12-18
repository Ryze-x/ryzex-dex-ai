use crate::ai::{
    build_roblox_system_prompt, effective_history_window, run_agent_provider_completion,
    summarize_history_for_compact, test_provider, AgentToolEvent,
};
use crate::assets::{api_auth_middleware, serve_index, serve_static};
use crate::models::{
    AppSettings, AttachmentItem, ChatDetail, ChatSummary, MessageRecord, ProviderConfig,
    SkillRecord,
};
use crate::opencode::{
    fetch_opencode_models, probe_opencode_status, resolve_opencode_binary, run_opencode_turn,
    start_opencode_server, stop_opencode_server,
};
use crate::roblox_bridge::{
    get_loader, get_studio_plugin, post_agent, resolve_roblox_avatar_url,
};
use crate::state::{AppState, ShellEvent};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::middleware;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::Utc;
use futures_util::Stream;
use serde::Deserialize;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt as TokioStreamExt;

pub fn build_router(state: AppState) -> Router {
    let authed_api = Router::new()
        .route("/api/health", get(health))
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/events", get(events_sse))
        .route("/api/chats", get(list_chats).post(create_chat))
        .route(
            "/api/chats/{id}",
            get(get_chat).patch(patch_chat).delete(delete_chat),
        )
        .route("/api/chats/{id}/scan", post(trigger_scan))
        .route("/api/chats/{id}/execute", post(trigger_execute))
        .route("/api/chats/{id}/disconnect", post(disconnect_chat))
        .route("/api/chats/{id}/rotate-token", post(rotate_token))
        .route(
            "/api/chats/{id}/messages",
            post(send_message).layer(DefaultBodyLimit::max(40 * 1024 * 1024)),
        )
        .route("/api/chats/{id}/resume", post(resume_generation))
        .route("/api/chats/{id}/compact", post(compact_chat))
        .route("/api/chats/{id}/cancel", post(cancel_generation))
        .route("/api/chats/{id}/workspace", patch(update_chat_workspace_route))
        .route("/api/chats/{id}/workspace/files", get(list_chat_workspace_files))
        .route("/api/chats/{id}/workspace/file", get(read_chat_workspace_file))
        .route("/api/chats/{id}/approvals", get(list_chat_approvals))
        .route(
            "/api/chats/{id}/approvals/{approval_id}",
            post(resolve_chat_approval),
        )
        .route("/api/chats/{id}/tools/invoke", post(invoke_chat_tool))
        .route("/api/workspace/write-direct", post(write_workspace_direct))
        .route("/api/workspace/undo", post(undo_workspace_backup))
        .route("/api/accounts", get(list_accounts_route).post(create_account_route))
        .route(
            "/api/accounts/{id}",
            patch(update_account_route).delete(delete_account_route),
        )
        .route("/api/accounts/{id}/login", post(login_account_route))
        .route(
            "/api/accounts/{id}/reset-cooldown",
            post(reset_account_cooldown_route),
        )
        .route("/api/accounts/{id}/test", post(test_account_route))
        .route("/api/providers", get(list_providers).post(create_provider))
        .route(
            "/api/providers/{id}",
            patch(update_provider).delete(delete_provider),
        )
        .route("/api/providers/{id}/test", post(test_provider_route))
        .route("/api/skills", get(list_skills).post(create_skill))
        .route("/api/skills/{id}", patch(update_skill).delete(delete_skill))
        .route("/api/opencode/status", get(opencode_status_route))
        .route("/api/opencode/models", get(opencode_models_route))
        .route("/api/opencode/server/start", post(opencode_server_start_route))
        .route("/api/opencode/server/stop", post(opencode_server_stop_route))
        .route("/api/cli-agents/status", get(cli_agents_status_route))
        .route("/api/cli-agents/{id}/login", post(cli_agent_login_route))
        .route("/api/oauth/openrouter/start", post(oauth_openrouter_start_route))
        .route("/api/router9/status", get(router9_status_route))
        .route("/api/router9/start", post(router9_start_route))
        .route("/api/router9/stop", post(router9_stop_route))
        .route("/api/router9/sync", post(router9_sync_route))
        .route("/api/router9/connect", post(router9_connect_route))
        .route("/api/router9/prune", post(router9_prune_route))
        .route("/api/catalog", get(catalog_route))
        .route("/api/skills/parse", post(parse_skill_route))
        .route("/api/combos", get(list_combos_route).post(create_combo_route))
        .route(
            "/api/combos/{id}",
            patch(update_combo_route).delete(delete_combo_route),
        )
        .route("/api/gateway/stats", get(gateway_stats_route))
        .route("/api/gateway/logs", get(gateway_logs_route))
        .route(
            "/api/gateway/keys",
            get(list_gateway_keys_route).post(create_gateway_key_route),
        )
        .route("/api/gateway/keys/reveal", post(reveal_gateway_key_route))
        .route(
            "/api/gateway/keys/{id}/toggle",
            post(toggle_gateway_key_route),
        )
        .route(
            "/api/gateway/keys/{id}",
            axum::routing::delete(delete_gateway_key_route),
        )
        .route("/api/gateway/tools", get(list_gateway_tools_route))
        .route("/api/gateway/tools/connect", post(connect_gateway_tool_route))
        .route("/api/gateway/tools/reset", post(reset_gateway_tool_route))
        .route("/api/gateway/start", post(start_gateway_port_route))
        .route("/api/settings", get(get_settings).patch(update_settings))
        .route("/api/shell/theme", post(set_shell_theme))
        .route("/api/shell/open-url", post(open_external_url))
        .route("/api/shell/open-path", post(open_local_path))
        .route("/api/shell/pick-folder", post(pick_folder))
        .route("/api/roblox/avatar/{user_id}", get(roblox_avatar))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            api_auth_middleware,
        ));

    Router::new()
        // Native 1:1 9Router-compatible Gateway endpoints (/v1/models, /v1/chat/completions, /v1/messages, /v1/responses)
        .merge(
            crate::gateway::build_v1_router(state.clone())
                .layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        // Roblox bridge routes (authenticated via per-chat rbt_... token)
        .route("/api/roblox/loader", get(get_loader))
        .route("/api/roblox/studio-plugin", get(get_studio_plugin))
        .route(
            "/api/roblox/agent",
            post(post_agent).layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .merge(authed_api)
        .route("/", get(serve_index))
        .fallback(get(serve_static))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<Value> {
    let port = *state.bound_port.lock().expect("port lock");
    Json(json!({
        "ok": true,
        "port": port,
        "base_url": state.effective_base_url(),
    }))
}

async fn bootstrap(State(state): State<AppState>) -> Response {
    let chats = state.store.list_chats().unwrap_or_default();
    let providers = state.store.list_providers().unwrap_or_default();
    let accounts: Vec<_> = state
        .store
        .list_accounts()
        .unwrap_or_default()
        .iter()
        .map(crate::account_pool::to_public_account)
        .collect();
    let skills = state.store.list_skills().unwrap_or_default();
    let combos = state.store.list_combos().unwrap_or_default();
    let gateway_keys = state.store.list_gateway_api_keys().unwrap_or_default();
    let gateway_stats = state.store.compute_gateway_stats().ok();
    let connected_tools = crate::cli_connect::default_home_dir()
        .map(|h| crate::cli_connect::inspect_all_tools_in_home(&h))
        .unwrap_or_default();
    let settings = state.store.get_settings().unwrap_or_default();
    let (opencode, cli_agents, router9) = tokio::join!(
        probe_opencode_status(&state),
        crate::cli_agents::probe_all_cli_agents(),
        crate::router9::probe_router9_status(&state),
    );
    let base_url = state.effective_base_url();
    let port = *state.bound_port.lock().expect("port lock");

    Json(json!({
        "chats": chats,
        "providers": providers,
        "accounts": accounts,
        "skills": skills,
        "combos": combos,
        "gateway_keys": gateway_keys,
        "gateway_stats": gateway_stats,
        "connected_tools": connected_tools,
        "catalog": crate::catalog::catalog_json(),
        "settings": settings,
        "opencode": opencode,
        "cli_agents": cli_agents,
        "router9": router9,
        "server": {
            "port": port,
            "base_url": base_url,
        }
    }))
    .into_response()
}

async fn events_sse(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.sse_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(ev) => {
            let payload = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
            Some(Ok(Event::default().event(ev.event).data(payload)))
        }
        Err(_) => {
            let payload = json!({
                "event": "resync",
                "chat_id": Value::Null,
                "data": { "reason": "lagged" }
            })
            .to_string();
            Some(Ok(Event::default().event("resync").data(payload)))
        }
    });
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}

async fn list_chats(State(state): State<AppState>) -> Response {
    match state.store.list_chats() {
        Ok(chats) => Json(json!({ "chats": chats })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct CreateChatBody {
    title: Option<String>,
    provider_id: Option<String>,
    model: Option<String>,
}

async fn create_chat(
    State(state): State<AppState>,
    Json(body): Json<CreateChatBody>,
) -> Response {
    match state.store.create_chat(
        body.title.as_deref(),
        body.provider_id.as_deref(),
        body.model.as_deref(),
    ) {
        Ok(chat) => {
            state.emit("chat_created", Some(&chat.id), json!(chat));
            Json(json!({ "chat": chat })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

fn build_chat_detail(state: &AppState, id: &str) -> Result<Option<ChatDetail>, anyhow::Error> {
    let Some((chat, snapshot)) = state.store.get_chat(id)? else {
        return Ok(None);
    };
    let messages = state.store.list_messages(id)?;
    let commands = state.store.list_recent_commands(id, 30)?;
    let base = state.effective_base_url();
    let loader_url = format!("{base}/api/roblox/loader?token={}", chat.roblox_token);
    let studio_plugin_url = format!("{base}/api/roblox/studio-plugin?token={}", chat.roblox_token);
    let loader_snippet = format!("loadstring(game:HttpGet(\"{loader_url}\"))()");
    Ok(Some(ChatDetail {
        chat,
        snapshot,
        messages,
        commands,
        loader_url,
        loader_snippet,
        studio_plugin_url,
        is_generating: state.is_running(id),
    }))
}

async fn get_chat(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match build_chat_detail(&state, &id) {
        Ok(Some(mut detail)) => {
            if let Some(current_game) = detail.chat.game.clone() {
                let place_id = current_game.place_id.trim().parse::<u64>().unwrap_or(0);
                let already_cached = place_id > 0
                    && state
                        .game_meta_cache
                        .lock()
                        .expect("game meta cache lock")
                        .contains_key(&place_id);
                if place_id > 0 && !already_cached {
                    if let Some(resolved) =
                        crate::roblox_bridge::resolve_roblox_game_metadata(&state, Some(current_game.clone())).await
                    {
                        if resolved.name != current_game.name
                            || resolved.creator != current_game.creator
                            || resolved.game_id != current_game.game_id
                        {
                            if let Ok(Some(updated_chat)) =
                                state.store.update_chat_game_info(&id, &resolved)
                            {
                                state.emit("chat_updated", Some(&updated_chat.id), json!(updated_chat));
                                detail.chat = updated_chat;
                            }
                        }
                    }
                }
            }
            Json(detail).into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "chat not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct PatchChatBody {
    title: Option<String>,
    provider_id: Option<String>,
    model: Option<String>,
}

async fn patch_chat(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<PatchChatBody>,
) -> Response {
    match state.store.update_chat_meta(
        &id,
        body.title.as_deref(),
        body.provider_id.as_deref(),
        body.model.as_deref(),
        None,
    ) {
        Ok(Some(chat)) => {
            state.emit("chat_updated", Some(&chat.id), json!(chat));
            Json(json!({ "chat": chat })).into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "chat not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_chat(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.cancel_run(&id);
    match state.store.delete_chat(&id) {
        Ok(true) => {
            state.emit("chat_deleted", Some(&id), json!({ "id": id }));
            Json(json!({ "deleted": true })).into_response()
        }
        Ok(false) => err_json(StatusCode::NOT_FOUND, "chat not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct ScanBody {
    max_depth: Option<u32>,
    max_nodes: Option<u32>,
}

async fn trigger_scan(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<ScanBody>>,
) -> Response {
    let settings = state.store.get_settings().unwrap_or_default();
    let req = body.map(|b| b.0).unwrap_or_default();
    let max_depth = req.max_depth.unwrap_or(settings.max_depth).clamp(1, 8);
    let max_nodes = req.max_nodes.unwrap_or(settings.max_nodes).clamp(50, 2500);

    match state.store.enqueue_command(
        &id,
        "scan",
        json!({ "maxDepth": max_depth, "maxNodes": max_nodes }),
    ) {
        Ok(cmd) => {
            state.emit("command_updated", Some(&id), json!(cmd));
            state.emit(
                "banner",
                Some(&id),
                json!({
                    "kind": "success",
                    "message": "ส่งคำสั่งสแกนไปยัง Roblox แล้ว — รอข้อมูลสักครู่"
                }),
            );
            Json(json!({ "command": cmd })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ExecuteBody {
    code: String,
    filename: Option<String>,
}

async fn trigger_execute(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ExecuteBody>,
) -> Response {
    if body.code.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "code cannot be empty");
    }
    let filename = body
        .filename
        .filter(|f| !f.trim().is_empty())
        .unwrap_or_else(|| "generated_script.lua".into());
    match state.store.enqueue_command(
        &id,
        "execute",
        json!({ "code": body.code, "filename": filename }),
    ) {
        Ok(cmd) => {
            state.emit("command_updated", Some(&id), json!(cmd));
            state.emit(
                "banner",
                Some(&id),
                json!({
                    "kind": "info",
                    "message": format!("ส่งสคริปต์ {filename} ไปยัง Roblox แล้ว — รอผลลัพธ์")
                }),
            );
            Json(json!({ "command": cmd })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn disconnect_chat(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.disconnect_chat(&id, true) {
        Ok(Some(chat)) => {
            state.emit("chat_updated", Some(&chat.id), json!(chat));
            state.emit(
                "banner",
                Some(&chat.id),
                json!({
                    "kind": "info",
                    "message": "ยกเลิกการเชื่อมต่อและสร้าง Token ใหม่เรียบร้อย"
                }),
            );
            Json(json!({ "chat": chat })).into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "chat not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn rotate_token(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    disconnect_chat(State(state), Path(id)).await
}

#[derive(Deserialize)]
struct SendMessageBody {
    content: String,
    #[serde(default)]
    attachments: Vec<AttachmentItem>,
    provider_id: Option<String>,
    model: Option<String>,
    #[serde(default)]
    skill_ids: Vec<String>,
}

fn normalize_skill_slug(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else if c == '_' || c.is_whitespace() {
                '-'
            } else {
                c
            }
        })
        .collect()
}

pub fn parse_leading_slash_skills(
    content: &str,
    skills: &[SkillRecord],
) -> (Vec<String>, Vec<String>, String) {
    let mut matched_ids = Vec::new();
    let mut matched_names = Vec::new();
    let mut rest = content.trim_start();

    while rest.starts_with('/') {
        let token_end = rest
            .find(|c: char| c.is_whitespace())
            .unwrap_or(rest.len());
        let raw_token = &rest[1..token_end];
        let slug = normalize_skill_slug(raw_token);
        if slug.is_empty() {
            break;
        }
        let found = skills.iter().find(|sk| {
            let sk_slug = normalize_skill_slug(&sk.name);
            !sk_slug.is_empty() && (sk_slug == slug || sk.name.trim().eq_ignore_ascii_case(raw_token))
        });
        let Some(sk) = found else {
            break;
        };
        if !matched_ids.contains(&sk.id) {
            matched_ids.push(sk.id.clone());
            matched_names.push(sk.name.trim().to_string());
        }
        rest = rest[token_end..].trim_start();
    }

    (matched_ids, matched_names, rest.to_string())
}

fn parse_compact_slash_command(content: &str) -> Option<String> {
    let trimmed = content.trim();
    if trimmed.eq_ignore_ascii_case("/compact") {
        return Some(String::new());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("/compact ") || lower.starts_with("/compact\n") || lower.starts_with("/compact\t") {
        return Some(trimmed[8..].trim().to_string());
    }
    None
}

#[derive(Deserialize, Default)]
struct CompactBody {
    provider_id: Option<String>,
    model: Option<String>,
    focus: Option<String>,
}

async fn run_compact_for_chat(
    state: AppState,
    id: String,
    req_provider_id: Option<String>,
    req_model: Option<String>,
    focus: String,
) -> Response {
    if state.is_running(&id) {
        return err_json(
            StatusCode::CONFLICT,
            "AI กำลังทำงานอยู่ — รอให้เสร็จหรือกดหยุดก่อนรัน /compact",
        );
    }

    let Some((chat, _)) = state.store.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "chat not found");
    };

    let messages = state.store.list_messages(&id).unwrap_or_default();
    let (_, window) = effective_history_window(&messages);
    let compactable: Vec<&MessageRecord> = window
        .iter()
        .filter(|m| (m.role == "user" || m.role == "assistant") && !m.content.trim().is_empty())
        .collect();

    if compactable.is_empty() {
        return Json(json!({
            "ok": true,
            "skipped": true,
            "reason": "ยังไม่มีประวัติข้อความใหม่ให้บีบอัด",
        }))
        .into_response();
    }

    let provider_id = req_provider_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.provider_id)
        .to_string();
    let model = req_model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.model)
        .to_string();

    let prov = if provider_id == "opencode" {
        None
    } else {
        state.store.get_provider(&provider_id).ok().flatten()
    };

    let before_chars: usize = compactable.iter().map(|m| m.content.chars().count()).sum();
    let compacted_count = compactable.len();

    let (summary, used_llm) =
        summarize_history_for_compact(&state.http, prov.as_ref(), &model, &messages, &focus).await;
    let after_chars = summary.chars().count();

    let usage = json!({
        "compacted": true,
        "compacted_count": compacted_count,
        "before_chars": before_chars,
        "after_chars": after_chars,
        "used_llm": used_llm,
        "focus": focus.trim(),
    });

    let msg = match state.store.append_message(
        &id,
        "system",
        &summary,
        &[],
        Some(&provider_id),
        Some(&model),
        Some(&usage),
    ) {
        Ok(m) => m,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    // Reset OpenCode session id so the next OpenCode turn starts clean seeded with the compacted context file
    if chat
        .opencode_session_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        let _ = state.store.update_chat_meta(&id, None, None, None, Some(""));
    }

    state.emit("message_created", Some(&id), json!(msg));
    let saved_pct = if before_chars > 0 && before_chars > after_chars {
        (((before_chars - after_chars) as f64 / before_chars as f64) * 100.0).round() as i64
    } else {
        0
    };
    state.emit(
        "banner",
        Some(&id),
        json!({
            "kind": "info",
            "message": format!(
                "บีบอัดบริบทสำเร็จ ({compacted_count} ข้อความ -> สรุป {} ตัวอักษร, ลดลง ~{}%)",
                after_chars,
                saved_pct.max(0)
            )
        }),
    );

    Json(json!({
        "ok": true,
        "skipped": false,
        "message": msg,
        "compacted_count": compacted_count,
        "before_chars": before_chars,
        "after_chars": after_chars,
        "used_llm": used_llm,
    }))
    .into_response()
}

async fn compact_chat(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<CompactBody>>,
) -> Response {
    let req = body.map(|b| b.0).unwrap_or_default();
    run_compact_for_chat(
        state,
        id,
        req.provider_id,
        req.model,
        req.focus.unwrap_or_default(),
    )
    .await
}

async fn send_message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<SendMessageBody>,
) -> Response {
    if body.content.trim().is_empty() && body.attachments.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "empty message");
    }
    if body.attachments.len() > 5 {
        return err_json(StatusCode::BAD_REQUEST, "max 5 attachments per message");
    }

    // Direct /compact command support (including queued /compact messages)
    if body.attachments.is_empty() {
        if let Some(focus) = parse_compact_slash_command(&body.content) {
            return run_compact_for_chat(state, id, body.provider_id, body.model, focus).await;
        }
    }

    let Some((mut chat, snapshot)) = state.store.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "chat not found");
    };

    let provider_id = body
        .provider_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.provider_id)
        .to_string();
    let model = body
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.model)
        .to_string();

    if provider_id != chat.provider_id || model != chat.model {
        if let Ok(Some(updated)) =
            state
                .store
                .update_chat_meta(&id, None, Some(&provider_id), Some(&model), None)
        {
            chat = updated;
        }
    }

    let all_skills = state.store.list_skills().unwrap_or_default();
    let (slash_skill_ids, slash_skill_names, remainder) =
        parse_leading_slash_skills(body.content.trim(), &all_skills);

    let mut effective_skill_ids = body.skill_ids;
    for sid in slash_skill_ids {
        if !effective_skill_ids.contains(&sid) {
            effective_skill_ids.push(sid);
        }
    }

    let user_msg = match state.store.append_message(
        &id,
        "user",
        body.content.trim(),
        &body.attachments,
        Some(&provider_id),
        Some(&model),
        None,
    ) {
        Ok(m) => m,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    state.emit("message_created", Some(&id), json!(user_msg));

    let effective_prompt = if !slash_skill_names.is_empty() && remainder.is_empty() {
        let joined = slash_skill_names
            .iter()
            .map(|n| format!("/{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "{}\n\n[SLASH SKILL ACTIVATED: {} — กรุณาเริ่มทำงานตามขั้นตอนของสกิลนี้ทันทีจากบริบทแชท/เกมที่มีอยู่ตอนนี้ (หากเป็น /grill-me ให้เริ่มถาม Round 1 พร้อมตัวเลือกและคำแนะนำทันทีโดยยังไม่เขียนโค้ด)]",
            body.content.trim(),
            joined
        )
    } else {
        body.content.trim().to_string()
    };

    spawn_ai_turn(
        state,
        id,
        chat,
        snapshot,
        provider_id,
        model,
        effective_prompt,
        body.attachments,
        effective_skill_ids,
        None,
    );

    Json(json!({ "ok": true, "message": user_msg })).into_response()
}

#[derive(Deserialize, Default)]
struct ResumeBody {
    provider_id: Option<String>,
    model: Option<String>,
    message_id: Option<String>,
    #[serde(default)]
    skill_ids: Vec<String>,
}

struct ResumeSeed {
    message_id: String,
    checkpoint_note: String,
    prior_text: String,
    prior_tool_calls: Vec<Value>,
    prior_plan_steps: Vec<Value>,
    prior_duration_ms: u64,
}

fn strip_interruption_notice(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("เกิดข้อผิดพลาด:")
        || trimmed == "ยกเลิกการสร้างคำตอบแล้ว"
        || trimmed == "(ไม่มีข้อความตอบกลับจากโมเดล)"
    {
        return String::new();
    }
    let mut lines: Vec<&str> = trimmed.lines().collect();
    while let Some(last) = lines.last() {
        let l = last.trim();
        if l.is_empty()
            || l.starts_with("> *(เกิดข้อผิดพลาดระหว่างทาง:")
            || l.starts_with("> *(หยุดการสร้างคำตอบระหว่างทาง")
        {
            lines.pop();
        } else {
            break;
        }
    }
    lines.join("\n").trim().to_string()
}

pub fn build_resume_checkpoint(msg: &MessageRecord) -> (String, Vec<Value>) {
    let mut lines = Vec::new();
    lines.push("[RESUME CHECKPOINT — งานก่อนหน้าถูกตัด/หยุดกลางคัน กรุณาทำต่อจากจุดนี้ทันทีโดยไม่ต้องเริ่มตรวจซ้ำ]".to_string());

    let mut seed_plan: Vec<Value> = Vec::new();
    if let Some(usage) = msg.usage.as_ref() {
        if let Some(steps) = usage.get("plan_steps").and_then(|v| v.as_array()) {
            if !steps.is_empty() {
                lines.push("\n### Saved Plan Steps:".to_string());
                for s in steps {
                    let title = s["title"].as_str().unwrap_or("").trim();
                    let st = s["status"].as_str().unwrap_or("pending").trim();
                    if !title.is_empty() {
                        lines.push(format!("- [{st}] {title}"));
                        seed_plan.push(json!({ "title": title, "status": st }));
                    }
                }
            }
        }
        if let Some(calls) = usage.get("tool_calls").and_then(|v| v.as_array()) {
            if !calls.is_empty() {
                lines.push("\n### Already Completed Tool Calls (do NOT re-run unless live state changed):".to_string());
                let start = calls.len().saturating_sub(14);
                let mut budget_chars = 6500usize;
                for tc in &calls[start..] {
                    let name = tc["name"].as_str().unwrap_or("tool");
                    let ok = tc["ok"].as_bool().unwrap_or(true);
                    let summary = tc["summary"].as_str().unwrap_or("");
                    let header = format!("- `{name}` (ok={ok}): {summary}");
                    lines.push(header);
                    if let Some(preview) = tc["output_preview"].as_str() {
                        let p_trim = preview.trim();
                        if !p_trim.is_empty() && budget_chars > 200 {
                            let cap = budget_chars.min(850);
                            let clipped: String = if p_trim.chars().count() > cap {
                                format!("{}...", p_trim.chars().take(cap).collect::<String>())
                            } else {
                                p_trim.to_string()
                            };
                            budget_chars = budget_chars.saturating_sub(clipped.len());
                            lines.push(format!("  output: {clipped}"));
                        }
                    }
                }
            }
        }
    }

    let partial = strip_interruption_notice(&msg.content);
    if !partial.is_empty() {
        let tail: String = if partial.chars().count() > 1400 {
            let skip = partial.chars().count() - 1400;
            format!("...{}", partial.chars().skip(skip).collect::<String>())
        } else {
            partial
        };
        lines.push(format!("\n### Partial Output Already Shown Before Interruption:\n{tail}"));
    }

    lines.push("\nกรุณาดำเนินการต่อจากขั้นตอนที่ค้างอยู่ อัปเดต update_plan ต่อจากแผนเดิม และส่งคำตอบ/โค้ดที่สมบูรณ์เป็นภาษาไทยทันที".to_string());
    (lines.join("\n"), seed_plan)
}

async fn resume_generation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<ResumeBody>>,
) -> Response {
    let req = body.map(|b| b.0).unwrap_or_default();
    let Some((mut chat, snapshot)) = state.store.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "chat not found");
    };

    let provider_id = req
        .provider_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.provider_id)
        .to_string();
    let model = req
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&chat.model)
        .to_string();

    if provider_id != chat.provider_id || model != chat.model {
        if let Ok(Some(updated)) =
            state
                .store
                .update_chat_meta(&id, None, Some(&provider_id), Some(&model), None)
        {
            chat = updated;
        }
    }

    let messages = state.store.list_messages(&id).unwrap_or_default();
    if messages.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "no messages to resume");
    }

    // Case 1: App stopped before AI even created a draft row (last message is user's prompt)
    if req.message_id.is_none() && messages.last().map(|m| m.role.as_str()) == Some("user") {
        let last_user = messages.last().unwrap().clone();
        spawn_ai_turn(
            state,
            id,
            chat,
            snapshot,
            provider_id,
            model,
            last_user.content.clone(),
            last_user.attachments.clone(),
            req.skill_ids,
            None,
        );
        return Json(json!({ "ok": true, "resumed": true, "message": last_user })).into_response();
    }

    // Case 2: Resume IN-PLACE on the exact interrupted assistant message (no duplicate bubbles / no fake user prompt)
    let target_assistant = if let Some(ref mid) = req.message_id {
        messages
            .iter()
            .find(|m| m.id == *mid && m.role == "assistant")
            .cloned()
    } else {
        messages
            .iter()
            .rev()
            .find(|m| m.role == "assistant")
            .cloned()
    };

    let Some(interrupted_msg) = target_assistant else {
        return err_json(StatusCode::BAD_REQUEST, "no interrupted assistant message found");
    };

    let (checkpoint_note, seed_plan) = build_resume_checkpoint(&interrupted_msg);
    let prior_tool_calls: Vec<Value> = interrupted_msg
        .usage
        .as_ref()
        .and_then(|u| u.get("tool_calls"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let prior_duration_ms = interrupted_msg
        .usage
        .as_ref()
        .and_then(|u| u.get("duration_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let prior_text = strip_interruption_notice(&interrupted_msg.content);

    // Mark the existing message back into streaming state in DB so reloads never lose it
    let resume_usage = json!({
        "streaming": true,
        "duration_ms": prior_duration_ms,
        "tool_calls": prior_tool_calls,
        "plan_steps": seed_plan,
    });
    let _ = state.store.update_message(
        &interrupted_msg.id,
        &id,
        &prior_text,
        Some(&resume_usage),
    );

    let last_user_text = messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_else(|| "ทำต่อจากจุดที่ค้างให้เสร็จสมบูรณ์".into());

    let seed = ResumeSeed {
        message_id: interrupted_msg.id.clone(),
        checkpoint_note,
        prior_text,
        prior_tool_calls,
        prior_plan_steps: seed_plan,
        prior_duration_ms,
    };

    spawn_ai_turn(
        state,
        id,
        chat,
        snapshot,
        provider_id,
        model,
        last_user_text,
        Vec::new(),
        req.skill_ids,
        Some(seed),
    );

    Json(json!({ "ok": true, "resumed": true, "message_id": interrupted_msg.id })).into_response()
}

struct LiveDraft {
    msg_id: Option<String>,
    text: String,
    tool_calls: Vec<Value>,
    plan_steps: Vec<Value>,
    last_flush: std::time::Instant,
}

#[allow(clippy::too_many_arguments)]
async fn execute_single_provider_turn<F>(
    bg_state: &AppState,
    chat_id: &str,
    settings: &AppSettings,
    chat: &ChatSummary,
    snapshot: Option<&Value>,
    provider_id: &str,
    model: &str,
    effective_user_text: &str,
    attachments: &[AttachmentItem],
    pinned_skill_ids: &[String],
    prior_history: &[MessageRecord],
    rotation_strategy: &str,
    seed_tool_calls: &[Value],
    seed_plan_steps: &[Value],
    draft: std::sync::Arc<std::sync::Mutex<LiveDraft>>,
    flush_draft: F,
    cancel: tokio_util::sync::CancellationToken,
) -> Result<(String, Option<Value>, Option<String>), anyhow::Error>
where
    F: Fn(&mut LiveDraft, bool) + Clone + Send + Sync + 'static,
{
    let (pool_accounts, pool_cooldown_hint) = crate::account_pool::select_candidate_accounts(
        &bg_state.store,
        provider_id,
        model,
        rotation_strategy,
        &bg_state.account_rr_cursor,
    );

    if provider_id == "opencode" {
        if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
            return Err(anyhow::anyhow!(pool_cooldown_hint.unwrap()));
        }
        let candidates: Vec<Option<crate::models::AiAccountRecord>> = if !pool_accounts.is_empty() {
            pool_accounts.into_iter().map(Some).collect()
        } else {
            vec![None]
        };
        let mut final_res: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
            Err(anyhow::anyhow!("no OpenCode account available"));
        for (attempt_idx, acc_opt) in candidates.iter().enumerate() {
            if let Some(acc) = acc_opt {
                if attempt_idx > 0 {
                    {
                        let mut d = draft.lock().expect("draft lock");
                        d.text.clear();
                        flush_draft(&mut d, true);
                    }
                    bg_state.emit("ai_reset_stream", Some(chat_id), json!({ "chat_id": chat_id }));
                    bg_state.emit(
                        "ai_status",
                        Some(chat_id),
                        json!({
                            "chat_id": chat_id,
                            "phase": "failover",
                            "label": format!("บัญชีเดิมติด limit — สลับไปใช้ '{}' อัตโนมัติ...", acc.label),
                            "at_ms": Utc::now().timestamp_millis(),
                        }),
                    );
                }
            }
            let prof_path = acc_opt
                .as_ref()
                .map(|a| a.profile_dir.trim())
                .filter(|s| !s.is_empty())
                .map(std::path::PathBuf::from);
            let st_delta = bg_state.clone();
            let cid_delta = chat_id.to_string();
            let draft_delta = draft.clone();
            let flusher = flush_draft.clone();
            let attempt = run_opencode_turn(
                bg_state,
                settings,
                chat,
                snapshot,
                effective_user_text,
                attachments,
                pinned_skill_ids,
                model,
                prof_path.as_deref(),
                cancel.clone(),
                move |delta| {
                    {
                        let mut d = draft_delta.lock().expect("draft lock");
                        d.text.push_str(delta);
                        flusher(&mut d, false);
                    }
                    st_delta.emit("ai_delta", Some(&cid_delta), json!({ "chat_id": cid_delta, "delta": delta }));
                },
            )
            .await
            .map(|o| (o.text, o.usage, o.session_id));

            match attempt {
                Ok(ok) => {
                    if let Some(acc) = acc_opt {
                        let _ = bg_state.store.record_account_success(&acc.id, model);
                    }
                    final_res = Ok(ok);
                    break;
                }
                Err(err) => {
                    let err_s = err.to_string();
                    if let Some(acc) = acc_opt {
                        let dec = crate::account_pool::classify_fallback_error(None, &err_s, acc.backoff_level);
                        if dec.should_fallback {
                            let _ = bg_state.store.record_account_error(
                                &acc.id,
                                model,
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
        return final_res;
    }

    if crate::cli_agents::is_cli_agent_provider(provider_id) {
        if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
            return Err(anyhow::anyhow!(pool_cooldown_hint.unwrap()));
        }
        let candidates: Vec<Option<crate::models::AiAccountRecord>> = if !pool_accounts.is_empty() {
            pool_accounts.into_iter().map(Some).collect()
        } else {
            vec![None]
        };
        let mut final_res: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
            Err(anyhow::anyhow!("no CLI account available"));
        for (attempt_idx, acc_opt) in candidates.iter().enumerate() {
            if let Some(acc) = acc_opt {
                if attempt_idx > 0 {
                    {
                        let mut d = draft.lock().expect("draft lock");
                        d.text.clear();
                        flush_draft(&mut d, true);
                    }
                    bg_state.emit("ai_reset_stream", Some(chat_id), json!({ "chat_id": chat_id }));
                    bg_state.emit(
                        "ai_status",
                        Some(chat_id),
                        json!({
                            "chat_id": chat_id,
                            "phase": "failover",
                            "label": format!("บัญชีเดิมติด limit — สลับไปใช้ '{}' อัตโนมัติ...", acc.label),
                            "at_ms": Utc::now().timestamp_millis(),
                        }),
                    );
                }
            }
            let prof_path = acc_opt
                .as_ref()
                .map(|a| a.profile_dir.trim())
                .filter(|s| !s.is_empty())
                .map(std::path::PathBuf::from);
            let st_delta = bg_state.clone();
            let cid_delta = chat_id.to_string();
            let draft_delta = draft.clone();
            let flusher = flush_draft.clone();
            let attempt = crate::cli_agents::run_cli_agent_turn(
                bg_state,
                settings,
                chat,
                snapshot,
                provider_id,
                model,
                effective_user_text,
                attachments,
                pinned_skill_ids,
                prof_path.as_deref(),
                cancel.clone(),
                move |delta| {
                    {
                        let mut d = draft_delta.lock().expect("draft lock");
                        d.text.push_str(delta);
                        flusher(&mut d, false);
                    }
                    st_delta.emit("ai_delta", Some(&cid_delta), json!({ "chat_id": cid_delta, "delta": delta }));
                },
            )
            .await
            .map(|o| (o.text, o.usage, None));

            match attempt {
                Ok(ok) => {
                    if let Some(acc) = acc_opt {
                        let _ = bg_state.store.record_account_success(&acc.id, model);
                    }
                    final_res = Ok(ok);
                    break;
                }
                Err(err) => {
                    let err_s = err.to_string();
                    if let Some(acc) = acc_opt {
                        let dec = crate::account_pool::classify_fallback_error(None, &err_s, acc.backoff_level);
                        if dec.should_fallback {
                            let _ = bg_state.store.record_account_error(
                                &acc.id,
                                model,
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
        return final_res;
    }

    let Some(prov) = bg_state.store.get_provider(provider_id).ok().flatten() else {
        return Err(anyhow::anyhow!(
            "ไม่พบผู้ให้บริการ AI '{}' — กรุณาเพิ่มผู้ให้บริการในหน้าตั้งค่าหรือเลือก OpenCode",
            provider_id
        ));
    };

    if pool_accounts.is_empty() && pool_cooldown_hint.is_some() {
        return Err(anyhow::anyhow!(pool_cooldown_hint.unwrap()));
    }
    if pool_accounts.is_empty()
        && prov.api_key.trim().is_empty()
        && !bg_state
            .store
            .list_accounts_for_provider(provider_id)
            .unwrap_or_default()
            .is_empty()
    {
        return Err(anyhow::anyhow!(
            "บัญชีทั้งหมดของ '{}' ถูกปิดใช้งานอยู่ใน Pool — เปิดใช้งานอย่างน้อย 1 บัญชีในหน้า ตั้งค่า > ล็อกอิน AI",
            prov.name
        ));
    }

    let skills = bg_state.store.list_skills().unwrap_or_default();
    let sys = build_roblox_system_prompt(
        chat,
        if settings.include_snapshot_in_prompt { snapshot } else { None },
        &settings.custom_system_prompt,
        &settings.custom_system_prompt_mode,
        &skills,
        pinned_skill_ids,
    );

    let candidates: Vec<(Option<crate::models::AiAccountRecord>, ProviderConfig)> =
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

    let mut final_res: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
        Err(anyhow::anyhow!("no account available"));

    for (attempt_idx, (acc_opt, eff_prov)) in candidates.iter().enumerate() {
        if let Some(acc) = acc_opt {
            if attempt_idx > 0 {
                {
                    let mut d = draft.lock().expect("draft lock");
                    d.text.clear();
                    flush_draft(&mut d, true);
                }
                bg_state.emit("ai_reset_stream", Some(chat_id), json!({ "chat_id": chat_id }));
                bg_state.emit(
                    "ai_status",
                    Some(chat_id),
                    json!({
                        "chat_id": chat_id,
                        "phase": "failover",
                        "label": format!("บัญชีเดิมติด limit — สลับไปใช้ '{}' อัตโนมัติ...", acc.label),
                        "at_ms": Utc::now().timestamp_millis(),
                    }),
                );
            }
        }
        let st_delta = bg_state.clone();
        let cid_delta = chat_id.to_string();
        let draft_delta = draft.clone();
        let flusher_delta = flush_draft.clone();
        let st_tool = bg_state.clone();
        let cid_tool = chat_id.to_string();
        let draft_tool = draft.clone();
        let flusher_tool = flush_draft.clone();
        let attempt = run_agent_provider_completion(
            bg_state,
            chat_id,
            eff_prov,
            model,
            &sys,
            prior_history,
            cancel.clone(),
            move |delta| {
                {
                    let mut d = draft_delta.lock().expect("draft lock");
                    d.text.push_str(delta);
                    flusher_delta(&mut d, false);
                }
                st_delta.emit("ai_delta", Some(&cid_delta), json!({ "chat_id": cid_delta, "delta": delta }));
            },
            move |ev| match ev {
                AgentToolEvent::Status { phase, label } => {
                    st_tool.emit(
                        "ai_status",
                        Some(&cid_tool),
                        json!({
                            "chat_id": cid_tool,
                            "phase": phase,
                            "label": label,
                            "at_ms": Utc::now().timestamp_millis(),
                        }),
                    );
                }
                AgentToolEvent::PlanUpdated(steps) => {
                    let steps_val: Vec<Value> = steps
                        .iter()
                        .map(|s| json!({ "title": s.title, "status": s.status }))
                        .collect();
                    {
                        let mut d = draft_tool.lock().expect("draft lock");
                        d.plan_steps = steps_val.clone();
                        flusher_tool(&mut d, true);
                    }
                    st_tool.emit("ai_plan", Some(&cid_tool), json!({ "chat_id": cid_tool, "steps": steps_val }));
                }
                AgentToolEvent::ResetStream => {
                    {
                        let mut d = draft_tool.lock().expect("draft lock");
                        d.text.clear();
                        flusher_tool(&mut d, true);
                    }
                    st_tool.emit("ai_reset_stream", Some(&cid_tool), json!({ "chat_id": cid_tool }));
                }
                AgentToolEvent::Started { id, name, running_label, arguments } => {
                    st_tool.emit(
                        "ai_tool_call",
                        Some(&cid_tool),
                        json!({
                            "chat_id": cid_tool,
                            "id": id,
                            "name": name,
                            "running_label": running_label,
                            "arguments": arguments,
                            "status": "running",
                            "started_at_ms": Utc::now().timestamp_millis(),
                        }),
                    );
                }
                AgentToolEvent::Finished(rec) => {
                    let output_preview = format_tool_output_preview(&rec.output, 2400);
                    let summary_obj = json!({
                        "id": rec.id,
                        "name": rec.name,
                        "running_label": rec.running_label,
                        "done_label": rec.done_label,
                        "arguments": rec.arguments,
                        "ok": rec.ok,
                        "summary": rec.summary,
                        "output_preview": output_preview,
                        "duration_ms": rec.duration_ms,
                    });
                    {
                        let mut d = draft_tool.lock().expect("draft lock");
                        d.tool_calls.push(summary_obj);
                        flusher_tool(&mut d, true);
                    }
                    st_tool.emit(
                        "ai_tool_result",
                        Some(&cid_tool),
                        json!({
                            "chat_id": cid_tool,
                            "id": rec.id,
                            "name": rec.name,
                            "running_label": rec.running_label,
                            "done_label": rec.done_label,
                            "arguments": rec.arguments,
                            "status": if rec.ok { "done" } else { "error" },
                            "ok": rec.ok,
                            "summary": rec.summary,
                            "output_preview": output_preview,
                            "duration_ms": rec.duration_ms,
                        }),
                    );
                }
            },
        )
        .await;

        match attempt {
            Ok(out) => {
                if let Some(acc) = acc_opt {
                    let _ = bg_state.store.record_account_success(&acc.id, model);
                }
                let mut tool_summaries: Vec<Value> = seed_tool_calls.to_vec();
                for r in &out.tool_calls {
                    tool_summaries.push(json!({
                        "id": r.id,
                        "name": r.name,
                        "running_label": r.running_label,
                        "done_label": r.done_label,
                        "arguments": r.arguments,
                        "ok": r.ok,
                        "summary": r.summary,
                        "output_preview": format_tool_output_preview(&r.output, 2400),
                        "duration_ms": r.duration_ms,
                    }));
                }
                let finalized_plan: Vec<Value> = if !out.plan_steps.is_empty() {
                    out.plan_steps
                        .iter()
                        .map(|s| {
                            let st = if s.status == "in_progress" { "done" } else { s.status.as_str() };
                            json!({ "title": s.title, "status": st })
                        })
                        .collect()
                } else {
                    seed_plan_steps
                        .iter()
                        .map(|s| {
                            let title = s["title"].as_str().unwrap_or("");
                            let raw_st = s["status"].as_str().unwrap_or("done");
                            let st = if raw_st == "in_progress" { "done" } else { raw_st };
                            json!({ "title": title, "status": st })
                        })
                        .collect()
                };
                let merged_usage = if tool_summaries.is_empty() && finalized_plan.is_empty() {
                    out.usage
                } else {
                    let mut map = match out.usage {
                        Some(Value::Object(m)) => m,
                        _ => serde_json::Map::new(),
                    };
                    if !tool_summaries.is_empty() {
                        map.insert("tool_calls".into(), Value::Array(tool_summaries));
                    }
                    if !finalized_plan.is_empty() {
                        map.insert("plan_steps".into(), Value::Array(finalized_plan));
                    }
                    Some(Value::Object(map))
                };
                final_res = Ok((out.text, merged_usage, None));
                break;
            }
            Err(err) => {
                let err_s = err.to_string();
                if let Some(acc) = acc_opt {
                    let dec = crate::account_pool::classify_fallback_error(None, &err_s, acc.backoff_level);
                    if dec.should_fallback {
                        let _ = bg_state.store.record_account_error(
                            &acc.id,
                            model,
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

#[allow(clippy::too_many_arguments)]
fn spawn_ai_turn(
    state: AppState,
    chat_id: String,
    chat: ChatSummary,
    snapshot: Option<Value>,
    provider_id: String,
    model: String,
    user_text: String,
    attachments: Vec<AttachmentItem>,
    pinned_skill_ids: Vec<String>,
    resume_seed: Option<ResumeSeed>,
) {
    let (run_id, cancel) = state.register_run(&chat_id);
    let bg_state = state;

    tokio::spawn(async move {
        let turn_started = std::time::Instant::now();
        let now_ms = Utc::now().timestamp_millis();
        let settings = bg_state.store.get_settings().unwrap_or_default();

        let prior_duration_ms = resume_seed.as_ref().map(|s| s.prior_duration_ms).unwrap_or(0);
        let started_at_ms = now_ms - prior_duration_ms as i64;
        let resuming_msg_id = resume_seed.as_ref().map(|s| s.message_id.clone());
        let seed_tool_calls = resume_seed
            .as_ref()
            .map(|s| s.prior_tool_calls.clone())
            .unwrap_or_default();
        let seed_plan_steps = resume_seed
            .as_ref()
            .map(|s| s.prior_plan_steps.clone())
            .unwrap_or_default();
        let seed_prior_text = resume_seed
            .as_ref()
            .map(|s| s.prior_text.clone())
            .unwrap_or_default();

        // Snapshot history BEFORE streaming; when resuming in-place, omit the interrupted error bubble
        // itself and attach the structured checkpoint onto the last user turn in-memory only.
        let mut prior_history = bg_state.store.list_messages(&chat_id).unwrap_or_default();
        if let Some(ref rid) = resuming_msg_id {
            prior_history.retain(|m| &m.id != rid);
        }
        let effective_user_text = if let Some(ref seed) = resume_seed {
            if let Some(last_u) = prior_history.iter_mut().rev().find(|m| m.role == "user") {
                last_u.content = format!("{}\n\n{}", last_u.content, seed.checkpoint_note);
            }
            format!("{user_text}\n\n{}", seed.checkpoint_note)
        } else {
            if let Some(last_u) = prior_history.iter_mut().rev().find(|m| m.role == "user") {
                if user_text != last_u.content && !user_text.trim().is_empty() {
                    last_u.content = user_text.clone();
                }
            }
            user_text.clone()
        };

        let draft = std::sync::Arc::new(std::sync::Mutex::new(LiveDraft {
            msg_id: resuming_msg_id.clone(),
            text: String::new(),
            tool_calls: seed_tool_calls.clone(),
            plan_steps: seed_plan_steps.clone(),
            last_flush: std::time::Instant::now(),
        }));

        let flush_draft = {
            let store = bg_state.store.clone();
            let cid = chat_id.clone();
            let pid = provider_id.clone();
            let mdl = model.clone();
            move |d: &mut LiveDraft, force: bool| {
                if !force && d.last_flush.elapsed() < Duration::from_millis(500) {
                    return;
                }
                if d.text.is_empty() && d.tool_calls.is_empty() && d.plan_steps.is_empty() {
                    return;
                }
                let usage_val = json!({
                    "streaming": true,
                    "duration_ms": prior_duration_ms + turn_started.elapsed().as_millis() as u64,
                    "tool_calls": d.tool_calls,
                    "plan_steps": d.plan_steps,
                });
                if let Some(ref mid) = d.msg_id {
                    let _ = store.update_message(mid, &cid, &d.text, Some(&usage_val));
                } else if let Ok(created) = store.append_message(
                    &cid,
                    "assistant",
                    &d.text,
                    &[],
                    Some(&pid),
                    Some(&mdl),
                    Some(&usage_val),
                ) {
                    d.msg_id = Some(created.id);
                }
                d.last_flush = std::time::Instant::now();
            }
        };

        bg_state.emit(
            "ai_start",
            Some(&chat_id),
            json!({
                "chat_id": chat_id,
                "provider_id": provider_id,
                "model": model,
                "started_at_ms": started_at_ms,
                "resuming_message_id": resuming_msg_id,
                "seed_tool_calls": seed_tool_calls,
                "seed_plan_steps": seed_plan_steps,
            }),
        );
        if !seed_plan_steps.is_empty() {
            bg_state.emit(
                "ai_plan",
                Some(&chat_id),
                json!({
                    "chat_id": chat_id,
                    "steps": seed_plan_steps,
                }),
            );
        }

        let rotation_strategy = settings.account_rotation_strategy.clone();
        // Expand Combo models (`provider_id == "combo"` or `combo/<name>`) across multiple providers
        let (effective_provider_id, effective_model, combo_targets) =
            if provider_id == "combo" || model.trim().starts_with("combo/") {
                let targets = crate::combos::resolve_route_targets(&bg_state, &model, None);
                if let Some(first) = targets.first() {
                    (first.provider_id.clone(), first.model.clone(), targets)
                } else {
                    (provider_id.clone(), model.clone(), Vec::new())
                }
            } else {
                (provider_id.clone(), model.clone(), Vec::new())
            };

        let result: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
            if !combo_targets.is_empty() && combo_targets.len() > 1 {
                let mut final_res: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
                    Err(anyhow::anyhow!("ไม่พบสเต็ปใน Combo ที่พร้อมใช้งาน"));
                for (step_idx, step) in combo_targets.iter().enumerate() {
                    if step_idx > 0 {
                        {
                            let mut d = draft.lock().expect("draft lock");
                            d.text.clear();
                            flush_draft(&mut d, true);
                        }
                        bg_state.emit("ai_reset_stream", Some(&chat_id), json!({ "chat_id": chat_id }));
                        bg_state.emit(
                            "ai_status",
                            Some(&chat_id),
                            json!({
                                "chat_id": chat_id,
                                "phase": "failover",
                                "label": format!("Combo สลับไป {}:{} อัตโนมัติ...", step.provider_id, step.model),
                                "at_ms": Utc::now().timestamp_millis(),
                            }),
                        );
                    }
                    let attempt = execute_single_provider_turn(
                        &bg_state,
                        &chat_id,
                        &settings,
                        &chat,
                        snapshot.as_ref(),
                        &step.provider_id,
                        &step.model,
                        &effective_user_text,
                        &attachments,
                        &pinned_skill_ids,
                        &prior_history,
                        &rotation_strategy,
                        &seed_tool_calls,
                        &seed_plan_steps,
                        draft.clone(),
                        flush_draft.clone(),
                        cancel.clone(),
                    )
                    .await;
                    match attempt {
                        Ok(ok) => {
                            final_res = Ok(ok);
                            break;
                        }
                        Err(e) => {
                            final_res = Err(e);
                        }
                    }
                }
                final_res
            } else {
                execute_single_provider_turn(
                    &bg_state,
                    &chat_id,
                    &settings,
                    &chat,
                    snapshot.as_ref(),
                    &effective_provider_id,
                    &effective_model,
                    &effective_user_text,
                    &attachments,
                    &pinned_skill_ids,
                    &prior_history,
                    &rotation_strategy,
                    &seed_tool_calls,
                    &seed_plan_steps,
                    draft.clone(),
                    flush_draft.clone(),
                    cancel.clone(),
                )
                .await
            };

        let is_current_run = bg_state.clear_run(&chat_id, run_id);

        let (draft_id, partial_text, partial_tools, partial_plan) = {
            let d = draft.lock().expect("draft lock");
            (
                d.msg_id.clone(),
                if d.text.trim().is_empty() {
                    seed_prior_text.clone()
                } else {
                    d.text.clone()
                },
                d.tool_calls.clone(),
                d.plan_steps.clone(),
            )
        };
        let total_duration_ms = prior_duration_ms + turn_started.elapsed().as_millis() as u64;

        let save_final = |content: &str, usage_opt: Option<&Value>| {
            if let Some(ref mid) = draft_id {
                bg_state
                    .store
                    .update_message(mid, &chat_id, content, usage_opt)
                    .ok()
                    .flatten()
            } else {
                bg_state
                    .store
                    .append_message(
                        &chat_id,
                        "assistant",
                        content,
                        &[],
                        Some(&provider_id),
                        Some(&model),
                        usage_opt,
                    )
                    .ok()
            }
        };

        match result {
            Ok((text, usage, oc_sid)) => {
                let final_usage = match usage {
                    Some(Value::Object(mut map)) => {
                        map.insert("duration_ms".into(), json!(total_duration_ms));
                        map.insert("streaming".into(), json!(false));
                        Some(Value::Object(map))
                    }
                    _ => Some(json!({
                        "duration_ms": total_duration_ms,
                        "streaming": false,
                    })),
                };
                if let Some(ref sid) = oc_sid {
                    let _ = bg_state
                        .store
                        .update_chat_meta(&chat_id, None, None, None, Some(sid));
                }
                let final_text = if text.trim().is_empty() {
                    "(ไม่มีข้อความตอบกลับจากโมเดล)".to_string()
                } else {
                    text
                };
                if let Some(msg) = save_final(&final_text, final_usage.as_ref()) {
                    if is_current_run {
                        bg_state.emit("ai_done", Some(&chat_id), json!({ "message": msg }));
                    } else {
                        bg_state.emit("message_created", Some(&chat_id), json!(msg));
                    }
                }
            }
            Err(err) => {
                let err_msg = format!("{err:#}");
                let has_partial = !partial_text.trim().is_empty() || !partial_tools.is_empty();
                let display = if has_partial {
                    let suffix = if err_msg == "cancelled" {
                        "> *(หยุดการสร้างคำตอบระหว่างทาง — เก็บข้อความที่สร้างไว้แล้ว)*".to_string()
                    } else {
                        format!("> *(เกิดข้อผิดพลาดระหว่างทาง: {err_msg})*")
                    };
                    if partial_text.trim().is_empty() {
                        suffix
                    } else {
                        format!("{partial_text}\n\n{suffix}")
                    }
                } else if err_msg == "cancelled" {
                    "ยกเลิกการสร้างคำตอบแล้ว".to_string()
                } else {
                    format!("เกิดข้อผิดพลาด: {err_msg}")
                };
                let err_usage = json!({
                    "duration_ms": total_duration_ms,
                    "streaming": false,
                    "partial": has_partial,
                    "tool_calls": partial_tools,
                    "plan_steps": partial_plan,
                });
                if let Some(msg) = save_final(&display, Some(&err_usage)) {
                    // Never clobber a newer active run's live UI with a superseded run's cancel event
                    if is_current_run {
                        bg_state.emit(
                            "ai_error",
                            Some(&chat_id),
                            json!({ "error": err_msg, "message": msg }),
                        );
                    }
                }
            }
        }
    });
}

async fn cancel_generation(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    let cancelled = state.cancel_run(&id);
    Json(json!({ "cancelled": cancelled }))
}

async fn list_providers(State(state): State<AppState>) -> Response {
    match state.store.list_providers() {
        Ok(providers) => Json(json!({ "providers": providers })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ProviderBody {
    id: Option<String>,
    name: String,
    kind: String,
    base_url: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    default_model: String,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_true() -> bool {
    true
}

async fn create_provider(
    State(state): State<AppState>,
    Json(body): Json<ProviderBody>,
) -> Response {
    if body.name.trim().is_empty() || body.base_url.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "name and base_url are required");
    }
    let id = body
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("prov_{}", uuid::Uuid::new_v4().simple()));
    let mut models = body.models;
    if !body.default_model.trim().is_empty() && !models.contains(&body.default_model) {
        models.insert(0, body.default_model.trim().to_string());
    }
    let prov = ProviderConfig {
        id,
        name: body.name.trim().to_string(),
        kind: body.kind.trim().to_string(),
        base_url: body.base_url.trim().to_string(),
        api_key: body.api_key.trim().to_string(),
        default_model: body.default_model.trim().to_string(),
        models,
        enabled: body.enabled,
        created_at: Utc::now().to_rfc3339(),
    };
    match state.store.upsert_provider(&prov) {
        Ok(saved) => Json(json!({ "provider": saved })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn update_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ProviderBody>,
) -> Response {
    if body.name.trim().is_empty() || body.base_url.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "name and base_url are required");
    }
    let existing = state.store.get_provider(&id).ok().flatten();
    let created_at = existing
        .as_ref()
        .map(|p| p.created_at.clone())
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let mut models = body.models;
    if !body.default_model.trim().is_empty() && !models.contains(&body.default_model) {
        models.insert(0, body.default_model.trim().to_string());
    }
    let prov = ProviderConfig {
        id,
        name: body.name.trim().to_string(),
        kind: body.kind.trim().to_string(),
        base_url: body.base_url.trim().to_string(),
        api_key: body.api_key.trim().to_string(),
        default_model: body.default_model.trim().to_string(),
        models,
        enabled: body.enabled,
        created_at,
    };
    match state.store.upsert_provider(&prov) {
        Ok(saved) => Json(json!({ "provider": saved })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_provider(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.delete_provider(&id) {
        Ok(true) => Json(json!({ "deleted": true })).into_response(),
        Ok(false) => err_json(StatusCode::NOT_FOUND, "provider not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn list_skills(State(state): State<AppState>) -> Response {
    match state.store.list_skills() {
        Ok(skills) => Json(json!({ "skills": skills })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct SkillBody {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    content: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    always_active: bool,
    #[serde(default)]
    linked_skill_ids: Option<Vec<String>>,
}

async fn create_skill(State(state): State<AppState>, Json(body): Json<SkillBody>) -> Response {
    if body.name.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "skill name is required");
    }
    let now = Utc::now().to_rfc3339();
    let skill = SkillRecord {
        id: format!("skill_{}", uuid::Uuid::new_v4().simple()),
        name: body.name.trim().to_string(),
        description: body.description.trim().to_string(),
        content: body.content.trim().to_string(),
        enabled: body.enabled,
        always_active: body.always_active,
        linked_skill_ids: body.linked_skill_ids.unwrap_or_default(),
        created_at: now.clone(),
        updated_at: now,
    };
    match state.store.upsert_skill(&skill) {
        Ok(saved) => Json(json!({ "skill": saved })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn update_skill(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<SkillBody>,
) -> Response {
    if body.name.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "skill name is required");
    }
    let existing = state.store.get_skill(&id).ok().flatten();
    let now = Utc::now().to_rfc3339();
    let created_at = existing
        .as_ref()
        .map(|s| s.created_at.clone())
        .unwrap_or_else(|| now.clone());
    let linked_skill_ids = body.linked_skill_ids.unwrap_or_else(|| {
        existing
            .as_ref()
            .map(|s| s.linked_skill_ids.clone())
            .unwrap_or_default()
    });
    let skill = SkillRecord {
        id,
        name: body.name.trim().to_string(),
        description: body.description.trim().to_string(),
        content: body.content.trim().to_string(),
        enabled: body.enabled,
        always_active: body.always_active,
        linked_skill_ids,
        created_at,
        updated_at: now,
    };
    match state.store.upsert_skill(&skill) {
        Ok(saved) => Json(json!({ "skill": saved })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_skill(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.delete_skill(&id) {
        Ok(true) => Json(json!({ "deleted": true })).into_response(),
        Ok(false) => err_json(StatusCode::NOT_FOUND, "skill not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn test_provider_route(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(mut prov) = state.store.get_provider(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "provider not found");
    };
    let mut probe_prov = prov.clone();
    if let Ok(dec) = crate::vault::decrypt_secret(&probe_prov.api_key) {
        probe_prov.api_key = dec;
    }
    if probe_prov.api_key.trim().is_empty() {
        let pool_accs = state
            .store
            .list_accounts_for_provider(&id)
            .unwrap_or_default();
        for acc in pool_accs.into_iter().filter(|a| a.enabled) {
            if let Ok(k) = crate::vault::decrypt_secret(&acc.secret_enc) {
                if !k.trim().is_empty() {
                    probe_prov.api_key = k;
                    break;
                }
            }
        }
    }
    match test_provider(&state.http, &probe_prov).await {
        Ok((ok, message, fetched_models)) => {
            if ok && !fetched_models.is_empty() {
                for m in fetched_models.iter().take(60) {
                    if !prov.models.contains(m) {
                        prov.models.push(m.clone());
                    }
                }
                if prov.default_model.is_empty() {
                    if let Some(first) = prov.models.first() {
                        prov.default_model = first.clone();
                    }
                }
                let _ = state.store.upsert_provider(&prov);
            }
            Json(json!({
                "ok": ok,
                "message": message,
                "models": fetched_models,
                "provider": prov,
            }))
            .into_response()
        }
        Err(e) => Json(json!({
            "ok": false,
            "message": e.to_string(),
            "models": [],
        }))
        .into_response(),
    }
}

async fn opencode_status_route(State(state): State<AppState>) -> Json<Value> {
    let status = probe_opencode_status(&state).await;
    Json(json!(status))
}

async fn opencode_models_route(State(state): State<AppState>) -> Response {
    let settings = state.store.get_settings().unwrap_or_default();
    let Some(bin) = resolve_opencode_binary(&settings.opencode_bin) else {
        return err_json(StatusCode::NOT_FOUND, "opencode binary not found");
    };
    match fetch_opencode_models(&bin).await {
        Ok(models) => {
            *state.opencode_models_cache.lock().expect("oc cache") = models.clone();
            Json(json!({ "models": models })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct StartOpenCodeBody {
    port: Option<u16>,
}

async fn opencode_server_start_route(
    State(state): State<AppState>,
    body: Option<Json<StartOpenCodeBody>>,
) -> Response {
    let settings = state.store.get_settings().unwrap_or_default();
    let port = body
        .and_then(|b| b.port)
        .unwrap_or(settings.opencode_server_port);
    match start_opencode_server(&state, port).await {
        Ok(url) => {
            let status = probe_opencode_status(&state).await;
            Json(json!({ "ok": true, "url": url, "status": status })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn opencode_server_stop_route(State(state): State<AppState>) -> Response {
    let _ = stop_opencode_server(&state).await;
    let status = probe_opencode_status(&state).await;
    Json(json!({ "ok": true, "status": status })).into_response()
}

async fn cli_agents_status_route() -> Response {
    let agents = crate::cli_agents::probe_all_cli_agents().await;
    Json(json!({ "cli_agents": agents })).into_response()
}

async fn cli_agent_login_route(Path(id): Path<String>) -> Response {
    match crate::cli_agents::launch_cli_login_terminal(&id) {
        Ok(cmd) => Json(json!({
            "ok": true,
            "command": cmd,
            "message": format!("เปิดหน้าต่าง Terminal สำหรับ `{cmd}` แล้ว — ล็อกอินให้เสร็จแล้วกดรีเฟรชสถานะ")
        }))
        .into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct OAuthOpenRouterStartBody {
    label: Option<String>,
    account_id: Option<String>,
}

async fn oauth_openrouter_start_route(
    State(state): State<AppState>,
    body: Option<Json<OAuthOpenRouterStartBody>>,
) -> Response {
    let label = body.as_ref().and_then(|b| b.label.clone());
    let account_id = body.as_ref().and_then(|b| b.account_id.clone());
    match crate::oauth::start_openrouter_pkce_login(state, label, account_id).await {
        Ok(auth_url) => Json(json!({
            "ok": true,
            "auth_url": auth_url,
            "message": "เปิดเบราว์เซอร์สำหรับล็อกอิน OpenRouter แล้ว"
        }))
        .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn list_accounts_route(State(state): State<AppState>) -> Response {
    match state.store.list_accounts() {
        Ok(list) => {
            let public_list: Vec<_> = list
                .iter()
                .map(crate::account_pool::to_public_account)
                .collect();
            Json(json!({ "accounts": public_list })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct CreateAccountBody {
    provider_id: String,
    label: String,
    auth_kind: String, // "cli_profile" | "api_key" | "oauth_key"
    #[serde(default)]
    secret: String,
    #[serde(default)]
    account_hint: String,
    priority: Option<i32>,
}

async fn create_account_route(
    State(state): State<AppState>,
    Json(body): Json<CreateAccountBody>,
) -> Response {
    let provider_id = body.provider_id.trim();
    if provider_id.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "provider_id is required");
    }
    let existing = state
        .store
        .list_accounts_for_provider(provider_id)
        .unwrap_or_default();
    let id = format!("acc_{}", uuid::Uuid::new_v4().simple());
    let label = if body.label.trim().is_empty() {
        format!("บัญชี #{}", existing.len() + 1)
    } else {
        body.label.trim().to_string()
    };
    let auth_kind = match body.auth_kind.trim() {
        "cli_profile" => "cli_profile",
        "oauth_key" => "oauth_key",
        _ => "api_key",
    };

    let (secret_enc, profile_dir, hint) = if auth_kind == "cli_profile" {
        let dir = crate::account_pool::ensure_cli_profile_dir(&state.data_dir, &id);
        (
            String::new(),
            dir.to_string_lossy().to_string(),
            if body.account_hint.trim().is_empty() {
                format!("profile: {id}")
            } else {
                body.account_hint.trim().to_string()
            },
        )
    } else {
        let raw_secret = body.secret.trim();
        let enc = match crate::vault::encrypt_secret(raw_secret) {
            Ok(e) => e,
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
        let masked = if !body.account_hint.trim().is_empty() {
            body.account_hint.trim().to_string()
        } else {
            crate::vault::mask_secret(raw_secret)
        };
        (enc, String::new(), masked)
    };

    let now = Utc::now().to_rfc3339();
    let rec = crate::models::AiAccountRecord {
        id: id.clone(),
        provider_id: provider_id.to_string(),
        label,
        auth_kind: auth_kind.to_string(),
        secret_enc,
        profile_dir,
        account_hint: hint,
        priority: body
            .priority
            .unwrap_or((existing.len() as i32 + 1) * 10),
        enabled: true,
        status: "active".into(),
        rate_limited_until: None,
        backoff_level: 0,
        model_locks: std::collections::HashMap::new(),
        success_count: 0,
        error_count: 0,
        last_used_at: None,
        last_error: String::new(),
        created_at: now.clone(),
        updated_at: now,
    };

    match state.store.upsert_account(&rec) {
        Ok(saved) => {
            let public_acc = crate::account_pool::to_public_account(&saved);
            let all: Vec<_> = state
                .store
                .list_accounts()
                .unwrap_or_default()
                .iter()
                .map(crate::account_pool::to_public_account)
                .collect();
            Json(json!({ "account": public_acc, "accounts": all })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct UpdateAccountBody {
    label: Option<String>,
    priority: Option<i32>,
    enabled: Option<bool>,
    secret: Option<String>,
    account_hint: Option<String>,
}

async fn update_account_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateAccountBody>,
) -> Response {
    let Some(mut acc) = state.store.get_account(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "account not found");
    };
    if let Some(l) = body.label.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        acc.label = l;
    }
    if let Some(p) = body.priority {
        acc.priority = p;
    }
    if let Some(en) = body.enabled {
        acc.enabled = en;
        acc.status = if en { "active" } else { "disabled" }.into();
    }
    if let Some(raw_sec) = body.secret.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        match crate::vault::encrypt_secret(&raw_sec) {
            Ok(enc) => {
                acc.secret_enc = enc;
                acc.account_hint = crate::vault::mask_secret(&raw_sec);
            }
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
    }
    if let Some(h) = body.account_hint {
        acc.account_hint = h.trim().to_string();
    }
    acc.updated_at = Utc::now().to_rfc3339();
    match state.store.upsert_account(&acc) {
        Ok(saved) => {
            let all: Vec<_> = state
                .store
                .list_accounts()
                .unwrap_or_default()
                .iter()
                .map(crate::account_pool::to_public_account)
                .collect();
            Json(json!({
                "account": crate::account_pool::to_public_account(&saved),
                "accounts": all
            }))
            .into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_account_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match state.store.delete_account(&id) {
        Ok(Some(deleted)) => {
            if deleted.auth_kind == "cli_profile" && !deleted.profile_dir.trim().is_empty() {
                let p = std::path::PathBuf::from(&deleted.profile_dir);
                let expected_parent = state.data_dir.join("cli_profiles");
                if p.starts_with(&expected_parent) {
                    let _ = std::fs::remove_dir_all(&p);
                }
            }
            let all: Vec<_> = state
                .store
                .list_accounts()
                .unwrap_or_default()
                .iter()
                .map(crate::account_pool::to_public_account)
                .collect();
            Json(json!({ "deleted": true, "accounts": all })).into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "account not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn login_account_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let Some(acc) = state.store.get_account(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "account not found");
    };
    if acc.provider_id == "openrouter_oauth" || acc.auth_kind == "oauth_key" {
        return match crate::oauth::start_openrouter_pkce_login(
            state,
            Some(acc.label),
            Some(acc.id),
        )
        .await
        {
            Ok(url) => Json(json!({
                "ok": true,
                "auth_url": url,
                "message": "เปิดเบราว์เซอร์สำหรับล็อกอินบัญชีนี้แล้ว"
            }))
            .into_response(),
            Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
    }
    if acc.auth_kind == "cli_profile" {
        let dir = std::path::PathBuf::from(&acc.profile_dir);
        return match crate::cli_agents::launch_cli_login_terminal_with_profile(
            &acc.provider_id,
            Some(&dir),
        ) {
            Ok(cmd) => Json(json!({
                "ok": true,
                "command": cmd,
                "profile_dir": acc.profile_dir,
                "message": format!("เปิด Terminal ล็อกอินโปรไฟล์แยก '{}' แล้ว — ล็อกอินเสร็จแล้วกดรีเฟรช", acc.label)
            }))
            .into_response(),
            Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
        };
    }
    err_json(StatusCode::BAD_REQUEST, "this account uses a manual API key")
}

async fn reset_account_cooldown_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match state.store.reset_account_cooldown(&id) {
        Ok(Some(saved)) => {
            let all: Vec<_> = state
                .store
                .list_accounts()
                .unwrap_or_default()
                .iter()
                .map(crate::account_pool::to_public_account)
                .collect();
            Json(json!({
                "account": crate::account_pool::to_public_account(&saved),
                "accounts": all
            }))
            .into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "account not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn test_account_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let Some(acc) = state.store.get_account(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "account not found");
    };
    if acc.auth_kind == "cli_profile" {
        let logged =
            crate::account_pool::check_profile_logged_in(&acc.provider_id, &acc.profile_dir);
        return Json(json!({
            "ok": logged,
            "message": if logged {
                format!("โปรไฟล์ '{}' พบไฟล์ยืนยันตัวตนพร้อมใช้งาน", acc.label)
            } else {
                format!("โปรไฟล์ '{}' ยังไม่พบไฟล์ล็อกอิน — กดปุ่ม Login ก่อน", acc.label)
            }
        }))
        .into_response();
    }
    let Some(mut prov) = state.store.get_provider(&acc.provider_id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "linked provider not found");
    };
    match crate::vault::decrypt_secret(&acc.secret_enc) {
        Ok(k) => prov.api_key = k,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
    match test_provider(&state.http, &prov).await {
        Ok((ok, msg, models)) => {
            if ok {
                let _ = state.store.record_account_success(&acc.id, "");
            }
            Json(json!({ "ok": ok, "message": msg, "models_count": models.len() })).into_response()
        }
        Err(e) => Json(json!({ "ok": false, "message": e.to_string() })).into_response(),
    }
}

async fn router9_status_route(State(state): State<AppState>) -> Response {
    let status = crate::router9::probe_router9_status(&state).await;
    Json(json!({ "router9": status })).into_response()
}

async fn router9_start_route(State(state): State<AppState>) -> Response {
    match crate::router9::start_router9_server(&state).await {
        Ok(status) => Json(json!({ "ok": true, "router9": status })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn router9_stop_route(State(state): State<AppState>) -> Response {
    match crate::router9::stop_router9_server(&state).await {
        Ok(status) => Json(json!({ "ok": true, "router9": status })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct Router9SyncBody {
    filter_mode: Option<String>, // "ryzex_matched" | "all"
}

async fn router9_sync_route(
    State(state): State<AppState>,
    body: Option<Json<Router9SyncBody>>,
) -> Response {
    let mode = body
        .and_then(|b| b.filter_mode.clone())
        .unwrap_or_else(|| "all".into());
    match crate::router9::sync_router9_provider(&state, &mode).await {
        Ok((provider, count)) => {
            let providers = state.store.list_providers().unwrap_or_default();
            let router9 = crate::router9::probe_router9_status(&state).await;
            state.emit(
                "router9_updated",
                None,
                json!({
                    "router9": router9,
                    "providers": providers,
                    "synced_count": count,
                }),
            );
            Json(json!({
                "ok": true,
                "synced_count": count,
                "provider": provider,
                "providers": providers,
                "router9": router9,
            }))
            .into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn router9_connect_route(
    State(state): State<AppState>,
    body: Option<Json<Router9SyncBody>>,
) -> Response {
    let mode = body
        .and_then(|b| b.filter_mode.clone())
        .unwrap_or_else(|| "all".into());
    match crate::router9::connect_router9_auto(&state, &mode).await {
        Ok((router9, provider, count)) => {
            let providers = state.store.list_providers().unwrap_or_default();
            Json(json!({
                "ok": true,
                "synced_count": count,
                "provider": provider,
                "providers": providers,
                "router9": router9,
            }))
            .into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct Router9PruneBody {
    also_prune_9router_db: Option<bool>,
}

async fn router9_prune_route(
    State(state): State<AppState>,
    body: Option<Json<Router9PruneBody>>,
) -> Response {
    let prune_db = body.and_then(|b| b.also_prune_9router_db).unwrap_or(true);
    match crate::router9::prune_router9_dead_models(&state, prune_db).await {
        Ok((result, router9, provider)) => {
            let providers = state.store.list_providers().unwrap_or_default();
            Json(json!({
                "ok": true,
                "result": result,
                "provider": provider,
                "providers": providers,
                "router9": router9,
            }))
            .into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn get_settings(State(state): State<AppState>) -> Response {
    match state.store.get_settings() {
        Ok(s) => Json(json!({ "settings": s })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn update_settings(
    State(state): State<AppState>,
    Json(patch): Json<AppSettings>,
) -> Response {
    if let Some(ref proxy) = state.shell_proxy {
        let _ = proxy.send_event(ShellEvent::SetTheme(patch.theme.clone()));
    }
    match state.store.save_settings(&patch) {
        Ok(()) => Json(json!({ "settings": patch })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ThemeBody {
    theme: String,
}

async fn set_shell_theme(
    State(state): State<AppState>,
    Json(body): Json<ThemeBody>,
) -> Json<Value> {
    if let Ok(mut s) = state.store.get_settings() {
        s.theme = body.theme.clone();
        let _ = state.store.save_settings(&s);
    }
    if let Some(ref proxy) = state.shell_proxy {
        let _ = proxy.send_event(ShellEvent::SetTheme(body.theme.clone()));
    }
    Json(json!({ "ok": true, "theme": body.theme }))
}

#[derive(Deserialize)]
struct OpenUrlBody {
    url: String,
}

async fn open_external_url(Json(body): Json<OpenUrlBody>) -> Response {
    let u = body.url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return err_json(StatusCode::BAD_REQUEST, "only http/https URLs allowed");
    }
    match open::that(u) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn pick_folder() -> Json<Value> {
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten();
    Json(json!({ "path": picked }))
}

#[derive(Deserialize)]
struct OpenPathBody {
    path: String,
}

async fn open_local_path(Json(body): Json<OpenPathBody>) -> Response {
    let p = std::path::PathBuf::from(body.path.trim());
    if !p.exists() {
        return err_json(StatusCode::NOT_FOUND, "path does not exist");
    }
    let target = if p.is_file() {
        p.parent().map(|d| d.to_path_buf()).unwrap_or(p)
    } else {
        p
    };
    match open::that(&target) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct UpdateWorkspaceBody {
    workspace_dir: Option<String>,
    workspace_write_policy: Option<String>,
}

async fn update_chat_workspace_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateWorkspaceBody>,
) -> Response {
    if let Some(ref dir) = body.workspace_dir {
        let trimmed = dir.trim();
        if !trimmed.is_empty() && !std::path::Path::new(trimmed).is_dir() {
            return err_json(StatusCode::BAD_REQUEST, "selected workspace directory does not exist");
        }
    }
    match state.store.update_chat_workspace(
        &id,
        body.workspace_dir.as_deref(),
        body.workspace_write_policy.as_deref(),
    ) {
        Ok(Some(chat)) => {
            state.emit("chat_updated", Some(&chat.id), json!(chat));
            Json(json!({ "chat": chat })).into_response()
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "chat not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn list_chat_workspace_files(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let Some((chat, _)) = state.store.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "chat not found");
    };
    let Some(dir_str) = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Json(json!({ "ok": true, "linked": false, "entries": [] })).into_response();
    };
    match crate::workspace_fs::list_workspace_tree(std::path::Path::new(dir_str), None, 4, 300) {
        Ok(mut val) => {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("linked".into(), json!(true));
            }
            Json(val).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ReadWorkspaceFileQuery {
    path: String,
}

async fn read_chat_workspace_file(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<ReadWorkspaceFileQuery>,
) -> Response {
    let Some((chat, _)) = state.store.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "chat not found");
    };
    let Some(dir_str) = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return err_json(StatusCode::BAD_REQUEST, "no workspace linked");
    };
    match crate::workspace_fs::read_workspace_text(
        std::path::Path::new(dir_str),
        &q.path,
        None,
        None,
    ) {
        Ok(val) => Json(val).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct UndoBackupBody {
    backup_id: String,
    chat_id: Option<String>,
}

async fn undo_workspace_backup(
    State(state): State<AppState>,
    Json(body): Json<UndoBackupBody>,
) -> Response {
    match crate::workspace_fs::undo_file_backup(&state.data_dir, &body.backup_id) {
        Ok(val) => {
            if let Some(ref cid) = body.chat_id {
                state.emit(
                    "workspace_files_changed",
                    Some(cid),
                    json!({ "restored": val["restored_path"] }),
                );
            }
            Json(val).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn list_chat_approvals(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    let approvals = state.list_pending_approvals(&id);
    Json(json!({ "approvals": approvals }))
}

async fn resolve_chat_approval(
    State(state): State<AppState>,
    Path((id, approval_id)): Path<(String, String)>,
    Json(decision): Json<crate::models::FileApprovalDecision>,
) -> Response {
    match state.resolve_approval(&id, &approval_id, decision) {
        Ok(payload) => Json(json!({ "ok": true, "approval": payload })).into_response(),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Deserialize)]
struct InvokeToolBody {
    name: String,
    #[serde(default)]
    arguments: Value,
}

async fn invoke_chat_tool(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<InvokeToolBody>,
) -> Response {
    let req = crate::tools::ToolCallRequest {
        id: format!("mcp_{}", uuid::Uuid::new_v4().simple()),
        name: body.name,
        arguments: body.arguments,
    };
    let cancel = tokio_util::sync::CancellationToken::new();
    let rec = crate::tools::execute_tool(&state, &id, &req, cancel).await;
    Json(json!({
        "ok": rec.ok,
        "summary": rec.summary,
        "output": rec.output,
        "duration_ms": rec.duration_ms,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct WriteDirectBody {
    chat_id: Option<String>,
    mode: String, // "workspace" | "save_as"
    filename: String,
    content: String,
}

async fn write_workspace_direct(
    State(state): State<AppState>,
    Json(body): Json<WriteDirectBody>,
) -> Response {
    if body.content.len() > crate::workspace_fs::MAX_WRITE_BYTES {
        return err_json(StatusCode::PAYLOAD_TOO_LARGE, "file exceeds 2MB limit");
    }
    let clean_name = body.filename.trim();
    let default_name = if clean_name.is_empty() {
        "script.luau"
    } else {
        clean_name
    };

    if body.mode == "save_as" {
        let initial_dir = body
            .chat_id
            .as_deref()
            .and_then(|cid| state.store.get_chat(cid).ok().flatten())
            .and_then(|(c, _)| c.workspace_dir);
        let fname = default_name.to_string();
        let picked = tokio::task::spawn_blocking(move || {
            let mut dlg = rfd::FileDialog::new().set_file_name(&fname);
            if let Some(ref d) = initial_dir {
                if std::path::Path::new(d).is_dir() {
                    dlg = dlg.set_directory(d);
                }
            }
            dlg.save_file()
        })
        .await
        .ok()
        .flatten();

        let Some(target) = picked else {
            return Json(json!({ "ok": false, "cancelled": true })).into_response();
        };
        let backup_id = crate::workspace_fs::snapshot_file_backup(&state.data_dir, &target);
        return match crate::workspace_fs::atomic_write_file(&target, body.content.as_bytes(), true)
        {
            Ok(()) => Json(json!({
                "ok": true,
                "path": target.to_string_lossy(),
                "backup_id": backup_id,
                "bytes": body.content.len(),
            }))
            .into_response(),
            Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
    }

    // Write directly inside the chat's linked workspace folder
    let ws_dir = body
        .chat_id
        .as_deref()
        .and_then(|cid| state.store.get_chat(cid).ok().flatten())
        .and_then(|(c, _)| c.workspace_dir)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let Some(dir_str) = ws_dir else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "ยังไม่ได้เชื่อมโฟลเดอร์กับแชทนี้ — กดเลือกโฟลเดอร์หรือใช้โหมด Save As",
        );
    };

    match crate::workspace_fs::resolve_inside_workspace(std::path::Path::new(&dir_str), default_name)
    {
        Ok(target) => {
            let backup_id = crate::workspace_fs::snapshot_file_backup(&state.data_dir, &target);
            match crate::workspace_fs::atomic_write_file(&target, body.content.as_bytes(), true) {
                Ok(()) => {
                    let full = target.to_string_lossy().to_string();
                    if let Some(ref cid) = body.chat_id {
                        state.emit(
                            "workspace_files_changed",
                            Some(cid),
                            json!({ "path": default_name, "full_path": full, "backup_id": backup_id }),
                        );
                    }
                    Json(json!({
                        "ok": true,
                        "path": full,
                        "backup_id": backup_id,
                        "bytes": body.content.len(),
                    }))
                    .into_response()
                }
                Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn roblox_avatar(State(state): State<AppState>, Path(user_id): Path<i64>) -> Response {
    let Some(url) = resolve_roblox_avatar_url(&state, user_id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(loc) = axum::http::HeaderValue::from_str(&url) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let mut resp = StatusCode::FOUND.into_response();
    resp.headers_mut().insert(axum::http::header::LOCATION, loc);
    resp.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, max-age=3600"),
    );
    resp
}

fn format_tool_output_preview(val: &Value, max_chars: usize) -> String {
    let raw = serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string());
    if raw.chars().count() > max_chars {
        let cut: String = raw.chars().take(max_chars).collect();
        format!("{cut}\n... (truncated)")
    } else {
        raw
    }
}

fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

async fn catalog_route() -> Json<Value> {
    Json(crate::catalog::catalog_json())
}

#[derive(Deserialize)]
struct ParseSkillBody {
    raw: String,
    #[serde(default)]
    filename: String,
}

async fn parse_skill_route(Json(body): Json<ParseSkillBody>) -> Json<Value> {
    let (name, description, content) =
        crate::catalog::parse_skill_markdown(&body.raw, &body.filename);
    Json(json!({
        "name": name,
        "description": description,
        "content": content,
    }))
}

async fn list_combos_route(State(state): State<AppState>) -> Response {
    match state.store.list_combos() {
        Ok(combos) => Json(json!({ "combos": combos })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ComboBody {
    name: String,
    #[serde(default = "default_combo_strategy_route")]
    strategy: String,
    #[serde(default)]
    entries: Vec<crate::models::ComboEntry>,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_combo_strategy_route() -> String {
    "fallback".into()
}

async fn create_combo_route(
    State(state): State<AppState>,
    Json(body): Json<ComboBody>,
) -> Response {
    let name = body.name.trim();
    if name.is_empty() || body.entries.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "combo name and at least 1 model entry are required");
    }
    let now = Utc::now().to_rfc3339();
    let rec = crate::models::ComboRecord {
        id: format!("combo_{}", uuid::Uuid::new_v4().simple()),
        name: name.to_string(),
        strategy: if body.strategy == "round_robin" { "round_robin" } else { "fallback" }.into(),
        entries: body.entries,
        enabled: body.enabled,
        created_at: now.clone(),
        updated_at: now,
    };
    match state.store.upsert_combo(&rec) {
        Ok(saved) => {
            let all = state.store.list_combos().unwrap_or_default();
            Json(json!({ "combo": saved, "combos": all })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn update_combo_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ComboBody>,
) -> Response {
    let existing = state.store.find_combo(&id).ok().flatten();
    let now = Utc::now().to_rfc3339();
    let rec = crate::models::ComboRecord {
        id: existing.as_ref().map(|c| c.id.clone()).unwrap_or(id),
        name: body.name.trim().to_string(),
        strategy: if body.strategy == "round_robin" { "round_robin" } else { "fallback" }.into(),
        entries: body.entries,
        enabled: body.enabled,
        created_at: existing.map(|c| c.created_at).unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    match state.store.upsert_combo(&rec) {
        Ok(saved) => {
            let all = state.store.list_combos().unwrap_or_default();
            Json(json!({ "combo": saved, "combos": all })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn delete_combo_route(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.delete_combo(&id) {
        Ok(true) => {
            let all = state.store.list_combos().unwrap_or_default();
            Json(json!({ "deleted": true, "combos": all })).into_response()
        }
        Ok(false) => err_json(StatusCode::NOT_FOUND, "combo not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn gateway_stats_route(State(state): State<AppState>) -> Response {
    match state.store.compute_gateway_stats() {
        Ok(stats) => Json(json!({ "stats": stats })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn gateway_logs_route(State(state): State<AppState>) -> Response {
    match state.store.list_request_logs(100) {
        Ok(logs) => Json(json!({ "logs": logs })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn list_gateway_keys_route(State(state): State<AppState>) -> Response {
    match state.store.list_gateway_api_keys() {
        Ok(keys) => Json(json!({ "keys": keys })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct CreateGatewayKeyBody {
    name: Option<String>,
    rtk_enabled: Option<bool>,
}

async fn create_gateway_key_route(
    State(state): State<AppState>,
    body: Option<Json<CreateGatewayKeyBody>>,
) -> Response {
    let req = body.map(|b| b.0).unwrap_or_default();
    match state
        .store
        .create_gateway_api_key(req.name.as_deref().unwrap_or("Local CLI Key"), req.rtk_enabled.unwrap_or(true))
    {
        Ok((key_pub, raw_key)) => {
            let keys = state.store.list_gateway_api_keys().unwrap_or_default();
            Json(json!({ "key": key_pub, "raw_key": raw_key, "keys": keys })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct RevealKeyBody {
    id: Option<String>,
}

async fn reveal_gateway_key_route(
    State(state): State<AppState>,
    body: Option<Json<RevealKeyBody>>,
) -> Response {
    let id = body.and_then(|b| b.id.clone());
    match state.store.reveal_first_or_key_secret(id.as_deref()) {
        Ok(Some((key, raw_key))) => Json(json!({ "key": key, "raw_key": raw_key })).into_response(),
        Ok(None) => err_json(StatusCode::NOT_FOUND, "gateway API key not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct ToggleKeyBody {
    enabled: Option<bool>,
    rtk_enabled: Option<bool>,
}

async fn toggle_gateway_key_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ToggleKeyBody>,
) -> Response {
    match state
        .store
        .toggle_gateway_api_key(&id, body.enabled, body.rtk_enabled)
    {
        Ok(true) => {
            let keys = state.store.list_gateway_api_keys().unwrap_or_default();
            Json(json!({ "ok": true, "keys": keys })).into_response()
        }
        Ok(false) => err_json(StatusCode::NOT_FOUND, "gateway key not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_gateway_key_route(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.delete_gateway_api_key(&id) {
        Ok(true) => {
            let keys = state.store.list_gateway_api_keys().unwrap_or_default();
            Json(json!({ "deleted": true, "keys": keys })).into_response()
        }
        Ok(false) => err_json(StatusCode::NOT_FOUND, "gateway key not found"),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn list_gateway_tools_route() -> Response {
    match crate::cli_connect::default_home_dir() {
        Ok(h) => Json(json!({ "tools": crate::cli_connect::inspect_all_tools_in_home(&h) })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ConnectToolBody {
    tool: String,
    model: Option<String>,
    port: Option<u16>,
}

async fn connect_gateway_tool_route(
    State(state): State<AppState>,
    Json(body): Json<ConnectToolBody>,
) -> Response {
    let Ok(home) = crate::cli_connect::default_home_dir() else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "home directory not found");
    };
    let port = body
        .port
        .unwrap_or_else(|| *state.bound_port.lock().expect("port lock"));
    let base_url = format!("http://127.0.0.1:{port}");
    let raw_key = match state.store.reveal_first_or_key_secret(None) {
        Ok(Some((_, k))) => k,
        _ => match state.store.create_gateway_api_key("default-local", true) {
            Ok((_, k)) => k,
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        },
    };
    match crate::cli_connect::connect_tool_in_home(
        &home,
        body.tool.trim(),
        &base_url,
        &raw_key,
        body.model.as_deref(),
    ) {
        Ok(view) => {
            let tools = crate::cli_connect::inspect_all_tools_in_home(&home);
            Json(json!({ "ok": true, "tool": view, "tools": tools })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ResetToolBody {
    tool: String,
}

async fn reset_gateway_tool_route(Json(body): Json<ResetToolBody>) -> Response {
    let Ok(home) = crate::cli_connect::default_home_dir() else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "home directory not found");
    };
    match crate::cli_connect::reset_tool_in_home(&home, body.tool.trim()) {
        Ok(restored) => {
            let tools = crate::cli_connect::inspect_all_tools_in_home(&home);
            Json(json!({ "ok": true, "restored": restored, "tools": tools })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
struct StartGatewayBody {
    port: Option<u16>,
}

async fn start_gateway_port_route(
    State(state): State<AppState>,
    body: Option<Json<StartGatewayBody>>,
) -> Response {
    let settings = state.store.get_settings().unwrap_or_default();
    let port = body
        .and_then(|b| b.port)
        .unwrap_or(settings.gateway_port);
    match crate::gateway::start_dedicated_gateway_server(&state, port).await {
        Ok(bound) => Json(json!({
            "ok": true,
            "port": bound,
            "base_url": format!("http://127.0.0.1:{bound}/v1"),
        }))
        .into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e.to_string()),
    }
}
