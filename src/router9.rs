use crate::models::ProviderConfig;
use crate::state::{AppState, ManagedOpenCodeServer};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

pub const DEFAULT_ROUTER9_PORT: u16 = 20128;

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
pub struct Router9Status {
    pub installed: bool,
    pub running: bool,
    pub managed: bool,
    pub synced: bool,
    pub synced_count: usize,
    pub binary_path: String,
    pub base_url: String,
    pub dashboard_url: String,
    pub models: Vec<String>,
    pub matched_models: Vec<String>,
    pub combos: Vec<String>,
    pub error: Option<String>,
}

pub fn resolve_router9_binary() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let cands = [
                PathBuf::from(&appdata).join("npm/9router.cmd"),
                PathBuf::from(&appdata).join("npm/9router.exe"),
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
        let names: &[&str] = if cfg!(windows) {
            &["9router.exe", "9router.cmd", "9router"]
        } else {
            &["9router"]
        };
        for dir in path_var.split(sep) {
            for n in names {
                let p = Path::new(dir).join(n);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn resolve_node_binary() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for p in [
            r"C:\Program Files\nodejs\node.exe",
            r"C:\Program Files (x86)\nodejs\node.exe",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let name = if cfg!(windows) { "node.exe" } else { "node" };
        for dir in path_var.split(sep) {
            let p = Path::new(dir).join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn resolve_router9_cli_js(bin: &Path) -> Option<PathBuf> {
    if bin.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("js")).unwrap_or(false) {
        return Some(bin.to_path_buf());
    }
    if let Some(parent) = bin.parent() {
        let direct = parent.join("node_modules").join("9router").join("cli.js");
        if direct.is_file() {
            return Some(direct);
        }
    }
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        let fallback = PathBuf::from(appdata).join("npm/node_modules/9router/cli.js");
        if fallback.is_file() {
            return Some(fallback);
        }
    }
    None
}

/// Filter 9Router's model list to only model families matching providers present in Ryzex DEX AI
/// (Gemini/Google, OpenAI/Codex/GPT, Claude/Anthropic, DeepSeek, Groq, NVIDIA, OpenRouter, OpenCode, Ollama),
/// or return all models when `mode == "all"`.
pub fn filter_models_for_ryzex(models: &[String], mode: &str) -> Vec<String> {
    if mode.eq_ignore_ascii_case("all") {
        return models.to_vec();
    }
    const MATCH_TOKENS: &[&str] = &[
        "gemini",
        "google",
        "gc/",
        "ag/",
        "claude",
        "anthropic",
        "cc/",
        "gpt",
        "openai",
        "codex",
        "cx/",
        "o1",
        "o3",
        "o4",
        "deepseek",
        "ds-",
        "groq",
        "nvidia",
        "openrouter",
        "opencode",
        "ocg/",
        "ocz/",
        "ollama",
        "qwen",
        "llama",
    ];
    models
        .iter()
        .filter(|m| {
            let low = m.to_ascii_lowercase();
            MATCH_TOKENS.iter().any(|tok| low.contains(tok))
        })
        .cloned()
        .collect()
}

pub struct Router9Catalog {
    pub models: Vec<String>,
    pub combos: Vec<String>,
}

fn router9_lifecycle_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

async fn fetch_router9_catalog_timeout(
    http: &reqwest::Client,
    base_url: &str,
    timeout_secs: u64,
) -> Result<Router9Catalog> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .send()
        .await
        .with_context(|| format!("failed connecting to 9Router at {url}"))?;
    if resp.headers().get("x-ryzex-gateway").is_some() {
        return Err(anyhow!(
            "พอร์ต {DEFAULT_ROUTER9_PORT} ถูกใช้งานโดย Ryzex Gateway เอง — กรุณาเปลี่ยน Gateway Port เป็น 20129"
        ));
    }
    if !resp.status().is_success() {
        return Err(anyhow!("9Router HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await?;
    let mut combos = Vec::new();
    let mut models = Vec::new();
    let mut seen_combos = std::collections::HashSet::new();
    let mut seen_models = std::collections::HashSet::new();
    if let Some(arr) = val["data"].as_array() {
        for item in arr {
            let Some(id) = item["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let owner = item["owned_by"].as_str().unwrap_or("").trim();
            if owner.eq_ignore_ascii_case("combo") {
                if seen_combos.insert(id.to_string()) {
                    combos.push(id.to_string());
                }
            } else if seen_models.insert(id.to_string()) {
                models.push(id.to_string());
            }
        }
    }
    combos.sort();
    models.sort();
    // Prioritize combos first, then Ryzex-matched models, then everything else
    let matched = filter_models_for_ryzex(&models, "ryzex_matched");
    let mut ordered = Vec::with_capacity(combos.len() + models.len());
    let mut added = std::collections::HashSet::new();
    for c in &combos {
        if added.insert(c.clone()) {
            ordered.push(c.clone());
        }
    }
    for m in &matched {
        if added.insert(m.clone()) {
            ordered.push(m.clone());
        }
    }
    for m in models {
        if added.insert(m.clone()) {
            ordered.push(m);
        }
    }
    Ok(Router9Catalog {
        models: ordered,
        combos,
    })
}

pub async fn fetch_router9_catalog(http: &reqwest::Client, base_url: &str) -> Result<Router9Catalog> {
    fetch_router9_catalog_timeout(http, base_url, 15).await
}

pub async fn probe_router9_status(state: &AppState) -> Router9Status {
    let bin = resolve_router9_binary();
    let base_url = format!("http://127.0.0.1:{DEFAULT_ROUTER9_PORT}/v1");
    let dashboard_url = format!("http://127.0.0.1:{DEFAULT_ROUTER9_PORT}/dashboard");
    let managed = state.router9_server.lock().await.is_some();
    let saved_provider = state.store.get_provider("router9").ok().flatten();
    let synced_count = saved_provider.as_ref().map(|p| p.models.len()).unwrap_or(0);
    let synced = saved_provider.is_some() && synced_count > 0;

    let port_open = matches!(
        tokio::time::timeout(
            std::time::Duration::from_millis(250),
            tokio::net::TcpStream::connect(("127.0.0.1", DEFAULT_ROUTER9_PORT)),
        )
        .await,
        Ok(Ok(_))
    );
    if !port_open {
        let installed = bin.is_some();
        return Router9Status {
            installed,
            running: false,
            managed,
            synced,
            synced_count,
            binary_path: bin
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            base_url,
            dashboard_url,
            models: Vec::new(),
            matched_models: Vec::new(),
            combos: Vec::new(),
            error: if installed {
                Some("พบ 9Router ในเครื่องแล้ว — กด 'เชื่อม 9Router อัตโนมัติ' เพื่อเริ่มใช้งาน".into())
            } else {
                Some("ยังไม่พบ 9Router ในเครื่อง (ติดตั้งด้วย npm i -g 9router หรือเปิดเซิร์ฟเวอร์ที่พอร์ต 20128)".into())
            },
        };
    }

    match fetch_router9_catalog_timeout(&state.http, &base_url, 20).await {
        Ok(cat) => {
            let mut matched = cat.combos.clone();
            for m in filter_models_for_ryzex(&cat.models, "ryzex_matched") {
                if !matched.contains(&m) {
                    matched.push(m);
                }
            }
            Router9Status {
                installed: true,
                running: true,
                managed,
                synced,
                synced_count,
                binary_path: bin
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                base_url,
                dashboard_url,
                models: cat.models,
                matched_models: matched,
                combos: cat.combos,
                error: None,
            }
        }
        Err(err) => {
            let installed = bin.is_some();
            let err_str = err.to_string();
            let port_conflict = err_str.contains("Ryzex Gateway เอง");
            Router9Status {
                installed,
                running: false,
                managed,
                synced,
                synced_count,
                binary_path: bin
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                base_url,
                dashboard_url,
                models: Vec::new(),
                matched_models: Vec::new(),
                combos: Vec::new(),
                error: if port_conflict {
                    Some(err_str)
                } else if installed {
                    Some("พบ 9Router ในเครื่องแล้ว — กด 'เชื่อม 9Router อัตโนมัติ' เพื่อเริ่มใช้งาน".into())
                } else {
                    Some("ยังไม่พบ 9Router ในเครื่อง (ติดตั้งด้วย npm i -g 9router หรือเปิดเซิร์ฟเวอร์ที่พอร์ต 20128)".into())
                },
            }
        }
    }
}

async fn start_router9_server_locked(state: &AppState) -> Result<Router9Status> {
    let url = format!("http://127.0.0.1:{DEFAULT_ROUTER9_PORT}/v1");
    if matches!(
        tokio::time::timeout(
            std::time::Duration::from_millis(250),
            tokio::net::TcpStream::connect(("127.0.0.1", DEFAULT_ROUTER9_PORT)),
        )
        .await,
        Ok(Ok(_))
    ) && fetch_router9_catalog_timeout(&state.http, &url, 20).await.is_ok()
    {
        return Ok(probe_router9_status(state).await);
    }

    let needs_spawn = {
        let mut guard = state.router9_server.lock().await;
        match guard.as_mut() {
            Some(srv) => matches!(srv.child.try_wait(), Ok(Some(_))),
            None => true,
        }
    };
    let log_path = state.data_dir.join("router9.log");
    if needs_spawn {
        let bin = resolve_router9_binary().ok_or_else(|| {
            anyhow!("ไม่พบคำสั่ง `9router` ในเครื่อง (ติดตั้งด้วย `npm i -g 9router`)")
        })?;

        let mut cmd = if let (Some(node_bin), Some(cli_js)) =
            (resolve_node_binary(), resolve_router9_cli_js(&bin))
        {
            let mut c = Command::new(&node_bin);
            c.arg(&cli_js)
                .arg("--no-browser")
                .arg("--skip-update")
                .arg("--tray");
            c
        } else {
            let ext = bin
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if cfg!(windows) && (ext == "cmd" || ext == "bat") {
                let mut c = Command::new("cmd.exe");
                c.arg("/C")
                    .arg(&bin)
                    .arg("--no-browser")
                    .arg("--skip-update")
                    .arg("--tray");
                c
            } else {
                let mut c = Command::new(&bin);
                c.arg("--no-browser").arg("--skip-update").arg("--tray");
                c
            }
        };
        apply_no_window(&mut cmd);
        cmd.stdin(Stdio::null());
        if let Ok(out_file) = std::fs::File::create(&log_path) {
            if let Ok(err_file) = out_file.try_clone() {
                cmd.stdout(Stdio::from(out_file))
                    .stderr(Stdio::from(err_file));
            } else {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let child = cmd.spawn().context("failed to start 9router")?;

        *state.router9_server.lock().await = Some(ManagedOpenCodeServer {
            child,
            url: url.clone(),
        });
    }

    let mut tcp_ok = false;
    // 1. Wait up to 25s for TCP port 20128 to start listening
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(("127.0.0.1", DEFAULT_ROUTER9_PORT))
            .await
            .is_ok()
        {
            tcp_ok = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }

    // 2. Give Next.js server up to 30s to compile and answer /v1/models
    let mut last_http_err = String::new();
    for _ in 0..12 {
        match fetch_router9_catalog_timeout(&state.http, &url, 20).await {
            Ok(_) => {
                last_http_err.clear();
                break;
            }
            Err(e) => {
                last_http_err = format!("{e:#}");
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
    }

    let mut status = probe_router9_status(state).await;
    if !status.running {
        if !last_http_err.is_empty() {
            status.error = Some(format!(
                "9Router tcp_ok={tcp_ok} probe_err={last_http_err}"
            ));
        } else if let Ok(log_txt) = std::fs::read_to_string(&log_path) {
            let tail: Vec<&str> = log_txt.lines().rev().take(4).collect();
            let snippet = tail.into_iter().rev().collect::<Vec<_>>().join(" | ");
            if !snippet.trim().is_empty() {
                status.error = Some(format!(
                    "{} ({})",
                    status.error.unwrap_or_default(),
                    snippet.chars().take(240).collect::<String>()
                ));
            }
        }
    }
    Ok(status)
}

pub async fn start_router9_server(state: &AppState) -> Result<Router9Status> {
    let _guard = router9_lifecycle_lock().lock().await;
    start_router9_server_locked(state).await
}

pub async fn stop_router9_server(state: &AppState) -> Result<Router9Status> {
    let _lock = router9_lifecycle_lock().lock().await;
    let mut guard = state.router9_server.lock().await;
    if let Some(mut srv) = guard.take() {
        let _ = srv.child.kill().await;
    }
    drop(guard);
    Ok(probe_router9_status(state).await)
}

pub fn router9_db_path() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(appdata).join("9router").join("db").join("data.sqlite");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".9router").join("db").join("data.sqlite");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Read the active local 9Router API key from 9Router's own SQLite DB (read-only) so
/// Ryzex can authenticate to http://127.0.0.1:20128/v1 without manual key copying.
pub fn resolve_local_router9_api_key() -> Option<String> {
    let db_path = router9_db_path()?;
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT key FROM apiKeys WHERE isActive = 1
             ORDER BY CASE WHEN name = 'Default Key' THEN 0 ELSE 1 END, rowid ASC
             LIMIT 1",
        )
        .ok()?;
    let key: Option<String> = stmt.query_row([], |r| r.get::<_, String>(0)).ok();
    key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

fn resolve_router9_effective_key(state: &AppState) -> String {
    if let Ok(Some(existing)) = state.store.get_provider("router9") {
        if let Ok(dec) = crate::vault::decrypt_secret(&existing.api_key) {
            let trimmed = dec.trim().to_string();
            if !trimmed.is_empty() && trimmed != "9router" {
                return trimmed;
            }
        }
    }
    resolve_local_router9_api_key().unwrap_or_else(|| "9router".into())
}

pub async fn sync_router9_provider(
    state: &AppState,
    filter_mode: &str,
) -> Result<(ProviderConfig, usize)> {
    let base_url = format!("http://127.0.0.1:{DEFAULT_ROUTER9_PORT}/v1");
    let cat = fetch_router9_catalog(&state.http, &base_url).await?;
    let mut final_models = if filter_mode.eq_ignore_ascii_case("ryzex_matched") {
        let mut out = cat.combos.clone();
        for m in filter_models_for_ryzex(&cat.models, "ryzex_matched") {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        if out.is_empty() {
            cat.models.clone()
        } else {
            out
        }
    } else {
        cat.models.clone()
    };
    if final_models.is_empty() {
        return Err(anyhow!(
            "9Router กำลังทำงานอยู่แต่ยังไม่มีโมเดลที่ล็อกอิน — กด 'เปิดหน้า Login 9Router' เพื่อเชื่อมบัญชีก่อน"
        ));
    }
    if final_models.len() > 750 {
        final_models.truncate(750);
    }
    let raw_key = resolve_router9_effective_key(state);
    let stored_key = crate::vault::encrypt_secret(&raw_key).unwrap_or(raw_key);
    let count = final_models.len();
    let prov = ProviderConfig {
        id: "router9".into(),
        name: "9Router (Auto)".into(),
        kind: "openai_compat".into(),
        base_url,
        api_key: stored_key,
        default_model: final_models[0].clone(),
        models: final_models,
        enabled: true,
        created_at: Utc::now().to_rfc3339(),
    };
    state.store.upsert_provider(&prov)?;
    Ok((prov, count))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeVerdict {
    Alive,
    RateLimited,
    Dead,
}

pub fn classify_model_probe_outcome(status: Option<u16>, body: &str) -> ProbeVerdict {
    let low = body.to_ascii_lowercase();
    if matches!(status, Some(200..=299))
        && (low.contains("\"choices\"") || low.contains("\"content\"") || low.contains("\"message\""))
    {
        return ProbeVerdict::Alive;
    }
    if status == Some(429)
        || low.contains("[429]")
        || low.contains("rate limit")
        || low.contains("rate_limit")
        || low.contains("too many requests")
        || low.contains("cooldown")
        || low.contains("all accounts")
        || low.contains("freeusagelimiterror")
        || low.contains("quota")
    {
        return ProbeVerdict::RateLimited;
    }
    ProbeVerdict::Dead
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneRouter9Result {
    pub tested_count: usize,
    pub alive_count: usize,
    pub rate_limited_count: usize,
    pub kept_count: usize,
    pub removed_count: usize,
    pub removed_models: Vec<String>,
    pub router9_db_updated: bool,
}

fn disable_dead_models_in_router9_db(dead_ids: &[String]) -> bool {
    let Some(db_path) = router9_db_path() else {
        return false;
    };
    if dead_ids.is_empty() {
        return false;
    }
    let Ok(conn) = rusqlite::Connection::open(db_path) else {
        return false;
    };
    let mut by_prefix: HashMap<String, Vec<String>> = HashMap::new();
    for mid in dead_ids {
        let Some((pref, bare)) = mid.split_once('/') else {
            continue;
        };
        let keys: &[&str] = match pref {
            "ag" => &["ag", "antigravity"],
            "cl" => &["cl", "cline"],
            "oc" => &["oc", "opencode"],
            "gcli" => &["gcli", "grok-cli"],
            other => {
                by_prefix
                    .entry(other.to_string())
                    .or_default()
                    .push(bare.to_string());
                continue;
            }
        };
        for k in keys {
            by_prefix
                .entry((*k).to_string())
                .or_default()
                .push(bare.to_string());
        }
    }
    for (k, new_ids) in by_prefix {
        let existing_raw: Option<String> = conn
            .query_row(
                "SELECT value FROM kv WHERE scope='disabledModels' AND key=?1",
                [&k],
                |r| r.get(0),
            )
            .ok();
        let mut set: HashSet<String> = existing_raw
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .collect();
        for nid in new_ids {
            set.insert(nid);
        }
        let mut merged: Vec<String> = set.into_iter().collect();
        merged.sort();
        if let Ok(json_s) = serde_json::to_string(&merged) {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO kv(scope, key, value) VALUES('disabledModels', ?1, ?2)",
                rusqlite::params![k, json_s],
            );
        }
    }
    true
}

/// Probe models against the target OpenAI-compatible base URL, drop confirmed dead models,
/// keep combos + verified 200 + rate-limited models (verified 200 ordered first), and optionally
/// mark dead models disabled in 9Router's local SQLite `disabledModels`.
pub async fn prune_router9_models_at(
    state: &AppState,
    base_url: &str,
    api_key: &str,
    also_prune_9router_db: bool,
) -> Result<(PruneRouter9Result, ProviderConfig)> {
    let prov = match state.store.get_provider("router9").ok().flatten() {
        Some(p) if !p.models.is_empty() => p,
        _ => sync_router9_provider(state, "all").await?.0,
    };
    let cat_combos: HashSet<String> = fetch_router9_catalog_timeout(&state.http, base_url, 10)
        .await
        .map(|c| c.combos.into_iter().collect())
        .unwrap_or_default();

    let chat_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let client = state.http.clone();
    let key_owned = api_key.trim().to_string();
    let models = prov.models.clone();
    let tested_count = models.len();

    let verdicts: Vec<(String, ProbeVerdict)> = stream::iter(models.into_iter().map(|mid| {
        let client = client.clone();
        let url = chat_url.clone();
        let key = key_owned.clone();
        let is_combo = cat_combos.contains(&mid);
        async move {
            let timeout_secs = if is_combo { 24 } else { 14 };
            let payload = serde_json::json!({
                "model": mid,
                "messages": [{ "role": "user", "content": "1" }],
                "max_tokens": 1,
                "stream": false
            });
            let mut req = client
                .post(&url)
                .timeout(std::time::Duration::from_secs(timeout_secs))
                .json(&payload);
            if !key.is_empty() {
                req = req.bearer_auth(&key);
            }
            let verdict = match req.send().await {
                Ok(resp) => {
                    let st = resp.status().as_u16();
                    let body = resp.text().await.unwrap_or_default();
                    classify_model_probe_outcome(Some(st), &body)
                }
                Err(_) => ProbeVerdict::Dead,
            };
            (mid, verdict)
        }
    }))
    .buffer_unordered(12)
    .collect()
    .await;

    let mut alive = Vec::new();
    let mut rate_limited = Vec::new();
    let mut removed = Vec::new();
    for (mid, v) in verdicts {
        match v {
            ProbeVerdict::Alive => alive.push(mid),
            ProbeVerdict::RateLimited => rate_limited.push(mid),
            ProbeVerdict::Dead => removed.push(mid),
        }
    }

    // Preserve combos first (unless dead), then verified 200 OK models, then 429 rate-limited ones
    let mut kept = Vec::with_capacity(alive.len() + rate_limited.len());
    for m in &alive {
        if cat_combos.contains(m) {
            kept.push(m.clone());
        }
    }
    for m in &rate_limited {
        if cat_combos.contains(m) && !kept.contains(m) {
            kept.push(m.clone());
        }
    }
    for m in &alive {
        if !kept.contains(m) {
            kept.push(m.clone());
        }
    }
    for m in &rate_limited {
        if !kept.contains(m) {
            kept.push(m.clone());
        }
    }

    let router9_db_updated = if also_prune_9router_db && !removed.is_empty() {
        disable_dead_models_in_router9_db(&removed)
    } else {
        false
    };

    let mut updated_prov = prov.clone();
    if !kept.is_empty() {
        updated_prov.models = kept.clone();
        updated_prov.default_model = kept[0].clone();
    } else {
        updated_prov.models.clear();
        updated_prov.default_model.clear();
    }
    state.store.upsert_provider(&updated_prov)?;

    let res = PruneRouter9Result {
        tested_count,
        alive_count: alive.len(),
        rate_limited_count: rate_limited.len(),
        kept_count: kept.len(),
        removed_count: removed.len(),
        removed_models: removed,
        router9_db_updated,
    };
    Ok((res, updated_prov))
}

pub async fn prune_router9_dead_models(
    state: &AppState,
    also_prune_9router_db: bool,
) -> Result<(PruneRouter9Result, Router9Status, ProviderConfig)> {
    let _guard = router9_lifecycle_lock().lock().await;
    let status = start_router9_server_locked(state).await?;
    if !status.running {
        return Err(anyhow!(
            status
                .error
                .unwrap_or_else(|| "ไม่สามารถเชื่อมต่อ 9Router ที่พอร์ต 20128 ได้".into())
        ));
    }
    let base_url = format!("http://127.0.0.1:{DEFAULT_ROUTER9_PORT}/v1");
    let raw_key = resolve_router9_effective_key(state);
    let (res, prov) =
        prune_router9_models_at(state, &base_url, &raw_key, also_prune_9router_db).await?;
    let updated_status = probe_router9_status(state).await;
    let providers = state.store.list_providers().unwrap_or_default();
    state.emit(
        "router9_updated",
        None,
        serde_json::json!({
            "router9": updated_status,
            "providers": providers,
            "synced_count": res.kept_count,
        }),
    );
    Ok((res, updated_status, prov))
}

/// Unified 1-click Auto-Connect: ensures 9Router is running on :20128, syncs all combos & models,
/// and broadcasts `router9_updated` over SSE so the UI updates automatically.
pub async fn connect_router9_auto(
    state: &AppState,
    filter_mode: &str,
) -> Result<(Router9Status, ProviderConfig, usize)> {
    let _guard = router9_lifecycle_lock().lock().await;
    let status = start_router9_server_locked(state).await?;
    if !status.running {
        return Err(anyhow!(
            status
                .error
                .unwrap_or_else(|| "ไม่สามารถเชื่อมต่อ 9Router ที่พอร์ต 20128 ได้".into())
        ));
    }
    let (provider, count) = sync_router9_provider(state, filter_mode).await?;
    let updated_status = probe_router9_status(state).await;
    let providers = state.store.list_providers().unwrap_or_default();
    state.emit(
        "router9_updated",
        None,
        serde_json::json!({
            "router9": updated_status,
            "providers": providers,
            "synced_count": count,
        }),
    );
    Ok((updated_status, provider, count))
}

/// Background startup hook: if 9Router is already running on :20128 or `auto_connect_router9` is enabled
/// and the binary is installed, connect & sync silently without user intervention.
pub async fn startup_auto_connect_router9(state: AppState) {
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let settings = state.store.get_settings().unwrap_or_default();
    let status = probe_router9_status(&state).await;
    let should_connect =
        status.running || ((settings.auto_connect_router9 || settings.auto_start_router9) && resolve_router9_binary().is_some());
    if !should_connect {
        return;
    }
    if let Err(err) = connect_router9_auto(&state, "all").await {
        tracing::debug!("startup 9Router auto-connect skipped/pending: {err}");
    }
}
