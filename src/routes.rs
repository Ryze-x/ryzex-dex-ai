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
use axum::extract::{DefaultBodyLimit, Path, State};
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
        .route("/api/settings", get(get_settings).patch(update_settings))
        .route("/api/shell/theme", post(set_shell_theme))
        .route("/api/shell/open-url", post(open_external_url))
        .route("/api/shell/pick-folder", post(pick_folder))
        .route("/api/roblox/avatar/{user_id}", get(roblox_avatar))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            api_auth_middleware,
        ));

    Router::new()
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
    let skills = state.store.list_skills().unwrap_or_default();
    let settings = state.store.get_settings().unwrap_or_default();
    let opencode = probe_opencode_status(&state).await;
    let base_url = state.effective_base_url();
    let port = *state.bound_port.lock().expect("port lock");

    Json(json!({
        "chats": chats,
        "providers": providers,
        "skills": skills,
        "settings": settings,
        "opencode": opencode,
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
        Ok(Some(detail)) => Json(detail).into_response(),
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

        struct LiveDraft {
            msg_id: Option<String>,
            text: String,
            tool_calls: Vec<Value>,
            plan_steps: Vec<Value>,
            last_flush: std::time::Instant,
        }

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

        let result: Result<(String, Option<Value>, Option<String>), anyhow::Error> =
            if provider_id == "opencode" {
                let st_delta = bg_state.clone();
                let cid_delta = chat_id.clone();
                let draft_delta = draft.clone();
                let flusher = flush_draft.clone();
                run_opencode_turn(
                    &bg_state,
                    &settings,
                    &chat,
                    snapshot.as_ref(),
                    &effective_user_text,
                    &attachments,
                    &pinned_skill_ids,
                    &model,
                    cancel.clone(),
                    move |delta| {
                        {
                            let mut d = draft_delta.lock().expect("draft lock");
                            d.text.push_str(delta);
                            flusher(&mut d, false);
                        }
                        st_delta.emit(
                            "ai_delta",
                            Some(&cid_delta),
                            json!({ "chat_id": cid_delta, "delta": delta }),
                        );
                    },
                )
                .await
                .map(|o| (o.text, o.usage, o.session_id))
            } else {
                match bg_state.store.get_provider(&provider_id).ok().flatten() {
                    Some(prov) => {
                        let skills = bg_state.store.list_skills().unwrap_or_default();
                        let sys = if settings.include_snapshot_in_prompt {
                            build_roblox_system_prompt(
                                &chat,
                                snapshot.as_ref(),
                                &settings.custom_system_prompt,
                                &settings.custom_system_prompt_mode,
                                &skills,
                                &pinned_skill_ids,
                            )
                        } else {
                            build_roblox_system_prompt(
                                &chat,
                                None,
                                &settings.custom_system_prompt,
                                &settings.custom_system_prompt_mode,
                                &skills,
                                &pinned_skill_ids,
                            )
                        };
                        let st_delta = bg_state.clone();
                        let cid_delta = chat_id.clone();
                        let draft_delta = draft.clone();
                        let flusher_delta = flush_draft.clone();
                        let st_tool = bg_state.clone();
                        let cid_tool = chat_id.clone();
                        let draft_tool = draft.clone();
                        let flusher_tool = flush_draft.clone();
                        run_agent_provider_completion(
                            &bg_state,
                            &chat_id,
                            &prov,
                            &model,
                            &sys,
                            &prior_history,
                            cancel.clone(),
                            move |delta| {
                                {
                                    let mut d = draft_delta.lock().expect("draft lock");
                                    d.text.push_str(delta);
                                    flusher_delta(&mut d, false);
                                }
                                st_delta.emit(
                                    "ai_delta",
                                    Some(&cid_delta),
                                    json!({ "chat_id": cid_delta, "delta": delta }),
                                );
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
                                    st_tool.emit(
                                        "ai_plan",
                                        Some(&cid_tool),
                                        json!({
                                            "chat_id": cid_tool,
                                            "steps": steps_val,
                                        }),
                                    );
                                }
                                AgentToolEvent::ResetStream => {
                                    {
                                        let mut d = draft_tool.lock().expect("draft lock");
                                        d.text.clear();
                                        flusher_tool(&mut d, true);
                                    }
                                    st_tool.emit(
                                        "ai_reset_stream",
                                        Some(&cid_tool),
                                        json!({ "chat_id": cid_tool }),
                                    );
                                }
                                AgentToolEvent::Started {
                                    id,
                                    name,
                                    running_label,
                                    arguments,
                                } => {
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
                                        d.tool_calls.push(summary_obj.clone());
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
                        .await
                        .map(|out| {
                            let mut tool_summaries: Vec<Value> = seed_tool_calls.clone();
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
                            // Auto-finalize any lingering in_progress step on clean completion
                            let finalized_plan: Vec<Value> = if !out.plan_steps.is_empty() {
                                out.plan_steps
                                    .iter()
                                    .map(|s| {
                                        let st = if s.status == "in_progress" {
                                            "done"
                                        } else {
                                            s.status.as_str()
                                        };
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
                            (out.text, merged_usage, None)
                        })
                    }
                    None => Err(anyhow::anyhow!(
                        "ไม่พบผู้ให้บริการ AI '{}' — กรุณาเพิ่มผู้ให้บริการในหน้าตั้งค่าหรือเลือก OpenCode",
                        provider_id
                    )),
                }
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
    match test_provider(&state.http, &prov).await {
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
