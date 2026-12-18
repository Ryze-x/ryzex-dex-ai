use crate::models::ProviderConfig;
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use axum::extract::Query;
use axum::response::Html;
use axum::routing::get;
use axum::Router;
use base64::Engine as _;
use chrono::Utc;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};

/// Compute RFC 7636 PKCE S256 code_challenge from code_verifier.
pub fn pkce_challenge_s256(verifier: &str) -> String {
    let hash = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash)
}

pub fn generate_pkce_pair() -> (String, String) {
    let mut raw = [0u8; 32];
    rand::rng().fill_bytes(&mut raw);
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
    let challenge = pkce_challenge_s256(&verifier);
    (verifier, challenge)
}

#[derive(Deserialize)]
struct OpenRouterCallbackQuery {
    code: Option<String>,
    error: Option<String>,
}

/// Start OpenRouter's official public OAuth PKCE flow:
/// 1. Starts an ephemeral localhost callback server on 127.0.0.1:0
/// 2. Opens https://openrouter.ai/auth?callback_url=...&code_challenge=...&code_challenge_method=S256
/// 3. Exchanges the returned code at POST https://openrouter.ai/api/v1/auth/keys for the user's API key
/// 4. Upserts the OpenRouter provider in SQLite and fetches available models
pub async fn start_openrouter_pkce_login(
    state: AppState,
    label: Option<String>,
    target_account_id: Option<String>,
) -> Result<String> {
    let (verifier, challenge) = generate_pkce_pair();
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind local OAuth callback port")?;
    let port = listener.local_addr()?.port();
    let callback_url = format!("http://127.0.0.1:{port}/oauth/openrouter/callback");

    let mut auth_url = url::Url::parse("https://openrouter.ai/auth")?;
    auth_url
        .query_pairs_mut()
        .append_pair("callback_url", &callback_url)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let auth_url_str = auth_url.to_string();

    let (tx, rx) = oneshot::channel::<Result<String, String>>();
    let tx_shared = Arc::new(Mutex::new(Some(tx)));

    let app = Router::new().route(
        "/oauth/openrouter/callback",
        get({
            let tx_shared = tx_shared.clone();
            move |Query(q): Query<OpenRouterCallbackQuery>| async move {
                let mut guard = tx_shared.lock().await;
                if let Some(sender) = guard.take() {
                    if let Some(code) = q.code.filter(|c| !c.trim().is_empty()) {
                        let _ = sender.send(Ok(code));
                    } else {
                        let err = q.error.unwrap_or_else(|| "missing authorization code".into());
                        let _ = sender.send(Err(err));
                    }
                }
                Html(
                    r#"<!doctype html><html><body style="font-family:system-ui;background:#090c12;color:#e2e8f0;display:grid;place-items:center;height:100vh;margin:0">
                    <div style="text-align:center;padding:28px 36px;border-radius:16px;border:1px solid #1e293b;background:#0f172a">
                      <h2 style="margin:0 0 8px;color:#38bdf8">Ryzex DEX AI — เชื่อมต่อ OpenRouter แล้ว</h2>
                      <p style="margin:0;color:#94a3b8;font-size:14px">ปิดหน้าต่างนี้แล้วกลับไปที่โปรแกรม Ryzex DEX AI ได้เลยครับ</p>
                    </div></body></html>"#,
                )
            }
        }),
    );

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    // Open user's default browser
    let _ = open::that(&auth_url_str);

    // Background exchange so the HTTP trigger route returns the auth URL immediately
    tokio::spawn(async move {
        let code_res = tokio::time::timeout(std::time::Duration::from_secs(300), rx).await;
        let _ = shutdown_tx.send(());

        let code = match code_res {
            Ok(Ok(Ok(c))) => c,
            Ok(Ok(Err(e))) => {
                state.emit(
                    "oauth_failed",
                    None,
                    json!({ "provider": "openrouter", "error": e }),
                );
                return;
            }
            _ => {
                state.emit(
                    "oauth_failed",
                    None,
                    json!({ "provider": "openrouter", "error": "หมดเวลารอการล็อกอิน OpenRouter (5 นาที)" }),
                );
                return;
            }
        };

        match exchange_openrouter_key(&state, &code, &verifier, label, target_account_id).await {
            Ok((prov, acc_pub)) => {
                let providers = state.store.list_providers().unwrap_or_default();
                let accounts: Vec<_> = state
                    .store
                    .list_accounts()
                    .unwrap_or_default()
                    .iter()
                    .map(crate::account_pool::to_public_account)
                    .collect();
                state.emit(
                    "oauth_completed",
                    None,
                    json!({
                        "provider": "openrouter",
                        "provider_config": prov,
                        "providers": providers,
                        "account": acc_pub,
                        "accounts": accounts,
                    }),
                );
            }
            Err(e) => {
                state.emit(
                    "oauth_failed",
                    None,
                    json!({ "provider": "openrouter", "error": e.to_string() }),
                );
            }
        }
    });

    Ok(auth_url_str)
}

async fn exchange_openrouter_key(
    state: &AppState,
    code: &str,
    code_verifier: &str,
    label: Option<String>,
    target_account_id: Option<String>,
) -> Result<(ProviderConfig, crate::models::AiAccountPublic)> {
    let resp = state
        .http
        .post("https://openrouter.ai/api/v1/auth/keys")
        .json(&json!({
            "code": code,
            "code_verifier": code_verifier,
            "code_challenge_method": "S256"
        }))
        .send()
        .await
        .context("failed to exchange OpenRouter PKCE code")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("OpenRouter auth exchange HTTP {status}: {text}"));
    }

    let body: Value = resp.json().await?;
    let api_key = body["key"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("OpenRouter response did not include an API key"))?
        .to_string();

    let now = Utc::now().to_rfc3339();
    let existing_accounts = state
        .store
        .list_accounts_for_provider("openrouter_oauth")
        .unwrap_or_default();
    let acc_id = target_account_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("acc_{}", uuid::Uuid::new_v4().simple()));
    let existing_match = existing_accounts.iter().find(|a| a.id == acc_id);
    let acc_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| existing_match.map(|a| a.label.clone()))
        .unwrap_or_else(|| format!("OpenRouter #{}", existing_accounts.len() + 1));

    let secret_enc = crate::vault::encrypt_secret(&api_key)?;
    let hint = crate::vault::mask_secret(&api_key);
    let acc = crate::models::AiAccountRecord {
        id: acc_id,
        provider_id: "openrouter_oauth".into(),
        label: acc_label,
        auth_kind: "oauth_key".into(),
        secret_enc,
        profile_dir: String::new(),
        account_hint: hint,
        priority: existing_match
            .map(|a| a.priority)
            .unwrap_or((existing_accounts.len() as i32 + 1) * 10),
        enabled: true,
        status: "active".into(),
        rate_limited_until: None,
        backoff_level: 0,
        model_locks: std::collections::HashMap::new(),
        success_count: existing_match.map(|a| a.success_count).unwrap_or(0),
        error_count: 0,
        last_used_at: existing_match.and_then(|a| a.last_used_at.clone()),
        last_error: String::new(),
        created_at: existing_match
            .map(|a| a.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now.clone(),
    };
    state.store.upsert_account(&acc)?;
    let acc_pub = crate::account_pool::to_public_account(&acc);

    let mut prov = state
        .store
        .get_provider("openrouter_oauth")
        .ok()
        .flatten()
        .unwrap_or_else(|| ProviderConfig {
            id: "openrouter_oauth".into(),
            name: "OpenRouter (OAuth Pool)".into(),
            kind: "openai_compat".into(),
            base_url: "https://openrouter.ai/api/v1".into(),
            api_key: String::new(),
            default_model: "qwen/qwen3-coder:free".into(),
            models: vec![
                "qwen/qwen3-coder:free".into(),
                "deepseek/deepseek-chat-v3-0324:free".into(),
                "google/gemini-2.5-flash".into(),
                "anthropic/claude-sonnet-4".into(),
            ],
            enabled: true,
            created_at: now.clone(),
        });

    let mut probe_prov = prov.clone();
    probe_prov.api_key = api_key;
    if let Ok((true, _, live_models)) = crate::ai::test_provider(&state.http, &probe_prov).await {
        if !live_models.is_empty() {
            prov.models = live_models.into_iter().take(120).collect();
            if !prov.models.iter().any(|m| m == &prov.default_model) {
                prov.default_model = prov.models[0].clone();
            }
        }
    }

    // Keep provider's api_key empty (or masked-free) because real encrypted keys live in ai_accounts
    state.store.upsert_provider(&prov)?;
    Ok((prov, acc_pub))
}
