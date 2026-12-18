use crate::account_pool::{classify_fallback_error, select_candidate_accounts};
use crate::combos::{resolve_route_targets, ResolvedRouteTarget};
use crate::models::{GatewayApiKeyRecord, ProviderConfig, RequestLogRecord};
use crate::rtk::{compress_openai_messages, estimate_tokens};
use crate::state::AppState;
use crate::translator::{
    anthropic_response_to_openai, format_stream_delta_sse, format_stream_end_sse,
    format_stream_start_sse, from_anthropic_messages, from_openai_chat, from_openai_responses,
    to_anthropic_payload, translate_openai_response_to, CanonicalGatewayRequest, InboundFormat,
};
use anyhow::{Context, Result};
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::{json, Value};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

/// Build standalone `/v1/*` OpenAI + Anthropic + Responses compatible router (used on both
/// the embedded `:18840` server and the optional dedicated `ryzex-dex-ai router --port 20128` port).
pub fn build_v1_router(state: AppState) -> Router<AppState> {
    let _ = state;
    Router::new()
        .route("/dashboard", get(crate::dashboard::gateway_dashboard_html))
        .route("/v1/models", get(v1_list_models))
        .route("/v1/chat/completions", post(v1_chat_completions))
        .route("/v1/messages", post(v1_messages))
        .route("/v1/responses", post(v1_responses))
}

fn extract_gateway_bearer(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            let t = tok.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(tok) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        let t = tok.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(tok) = headers.get("x-app-token").and_then(|v| v.to_str().ok()) {
        let t = tok.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

enum GatewayAuthOutcome {
    Authorized {
        api_key: Option<GatewayApiKeyRecord>,
    },
    Rejected(&'static str),
}

fn authorize_gateway_request(state: &AppState, headers: &HeaderMap) -> GatewayAuthOutcome {
    let settings = state.store.get_settings().unwrap_or_default();
    let token_opt = extract_gateway_bearer(headers);

    if let Some(ref tok) = token_opt {
        if tok == &state.api_token {
            return GatewayAuthOutcome::Authorized { api_key: None };
        }
        if tok.starts_with("rzx_") {
            match state.store.verify_gateway_api_key(tok) {
                Ok(Some(rec)) if rec.enabled => {
                    return GatewayAuthOutcome::Authorized { api_key: Some(rec) };
                }
                Ok(Some(_)) => return GatewayAuthOutcome::Rejected("API key is disabled"),
                _ => return GatewayAuthOutcome::Rejected("Invalid gateway API key"),
            }
        }
    }

    if !settings.gateway_require_auth {
        return GatewayAuthOutcome::Authorized { api_key: None };
    }
    GatewayAuthOutcome::Rejected("Missing or invalid Bearer / x-api-key token (create one in Ryzex Settings -> Gateway)")
}

/// Public `/v1/models` aggregator combining combos, saved providers, official CLI agents, and OpenCode.
pub async fn v1_list_models(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let GatewayAuthOutcome::Rejected(msg) = authorize_gateway_request(&state, &headers) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": { "message": msg } })))
            .into_response();
    }

    let now = Utc::now().timestamp();
    let mut data: Vec<Value> = Vec::new();
    let mut push_model = |id: String, owned_by: &str| {
        data.push(json!({
            "id": id,
            "object": "model",
            "created": now,
            "owned_by": owned_by,
        }));
    };

    if let Ok(combos) = state.store.list_combos() {
        for c in combos.into_iter().filter(|c| c.enabled) {
            push_model(format!("combo/{}", c.name), "ryzex-combo");
        }
    }

    if let Ok(providers) = state.store.list_providers() {
        for p in providers.into_iter().filter(|p| p.enabled) {
            let mut seen = std::collections::HashSet::new();
            if !p.default_model.trim().is_empty() && seen.insert(p.default_model.clone()) {
                push_model(format!("{}/{}", p.id, p.default_model), &p.name);
            }
            for m in p.models {
                if !m.trim().is_empty() && seen.insert(m.clone()) {
                    push_model(format!("{}/{}", p.id, m), &p.name);
                }
            }
        }
    }

    for cli in crate::cli_agents::probe_all_cli_agents().await {
        if cli.available {
            for m in cli.models {
                push_model(format!("{}/{}", cli.id, m), &cli.vendor);
            }
        }
    }

    let oc = crate::opencode::probe_opencode_status(&state).await;
    if oc.available {
        for m in oc.models {
            push_model(format!("opencode/{m}"), "opencode");
        }
    }

    (
        [("x-ryzex-gateway", "1")],
        Json(json!({
            "object": "list",
            "data": data,
        })),
    )
        .into_response()
}

pub async fn v1_chat_completions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let req = from_openai_chat(&body);
    handle_gateway_request(state, headers, req).await
}

pub async fn v1_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let req = from_anthropic_messages(&body);
    handle_gateway_request(state, headers, req).await
}

pub async fn v1_responses(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let req = from_openai_responses(&body);
    handle_gateway_request(state, headers, req).await
}

async fn handle_gateway_request(
    state: AppState,
    headers: HeaderMap,
    mut req: CanonicalGatewayRequest,
) -> Response {
    let api_key_rec = match authorize_gateway_request(&state, &headers) {
        GatewayAuthOutcome::Authorized { api_key } => api_key,
        GatewayAuthOutcome::Rejected(msg) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": { "message": msg, "type": "authentication_error" } })),
            )
                .into_response();
        }
    };

    if req.model.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "message": "model is required" } })),
        )
            .into_response();
    }

    let settings = state.store.get_settings().unwrap_or_default();
    let use_rtk = settings.rtk_enabled
        && api_key_rec.as_ref().map(|k| k.rtk_enabled).unwrap_or(true);
    let saved_tokens = compress_openai_messages(&mut req.messages, use_rtk);

    let targets = resolve_route_targets(&state, &req.model, None);
    let requested_model = req.model.clone();
    let api_key_id = api_key_rec.as_ref().map(|k| k.id.clone());
    let started = Instant::now();

    let exec_res = execute_targets_with_failover(&state, &targets, &req).await;
    let latency_ms = started.elapsed().as_millis() as u64;

    match exec_res {
        Ok(ok) => {
            let in_tok = ok.openai_json["usage"]["prompt_tokens"]
                .as_u64()
                .unwrap_or_else(|| estimate_messages_tokens(&req.messages));
            let out_txt = ok.openai_json["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or("");
            let out_tok = ok.openai_json["usage"]["completion_tokens"]
                .as_u64()
                .unwrap_or_else(|| estimate_tokens(out_txt));

            let _ = state.store.append_request_log(&RequestLogRecord {
                id: format!("rlog_{}", uuid::Uuid::new_v4().simple()),
                source: "gateway_v1".into(),
                api_format: req.inbound_format.as_str().into(),
                api_key_id,
                combo_name: ok.target.combo_name.clone(),
                provider_id: ok.target.provider_id.clone(),
                account_id: ok.account_id.clone(),
                model: ok.target.model.clone(),
                status_code: 200,
                stream: req.stream,
                input_tokens: in_tok,
                output_tokens: out_tok,
                saved_tokens,
                latency_ms,
                error_text: String::new(),
                created_at: Utc::now().to_rfc3339(),
            });

            if req.stream {
                let resp_id = ok.openai_json["id"]
                    .as_str()
                    .unwrap_or("chatcmpl-ryzex")
                    .to_string();
                let mut sse_payload = String::new();
                sse_payload.push_str(&format_stream_start_sse(
                    req.inbound_format,
                    &resp_id,
                    &requested_model,
                ));
                if !out_txt.is_empty() {
                    sse_payload.push_str(&format_stream_delta_sse(
                        req.inbound_format,
                        &resp_id,
                        &requested_model,
                        out_txt,
                    ));
                }
                sse_payload.push_str(&format_stream_end_sse(
                    req.inbound_format,
                    &resp_id,
                    &requested_model,
                    out_txt,
                    in_tok,
                    out_tok,
                ));
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "text/event-stream; charset=utf-8"),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    sse_payload,
                )
                    .into_response();
            }

            let out_json =
                translate_openai_response_to(req.inbound_format, &ok.openai_json, &requested_model);
            (StatusCode::OK, Json(out_json)).into_response()
        }
        Err((status, msg, last_target)) => {
            let _ = state.store.append_request_log(&RequestLogRecord {
                id: format!("rlog_{}", uuid::Uuid::new_v4().simple()),
                source: "gateway_v1".into(),
                api_format: req.inbound_format.as_str().into(),
                api_key_id,
                combo_name: last_target.as_ref().and_then(|t| t.combo_name.clone()),
                provider_id: last_target
                    .as_ref()
                    .map(|t| t.provider_id.clone())
                    .unwrap_or_else(|| "gateway".into()),
                account_id: None,
                model: last_target
                    .as_ref()
                    .map(|t| t.model.clone())
                    .unwrap_or(requested_model),
                status_code: status.as_u16(),
                stream: req.stream,
                input_tokens: estimate_messages_tokens(&req.messages),
                output_tokens: 0,
                saved_tokens,
                latency_ms,
                error_text: msg.chars().take(400).collect(),
                created_at: Utc::now().to_rfc3339(),
            });

            if req.inbound_format == InboundFormat::AnthropicMessages {
                (
                    status,
                    Json(json!({
                        "type": "error",
                        "error": { "type": "api_error", "message": msg }
                    })),
                )
                    .into_response()
            } else {
                (
                    status,
                    Json(json!({
                        "error": { "message": msg, "type": "upstream_error" }
                    })),
                )
                    .into_response()
            }
        }
    }
}

struct GatewaySuccess {
    target: ResolvedRouteTarget,
    account_id: Option<String>,
    openai_json: Value,
}

async fn execute_targets_with_failover(
    state: &AppState,
    targets: &[ResolvedRouteTarget],
    req: &CanonicalGatewayRequest,
) -> std::result::Result<GatewaySuccess, (StatusCode, String, Option<ResolvedRouteTarget>)> {
    let settings = state.store.get_settings().unwrap_or_default();
    let mut last_err: (StatusCode, String, Option<ResolvedRouteTarget>) = (
        StatusCode::BAD_GATEWAY,
        "No available route or provider for requested model".into(),
        targets.first().cloned(),
    );

    for target in targets {
        let (pool_accounts, pool_hint) = select_candidate_accounts(
            &state.store,
            &target.provider_id,
            &target.model,
            &settings.account_rotation_strategy,
            &state.account_rr_cursor,
        );

        if pool_accounts.is_empty() && pool_hint.is_some() {
            last_err = (
                StatusCode::TOO_MANY_REQUESTS,
                pool_hint.unwrap(),
                Some(target.clone()),
            );
            continue;
        }

        // 1. Official CLI Agents (`cli_claude`, `cli_codex`, `cli_gemini`) or `opencode`
        if target.provider_id == "opencode"
            || crate::cli_agents::is_cli_agent_provider(&target.provider_id)
        {
            let candidates: Vec<Option<crate::models::AiAccountRecord>> =
                if pool_accounts.is_empty() {
                    vec![None]
                } else {
                    pool_accounts.into_iter().map(Some).collect()
                };
            let prompt = flatten_messages_for_cli(&req.messages);
            for acc_opt in candidates {
                let prof_dir = acc_opt
                    .as_ref()
                    .map(|a| a.profile_dir.trim())
                    .filter(|s| !s.is_empty())
                    .map(std::path::PathBuf::from);
                let dummy_chat = dummy_gateway_chat(&target.provider_id, &target.model);
                let cancel = CancellationToken::new();
                let res = if target.provider_id == "opencode" {
                    crate::opencode::run_opencode_turn(
                        state,
                        &settings,
                        &dummy_chat,
                        None,
                        &prompt,
                        &[],
                        &[],
                        &target.model,
                        prof_dir.as_deref(),
                        cancel,
                        |_| {},
                    )
                    .await
                    .map(|o| (o.text, o.usage))
                } else {
                    crate::cli_agents::run_cli_agent_turn(
                        state,
                        &settings,
                        &dummy_chat,
                        None,
                        &target.provider_id,
                        &target.model,
                        &prompt,
                        &[],
                        &[],
                        prof_dir.as_deref(),
                        cancel,
                        |_| {},
                    )
                    .await
                    .map(|o| (o.text, o.usage))
                };

                match res {
                    Ok((text, usage)) => {
                        if let Some(ref acc) = acc_opt {
                            let _ = state.store.record_account_success(&acc.id, &target.model);
                        }
                        let in_tok = estimate_tokens(&prompt);
                        let out_tok = estimate_tokens(&text);
                        let openai_json = json!({
                            "id": format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()),
                            "object": "chat.completion",
                            "created": Utc::now().timestamp(),
                            "model": target.model,
                            "choices": [{
                                "index": 0,
                                "message": { "role": "assistant", "content": text },
                                "finish_reason": "stop",
                            }],
                            "usage": usage.unwrap_or_else(|| json!({
                                "prompt_tokens": in_tok,
                                "completion_tokens": out_tok,
                                "total_tokens": in_tok + out_tok,
                            })),
                        });
                        return Ok(GatewaySuccess {
                            target: target.clone(),
                            account_id: acc_opt.map(|a| a.id),
                            openai_json,
                        });
                    }
                    Err(e) => {
                        let err_s = e.to_string();
                        if let Some(ref acc) = acc_opt {
                            let dec = classify_fallback_error(None, &err_s, acc.backoff_level);
                            if dec.should_fallback {
                                let _ = state.store.record_account_error(
                                    &acc.id,
                                    &target.model,
                                    dec.cooldown_ms,
                                    dec.new_backoff_level,
                                    dec.model_scoped,
                                    &err_s,
                                );
                            }
                        }
                        last_err = (StatusCode::BAD_GATEWAY, err_s, Some(target.clone()));
                    }
                }
            }
            continue;
        }

        // 2. HTTP Providers (`openai_compat` | `anthropic` | `ollama`)
        let Some(prov) = state.store.get_provider(&target.provider_id).ok().flatten() else {
            last_err = (
                StatusCode::NOT_FOUND,
                format!("Provider '{}' not configured", target.provider_id),
                Some(target.clone()),
            );
            continue;
        };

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

        for (acc_opt, eff_prov) in candidates {
            match call_http_provider_openai(state, &eff_prov, &target.model, req).await {
                Ok(openai_json) => {
                    if let Some(ref acc) = acc_opt {
                        let _ = state.store.record_account_success(&acc.id, &target.model);
                    }
                    return Ok(GatewaySuccess {
                        target: target.clone(),
                        account_id: acc_opt.map(|a| a.id),
                        openai_json,
                    });
                }
                Err((status_opt, err_s)) => {
                    let dec = classify_fallback_error(
                        status_opt,
                        &err_s,
                        acc_opt.as_ref().map(|a| a.backoff_level).unwrap_or(0),
                    );
                    if let Some(ref acc) = acc_opt {
                        if dec.should_fallback {
                            let _ = state.store.record_account_error(
                                &acc.id,
                                &target.model,
                                dec.cooldown_ms,
                                dec.new_backoff_level,
                                dec.model_scoped,
                                &err_s,
                            );
                        }
                    }
                    let http_status = status_opt
                        .and_then(|c| StatusCode::from_u16(c).ok())
                        .unwrap_or(StatusCode::BAD_GATEWAY);
                    last_err = (http_status, err_s, Some(target.clone()));
                    if !dec.should_fallback {
                        return Err(last_err);
                    }
                }
            }
        }
    }

    Err(last_err)
}

async fn call_http_provider_openai(
    state: &AppState,
    prov: &ProviderConfig,
    target_model: &str,
    req: &CanonicalGatewayRequest,
) -> std::result::Result<Value, (Option<u16>, String)> {
    let eff_model = if target_model.trim().is_empty() {
        prov.default_model.trim()
    } else {
        target_model.trim()
    };
    let base = prov.base_url.trim().trim_end_matches('/');

    match prov.kind.as_str() {
        "anthropic" => {
            let url = if base.ends_with("/v1/messages") {
                base.to_string()
            } else if base.ends_with("/v1") {
                format!("{base}/messages")
            } else {
                format!("{base}/v1/messages")
            };
            let mut payload = to_anthropic_payload(req, eff_model);
            payload["stream"] = json!(false);
            let resp = state
                .http
                .post(&url)
                .header("anthropic-version", "2023-06-01")
                .header("x-api-key", prov.api_key.trim())
                .json(&payload)
                .send()
                .await
                .map_err(|e| (None, e.to_string()))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err((Some(status.as_u16()), format!("HTTP {status}: {raw}")));
            }
            let body: Value =
                serde_json::from_str(&raw).map_err(|e| (None, format!("invalid JSON: {e}")))?;
            Ok(anthropic_response_to_openai(&body, eff_model))
        }
        "ollama" => {
            let url = format!("{base}/api/chat");
            let mut payload = json!({
                "model": eff_model,
                "messages": req.messages,
                "stream": false,
            });
            if let Some(ref tools) = req.tools {
                payload["tools"] = Value::Array(tools.clone());
            }
            let resp = state
                .http
                .post(&url)
                .json(&payload)
                .send()
                .await
                .map_err(|e| (None, e.to_string()))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err((Some(status.as_u16()), format!("HTTP {status}: {raw}")));
            }
            let body: Value =
                serde_json::from_str(&raw).map_err(|e| (None, format!("invalid JSON: {e}")))?;
            let content = body["message"]["content"].as_str().unwrap_or("");
            Ok(json!({
                "id": format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()),
                "object": "chat.completion",
                "created": Utc::now().timestamp(),
                "model": eff_model,
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": content },
                    "finish_reason": "stop",
                }],
                "usage": {
                    "prompt_tokens": body["prompt_eval_count"].as_u64().unwrap_or(0),
                    "completion_tokens": body["eval_count"].as_u64().unwrap_or(0),
                    "total_tokens": body["prompt_eval_count"].as_u64().unwrap_or(0) + body["eval_count"].as_u64().unwrap_or(0),
                }
            }))
        }
        _ => {
            let url = if base.ends_with("/chat/completions") {
                base.to_string()
            } else {
                format!("{base}/chat/completions")
            };
            let mut payload = json!({
                "model": eff_model,
                "messages": req.messages,
                "stream": false,
            });
            if let Some(ref tools) = req.tools {
                payload["tools"] = Value::Array(tools.clone());
            }
            if let Some(mt) = req.max_tokens {
                payload["max_tokens"] = json!(mt);
            }
            if let Some(temp) = req.temperature {
                payload["temperature"] = json!(temp);
            }
            let mut rb = state.http.post(&url).json(&payload);
            if !prov.api_key.trim().is_empty() {
                rb = rb.bearer_auth(prov.api_key.trim());
            }
            let resp = rb.send().await.map_err(|e| (None, e.to_string()))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err((Some(status.as_u16()), format!("HTTP {status}: {raw}")));
            }
            // Some gateways return SSE text even when stream=false; handle gracefully
            if raw.trim_start().starts_with("data:") {
                let txt = collapse_sse_to_text(&raw);
                return Ok(json!({
                    "id": format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()),
                    "object": "chat.completion",
                    "created": Utc::now().timestamp(),
                    "model": eff_model,
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": txt },
                        "finish_reason": "stop",
                    }],
                }));
            }
            let body: Value =
                serde_json::from_str(&raw).map_err(|e| (None, format!("invalid JSON: {e}")))?;
            Ok(body)
        }
    }
}

fn collapse_sse_to_text(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let d = data.trim();
        if d == "[DONE]" {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(d) {
            if let Some(s) = v["choices"][0]["delta"]["content"].as_str() {
                out.push_str(s);
            } else if let Some(s) = v["delta"]["text"].as_str() {
                out.push_str(s);
            }
        }
    }
    out
}

fn estimate_messages_tokens(msgs: &[Value]) -> u64 {
    let joined: String = msgs
        .iter()
        .map(|m| m.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    estimate_tokens(&joined)
}

fn flatten_messages_for_cli(msgs: &[Value]) -> String {
    let mut out = String::new();
    for m in msgs {
        let role = m["role"].as_str().unwrap_or("user");
        let txt = if let Some(s) = m["content"].as_str() {
            s.to_string()
        } else if let Some(arr) = m["content"].as_array() {
            arr.iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            String::new()
        };
        if !txt.trim().is_empty() {
            out.push_str(&format!("[{}]\n{}\n\n", role.to_uppercase(), txt.trim()));
        }
    }
    out
}

fn dummy_gateway_chat(provider_id: &str, model: &str) -> crate::models::ChatSummary {
    let now = Utc::now().to_rfc3339();
    crate::models::ChatSummary {
        id: "gateway_v1".into(),
        title: "Ryzex Local Gateway".into(),
        session_code: "gw".into(),
        roblox_token: String::new(),
        provider_id: provider_id.into(),
        model: model.into(),
        opencode_session_id: None,
        connected: false,
        player: None,
        game: None,
        executor: String::new(),
        connected_at: None,
        last_heartbeat_at: None,
        snapshot_updated_at: None,
        instance_count: 0,
        accessible_services: 0,
        total_services: 0,
        workspace_dir: None,
        workspace_write_policy: "deny".into(),
        created_at: now.clone(),
        updated_at: now,
    }
}

/// Start a dedicated 9Router-compatible listener on `port` (e.g. 20128) serving `/v1/*`.
pub async fn start_dedicated_gateway_server(state: &AppState, port: u16) -> Result<u16> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind Ryzex Gateway on {addr}"))?;
    let bound = listener.local_addr()?.port();
    let app = build_v1_router(state.clone()).with_state(state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(bound)
}
