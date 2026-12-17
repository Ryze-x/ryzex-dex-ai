#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod ai;
mod assets;
mod models;
mod opencode;
mod roblox_bridge;
mod routes;
mod state;
mod store;
mod tools;

use anyhow::{Context, Result};
use clap::Parser;
use rand::RngCore;
use state::{AppState, ShellEvent};
use std::net::SocketAddr;
use std::path::PathBuf;
use store::AppStore;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{ResizeDirection, Theme, WindowBuilder};
#[cfg(windows)]
use tao::platform::windows::WindowBuilderExtWindows;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use wry::WebViewBuilder;

#[derive(Parser, Debug)]
#[command(
    name = "ryzex-dex-ai",
    version,
    about = "Ryzex DEX AI — Native Rust Desktop Roblox DEX Explorer + AI & OpenCode Workspace"
)]
struct Args {
    /// Load WebView2 from a Vite dev server URL (e.g. http://localhost:5174)
    #[arg(long)]
    dev_url: Option<String>,

    /// Run headless HTTP/SSE server on 127.0.0.1:<PORT> without opening a native window
    #[arg(long)]
    headless_port: Option<u16>,

    /// Preferred HTTP port for the embedded Roblox bridge & UI server (default from settings: 18840)
    #[arg(long)]
    port: Option<u16>,

    /// Override data directory for SQLite database and OpenCode context files
    #[arg(long)]
    data_dir: Option<PathBuf>,
}

fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn parse_window_theme(mode: &str) -> Option<Theme> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

fn resolve_data_dir(arg: Option<PathBuf>) -> PathBuf {
    if let Some(p) = arg {
        return p;
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ryzex-dex-ai")
}

#[cfg(all(windows, has_embedded_webview2_loader))]
const EMBEDDED_WEBVIEW2_LOADER: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));

#[cfg(all(windows, has_embedded_webview2_loader))]
fn ensure_embedded_webview2_loader(data_dir: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut std::ffi::c_void;
        fn SetDllDirectoryW(lp_path_name: *const u16) -> i32;
    }

    let _ = std::fs::create_dir_all(data_dir);
    let dll_path = data_dir.join("WebView2Loader.dll");
    let needs_write = match std::fs::metadata(&dll_path) {
        Ok(m) => m.len() != EMBEDDED_WEBVIEW2_LOADER.len() as u64,
        Err(_) => true,
    };
    if needs_write {
        let _ = std::fs::write(&dll_path, EMBEDDED_WEBVIEW2_LOADER);
    }
    let dir_wide: Vec<u16> = data_dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = SetDllDirectoryW(dir_wide.as_ptr());
    }
    if dll_path.is_file() {
        let wide: Vec<u16> = dll_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = LoadLibraryW(wide.as_ptr());
        }
    }
}

#[cfg(not(all(windows, has_embedded_webview2_loader)))]
fn ensure_embedded_webview2_loader(_data_dir: &std::path::Path) {}

fn migrate_legacy_db_if_needed(new_db: &std::path::Path, legacy_db: &std::path::Path) {
    if new_db.exists() || !legacy_db.exists() {
        return;
    }
    if let Some(parent) = new_db.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::copy(legacy_db, new_db).is_ok() {
        for suffix in ["-wal", "-shm"] {
            let src_side = PathBuf::from(format!("{}{suffix}", legacy_db.display()));
            let dst_side = PathBuf::from(format!("{}{suffix}", new_db.display()));
            if src_side.exists() {
                let _ = std::fs::copy(&src_side, &dst_side);
            }
        }
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryzex_dex_ai=info".into()),
        )
        .init();

    let args = Args::parse();
    let custom_dir_set = args.data_dir.is_some();
    let data_dir = resolve_data_dir(args.data_dir);
    std::fs::create_dir_all(&data_dir).ok();
    ensure_embedded_webview2_loader(&data_dir);
    let db_path = data_dir.join("ryzex_dex_ai.db");
    if !custom_dir_set {
        if let Some(local_root) = dirs::data_local_dir() {
            let legacy_db = local_root.join("roblox-dex-ai").join("roblox_dex_ai.db");
            migrate_legacy_db_if_needed(&db_path, &legacy_db);
        }
    }
    let store = AppStore::open(&db_path).context("failed to initialize SQLite store")?;
    let settings = store.get_settings().unwrap_or_default();
    let api_token = generate_session_token();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to start Tokio runtime")?;

    // Headless mode
    if let Some(port) = args.headless_port {
        let state = AppState::new(store, api_token.clone(), data_dir, port, None);
        return rt.block_on(async move {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let listener = TcpListener::bind(addr)
                .await
                .with_context(|| format!("failed to bind {addr}"))?;
            let bound = listener.local_addr()?;
            *state.bound_port.lock().expect("port lock") = bound.port();
            let app = routes::build_router(state.clone());

            println!(
                "Ryzex DEX AI headless server listening on http://{} (token={})",
                bound, api_token
            );
            tracing::info!("Ryzex DEX AI headless server listening on http://{}", bound);

            let shutdown_state = state.clone();
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    shutdown_state.shutdown_all_async().await;
                })
                .await?;
            Ok(())
        });
    }

    // Native Desktop Window mode (tao + wry WebView2 + in-process axum)
    let event_loop = EventLoopBuilder::<ShellEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let initial_theme = parse_window_theme(&settings.theme);
    let preferred_port = args.port.unwrap_or(settings.bridge_port);

    let state = AppState::new(store, api_token, data_dir, preferred_port, Some(proxy));
    let shutdown_tok = CancellationToken::new();
    let server_shutdown = shutdown_tok.clone();
    let server_state = state.clone();

    let bound_port: u16 = rt.block_on(async move {
        let listener = match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], preferred_port))).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?,
        };
        let port = listener.local_addr()?.port();
        *server_state.bound_port.lock().expect("port lock") = port;
        let router = routes::build_router(server_state);
        tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    server_shutdown.cancelled().await;
                })
                .await;
        });
        Ok::<u16, anyhow::Error>(port)
    })?;

    let target_url = args
        .dev_url
        .clone()
        .unwrap_or_else(|| format!("http://127.0.0.1:{bound_port}/"));

    let mut wb = WindowBuilder::new()
        .with_title("Ryzex DEX AI")
        .with_inner_size(LogicalSize::new(1380.0_f64, 860.0_f64))
        .with_min_inner_size(LogicalSize::new(980.0_f64, 620.0_f64))
        .with_decorations(false)
        .with_maximized(true)
        .with_resizable(true)
        .with_theme(initial_theme);
    #[cfg(windows)]
    {
        wb = wb.with_undecorated_shadow(true);
    }
    let window = wb
        .build(&event_loop)
        .context("failed to build native window")?;

    let ipc_proxy = event_loop.create_proxy();
    let _webview = WebViewBuilder::new()
        .with_url(&target_url)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            let msg = req.body().trim();
            match msg {
                "win:drag" => {
                    let _ = ipc_proxy.send_event(ShellEvent::DragWindow);
                }
                "win:minimize" => {
                    let _ = ipc_proxy.send_event(ShellEvent::MinimizeWindow);
                }
                "win:maximize" => {
                    let _ = ipc_proxy.send_event(ShellEvent::ToggleMaximize);
                }
                "win:close" => {
                    let _ = ipc_proxy.send_event(ShellEvent::CloseWindow);
                }
                _ if msg.starts_with("win:resize:") => {
                    let dir = match &msg["win:resize:".len()..] {
                        "North" => Some(ResizeDirection::North),
                        "South" => Some(ResizeDirection::South),
                        "East" => Some(ResizeDirection::East),
                        "West" => Some(ResizeDirection::West),
                        "NorthEast" => Some(ResizeDirection::NorthEast),
                        "NorthWest" => Some(ResizeDirection::NorthWest),
                        "SouthEast" => Some(ResizeDirection::SouthEast),
                        "SouthWest" => Some(ResizeDirection::SouthWest),
                        _ => None,
                    };
                    if let Some(d) = dir {
                        let _ = ipc_proxy.send_event(ShellEvent::ResizeWindow(d));
                    }
                }
                _ => {}
            }
        })
        .build(&window)
        .context("failed to build WebView2 instance")?;

    let exit_state = state.clone();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(ShellEvent::SetTheme(mode)) => {
                window.set_theme(parse_window_theme(&mode));
            }
            Event::UserEvent(ShellEvent::DragWindow) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(ShellEvent::MinimizeWindow) => {
                window.set_minimized(true);
            }
            Event::UserEvent(ShellEvent::ToggleMaximize) => {
                window.set_maximized(!window.is_maximized());
            }
            Event::UserEvent(ShellEvent::ResizeWindow(dir)) => {
                let _ = window.drag_resize_window(dir);
            }
            Event::UserEvent(ShellEvent::CloseWindow)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                rt.block_on(exit_state.shutdown_all_async());
                shutdown_tok.cancel();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use serde_json::{json, Value};

    async fn spawn_test_server() -> (String, String, CancellationToken) {
        let tmp = std::env::temp_dir().join(format!("roblox_dex_ai_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = AppStore::open_in_memory().unwrap();
        let token = "test_app_token_abcdef123456".to_string();
        let state = AppState::new(store, token.clone(), tmp, 0, None);
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        *state.bound_port.lock().unwrap() = port;

        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        let router = routes::build_router(state);
        tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    c2.cancelled().await;
                })
                .await;
        });
        (format!("http://127.0.0.1:{port}"), token, cancel)
    }

    #[tokio::test]
    async fn full_roblox_bridge_and_provider_contract() {
        let (base, app_token, cancel) = spawn_test_server().await;
        let client = reqwest::Client::new();

        // 1. Index injects app-token & rejects unauthenticated API calls
        let idx = client.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(idx.status(), StatusCode::OK);
        let html = idx.text().await.unwrap();
        assert!(html.contains(&app_token));

        let unauth = client.get(format!("{base}/api/bootstrap")).send().await.unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // 2. Bootstrap returns default seeded chat & opencode status
        let boot: Value = client
            .get(format!("{base}/api/bootstrap"))
            .bearer_auth(&app_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let chats = boot["chats"].as_array().unwrap();
        assert_eq!(chats.len(), 1);
        let chat_id = chats[0]["id"].as_str().unwrap().to_string();
        let rbx_token = chats[0]["roblox_token"].as_str().unwrap().to_string();
        assert!(rbx_token.starts_with("rbt_"));

        // 3. Loader endpoint returns Luau script containing exact token & API URL
        let loader_resp = client
            .get(format!("{base}/api/roblox/loader?token={rbx_token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(loader_resp.status(), StatusCode::OK);
        let luau = loader_resp.text().await.unwrap();
        assert!(luau.contains(&rbx_token));
        assert!(luau.contains("/api/roblox/agent"));
        assert!(luau.contains("__RYZEX_DEX_AI_CONN_"));
        assert!(luau.contains("isActiveConn()"));

        // 4. Simulated Roblox connector: connect -> auto scan command -> snapshot -> execute -> result
        let connect_res: Value = client
            .post(format!("{base}/api/roblox/agent"))
            .json(&json!({
                "action": "connect",
                "token": rbx_token,
                "player": {
                    "userId": 2916808988i64,
                    "username": "GODGOGO66",
                    "displayName": "Z1XMON",
                    "avatarUrl": "rbxthumb://type=AvatarHeadShot&id=2916808988&w=150&h=150"
                },
                "game": {
                    "gameId": "10771706392",
                    "placeId": "115088437888566",
                    "name": "Ugc",
                    "creator": "ithadnoform"
                },
                "executor": "Roblox Studio"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(connect_res["ok"], true);
        let cmds = connect_res["commands"].as_array().unwrap();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0]["type"], "scan");
        let scan_cmd_id = cmds[0]["id"].as_str().unwrap().to_string();

        // Upload snapshot
        let snap_res: Value = client
            .post(format!("{base}/api/roblox/agent"))
            .json(&json!({
                "action": "snapshot",
                "token": rbx_token,
                "commandId": scan_cmd_id,
                "data": {
                    "capturedAt": 1700000000,
                    "stats": {
                        "totalNodes": 42,
                        "accessibleServices": 9,
                        "inaccessibleServices": 0,
                        "truncated": false
                    },
                    "services": [
                        {
                            "name": "Workspace",
                            "path": "game.Workspace",
                            "accessible": true,
                            "children": [
                                {
                                    "name": "Map",
                                    "className": "Folder",
                                    "path": "game.Workspace.Map",
                                    "depth": 1,
                                    "accessible": true,
                                    "childCount": 3,
                                    "properties": { "Name": "Map", "ClassName": "Folder", "Parent": "Workspace" }
                                }
                            ]
                        }
                    ]
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(snap_res["ok"], true);

        // Queue execute command from UI -> poll from Roblox -> submit result
        let exec_res: Value = client
            .post(format!("{base}/api/chats/{chat_id}/execute"))
            .bearer_auth(&app_token)
            .json(&json!({ "code": "return 'hello_rbx'", "filename": "test.lua" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let exec_cmd_id = exec_res["command"]["id"].as_str().unwrap().to_string();

        // 5. Verify large image attachment payload (>2.5 MB, exceeds Axum's 2 MB default) is accepted on /messages
        let big_b64 = "A".repeat(2_600_000);
        let big_msg_resp = client
            .post(format!("{base}/api/chats/{chat_id}/messages"))
            .bearer_auth(&app_token)
            .json(&json!({
                "content": "ดูรูปนี้ให้หน่อย",
                "attachments": [{
                    "id": "att_big_img",
                    "name": "screenshot.png",
                    "mime_type": "image/png",
                    "size": 1_950_000,
                    "kind": "image",
                    "data_url": format!("data:image/png;base64,{big_b64}")
                }]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(big_msg_resp.status(), StatusCode::OK);
        let _ = client
            .post(format!("{base}/api/chats/{chat_id}/cancel"))
            .bearer_auth(&app_token)
            .send()
            .await;

        let poll_res: Value = client
            .post(format!("{base}/api/roblox/agent"))
            .json(&json!({ "action": "poll", "token": rbx_token }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(poll_res["commands"][0]["id"], exec_cmd_id);

        let result_res: Value = client
            .post(format!("{base}/api/roblox/agent"))
            .json(&json!({
                "action": "result",
                "token": rbx_token,
                "commandId": exec_cmd_id,
                "ok": true,
                "output": "hello_rbx"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(result_res["ok"], true);

        // Verify chat detail reflects connected state, snapshot, and completed command
        let detail: Value = client
            .get(format!("{base}/api/chats/{chat_id}"))
            .bearer_auth(&app_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(detail["chat"]["connected"], true);
        let stored_avatar = detail["chat"]["player"]["avatar_url"].as_str().unwrap_or("");
        assert!(!stored_avatar.starts_with("rbxthumb://"));
        assert!(stored_avatar.is_empty() || stored_avatar.starts_with("https://"));
        assert_eq!(detail["chat"]["instance_count"], 42);
        assert_eq!(detail["chat"]["game"]["name"], "Ugc");
        assert_eq!(detail["snapshot"]["services"][0]["children"][0]["name"], "Map");

        // 5. Disconnect rotates token & invalidates old token immediately
        let disc: Value = client
            .post(format!("{base}/api/chats/{chat_id}/disconnect"))
            .bearer_auth(&app_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(disc["chat"]["connected"], false);
        assert_ne!(disc["chat"]["roblox_token"], rbx_token);

        let old_poll = client
            .post(format!("{base}/api/roblox/agent"))
            .json(&json!({ "action": "poll", "token": rbx_token }))
            .send()
            .await
            .unwrap();
        assert_eq!(old_poll.status(), StatusCode::UNAUTHORIZED);

        // 6. Custom AI provider CRUD
        let created_prov: Value = client
            .post(format!("{base}/api/providers"))
            .bearer_auth(&app_token)
            .json(&json!({
                "name": "My Local OpenAI",
                "kind": "openai_compat",
                "base_url": "http://127.0.0.1:11434/v1",
                "api_key": "sk-test",
                "default_model": "qwen3:8b",
                "models": ["qwen3:8b", "deepseek-r1:8b"]
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let pid = created_prov["provider"]["id"].as_str().unwrap().to_string();
        assert!(pid.starts_with("prov_"));

        let del_prov: Value = client
            .delete(format!("{base}/api/providers/{pid}"))
            .bearer_auth(&app_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(del_prov["deleted"], true);

        cancel.cancel();
    }

    #[test]
    fn avatar_url_filter_rejects_rbxthumb() {
        assert!(!roblox_bridge::is_web_image_url(
            "rbxthumb://type=AvatarHeadShot&id=2916808988&w=150&h=150"
        ));
        assert!(!roblox_bridge::is_web_image_url(""));
        assert!(roblox_bridge::is_web_image_url(
            "https://tr.rbxcdn.com/30DAY-AvatarHeadshot-abc/150/150/AvatarHeadshot/Png/noFilter"
        ));
    }

    #[tokio::test]
    async fn custom_provider_agent_tool_calling_and_utf8_streaming() {
        use axum::extract::State as AxumState;
        use axum::http::header;
        use axum::response::IntoResponse;
        use axum::routing::post;
        use axum::{Json as AxumJson, Router as AxumRouter};
        use serde_json::{json, Value};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        // 1. Mock OpenAI-compatible server: turn 1 -> streamed tool_call, turn 2 -> final Thai SSE
        let turns = Arc::new(AtomicUsize::new(0));
        let mock_app = AxumRouter::new()
            .route(
                "/v1/chat/completions",
                post(|AxumState(cnt): AxumState<Arc<AtomicUsize>>, AxumJson(body): AxumJson<Value>| async move {
                    let n = cnt.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        assert!(body["tools"].is_array());
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"search_instances\",\"arguments\":\"{\\\"query\\\":\\\"Map\\\"\"}}]}}]}\n\n",
                            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"}\"}}]}}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        (
                            [(header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                            .into_response()
                    } else {
                        // Verify tool result from real snapshot was fed back
                        let msgs = body["messages"].as_array().unwrap();
                        let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
                        let content = tool_msg["content"].as_str().unwrap();
                        assert!(content.contains("game.Workspace.Map"));
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"content\":\"พบโซนหลักคือ \"}}]}\n\n",
                            "data: {\"choices\":[{\"delta\":{\"content\":\"game.Workspace.Map\"}}],\"usage\":{\"total_tokens\":42}}\n\n",
                            "data: [DONE]\n\n"
                        );
                        (
                            [(header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                            .into_response()
                    }
                }),
            )
            .with_state(turns.clone());

        let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(mock_listener, mock_app).await;
        });

        // 2. Setup app state with a snapshot containing game.Workspace.Map
        let tmp = std::env::temp_dir().join(format!("rbx_agent_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = AppStore::open(&tmp.join("test.db")).unwrap();
        let state = AppState::new(store, "tok_test".into(), tmp, 0, None);
        let chat = state.store.create_chat(Some("Agent Test"), None, None).unwrap();
        let snap = json!({
            "capturedAt": 1700000000,
            "stats": { "totalNodes": 2, "accessibleServices": 1, "inaccessibleServices": 0, "truncated": false },
            "services": [{
                "name": "Workspace",
                "path": "game.Workspace",
                "accessible": true,
                "children": [{
                    "name": "Map",
                    "className": "Folder",
                    "path": "game.Workspace.Map",
                    "depth": 1,
                    "childCount": 1,
                    "properties": { "Name": "Map", "Position": { "x": 10.0, "y": 5.0, "z": -20.0 } },
                    "children": [{
                        "name": "SpawnZone",
                        "className": "SpawnLocation",
                        "path": "game.Workspace.Map.SpawnZone",
                        "depth": 2,
                        "childCount": 0,
                        "properties": { "Name": "SpawnZone", "Position": { "x": 12.0, "y": 5.0, "z": -18.0 } }
                    }]
                }]
            }]
        });
        state.store.save_snapshot(&chat.id, &snap).unwrap();
        let msg = state
            .store
            .append_message(&chat.id, "user", "วิเคราะห์ Map ให้หน่อย", &[], None, None, None)
            .unwrap();

        let prov = models::ProviderConfig {
            id: "prov_mock".into(),
            name: "Mock".into(),
            kind: "openai_compat".into(),
            base_url: format!("http://127.0.0.1:{mock_port}/v1"),
            api_key: "sk-mock".into(),
            default_model: "mock-m4".into(),
            models: vec!["mock-m4".into()],
            enabled: true,
            created_at: "2026-01-01T00:00:00Z".into(),
        };

        let streamed = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let s1 = streamed.clone();
        let s2 = streamed.clone();
        let res = ai::run_agent_provider_completion(
            &state,
            &chat.id,
            &prov,
            "mock-m4",
            "system",
            &[msg],
            CancellationToken::new(),
            move |d| s1.lock().unwrap().push_str(d),
            move |ev| {
                if let ai::AgentToolEvent::ResetStream = ev {
                    s2.lock().unwrap().clear();
                }
            },
        )
        .await
        .unwrap();

        let parsed_plan = tools::parse_plan_steps(&json!({
            "steps": [
                { "title": "Inspect map", "status": "done" },
                { "title": "Build UI", "status": "in_progress" }
            ]
        }));
        assert_eq!(parsed_plan.len(), 2);
        assert_eq!(parsed_plan[1].status, "in_progress");

        assert_eq!(
            ai::strip_think_blocks("<think>internal scratchpad</think>\nคำตอบจริง"),
            "คำตอบจริง"
        );

        assert_eq!(turns.load(Ordering::SeqCst), 2);
        assert_eq!(res.tool_calls.len(), 1);
        assert_eq!(res.tool_calls[0].name, "search_instances");
        assert!(res.tool_calls[0].running_label.starts_with("Searching"));
        assert!(res.tool_calls[0].done_label.starts_with("Searched"));
        assert!(res.tool_calls[0].ok);
        assert_eq!(res.text, "พบโซนหลักคือ game.Workspace.Map");
        assert_eq!(*streamed.lock().unwrap(), res.text);
    }

    #[tokio::test]
    async fn custom_provider_falls_back_from_empty_sse_to_non_stream() {
        use axum::http::header;
        use axum::response::IntoResponse;
        use axum::routing::post;
        use axum::{Json as AxumJson, Router as AxumRouter};
        use serde_json::{json, Value};

        let mock_app = AxumRouter::new().route(
            "/v1/chat/completions",
            post(|AxumJson(body): AxumJson<Value>| async move {
                if body["stream"].as_bool() == Some(true) {
                    // Simulate broken/empty SSE response from proxy
                    ([(header::CONTENT_TYPE, "text/event-stream")], String::new()).into_response()
                } else {
                    AxumJson(json!({
                        "choices": [{
                            "message": { "role": "assistant", "content": "ตอบกลับผ่าน non-stream fallback สำเร็จ" }
                        }]
                    }))
                    .into_response()
                }
            }),
        );

        let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(mock_listener, mock_app).await;
        });

        let tmp = std::env::temp_dir().join(format!("rbx_fb_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = AppStore::open(&tmp.join("test.db")).unwrap();
        let state = AppState::new(store, "tok_test".into(), tmp, 0, None);
        let chat = state.store.create_chat(Some("Fallback Test"), None, None).unwrap();
        let msg = state
            .store
            .append_message(&chat.id, "user", "สวัสดี", &[], None, None, None)
            .unwrap();
        let prov = models::ProviderConfig {
            id: "prov_fb".into(),
            name: "MockFB".into(),
            kind: "openai_compat".into(),
            base_url: format!("http://127.0.0.1:{mock_port}/v1"),
            api_key: String::new(),
            default_model: "mock-m4".into(),
            models: vec!["mock-m4".into()],
            enabled: true,
            created_at: "2026-01-01T00:00:00Z".into(),
        };

        let res = ai::run_agent_provider_completion(
            &state,
            &chat.id,
            &prov,
            "mock-m4",
            "system",
            &[msg],
            CancellationToken::new(),
            |_| {},
            |_| {},
        )
        .await
        .unwrap();

        assert_eq!(res.text, "ตอบกลับผ่าน non-stream fallback สำเร็จ");
    }

    #[tokio::test]
    async fn reasoning_only_response_never_leaks_and_triggers_finalization() {
        use axum::extract::State as AxumState;
        use axum::routing::post;
        use axum::{Json as AxumJson, Router as AxumRouter};
        use serde_json::{json, Value};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let calls = Arc::new(AtomicUsize::new(0));
        let mock_app = AxumRouter::new()
            .route(
                "/v1/chat/completions",
                post(|AxumState(cnt): AxumState<Arc<AtomicUsize>>, AxumJson(_body): AxumJson<Value>| async move {
                    let n = cnt.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        // Simulate MiniMax/DeepSeek returning ONLY reasoning_content with empty content
                        AxumJson(json!({
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": "",
                                    "reasoning_content": "Bridge is stale. Let me try inspect_instance..."
                                }
                            }]
                        }))
                    } else {
                        // Finalization pass returns clean Thai answer
                        AxumJson(json!({
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": "สรุปผลตรวจสอบแมพเรียบร้อยครับ"
                                }
                            }]
                        }))
                    }
                }),
            )
            .with_state(calls.clone());

        let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(mock_listener, mock_app).await;
        });

        let tmp = std::env::temp_dir().join(format!("rbx_reason_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = AppStore::open(&tmp.join("test.db")).unwrap();
        let state = AppState::new(store, "tok_test".into(), tmp, 0, None);
        let chat = state.store.create_chat(Some("Reason Test"), None, None).unwrap();
        let msg = state
            .store
            .append_message(&chat.id, "user", "วิเคราะห์แมพ", &[], None, None, None)
            .unwrap();
        let prov = models::ProviderConfig {
            id: "prov_r".into(),
            name: "MockR".into(),
            kind: "openai_compat".into(),
            base_url: format!("http://127.0.0.1:{mock_port}/v1"),
            api_key: String::new(),
            default_model: "minimax-m4".into(),
            models: vec!["minimax-m4".into()],
            enabled: true,
            created_at: "2026-01-01T00:00:00Z".into(),
        };

        let res = ai::run_agent_provider_completion(
            &state,
            &chat.id,
            &prov,
            "minimax-m4",
            "system",
            &[msg],
            CancellationToken::new(),
            |_| {},
            |_| {},
        )
        .await
        .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(res.text, "สรุปผลตรวจสอบแมพเรียบร้อยครับ");
        assert!(!res.text.contains("Bridge is stale"));
    }

    #[test]
    fn custom_system_prompt_modes_and_settings_compat() {
        let chat = models::ChatSummary {
            id: "c1".into(),
            title: "Test".into(),
            session_code: "rbs_u_1".into(),
            roblox_token: "rbt_1".into(),
            provider_id: "opencode".into(),
            model: "m".into(),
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
            total_services: 9,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let def_p = ai::build_roblox_system_prompt(&chat, None, "", "prepend", &[], &[]);
        assert!(def_p.contains("Ryzex DEX AI Desktop"));
        assert!(def_p.contains("search_instances"));

        let pre_p = ai::build_roblox_system_prompt(&chat, None, "My Custom Persona", "prepend", &[], &[]);
        assert!(pre_p.starts_with("My Custom Persona"));
        assert!(pre_p.contains("search_instances"));

        let rep_p = ai::build_roblox_system_prompt(&chat, None, "My Replace Persona", "replace", &[], &[]);
        assert!(rep_p.starts_with("My Replace Persona"));
        assert!(!rep_p.contains("Built-in Roblox DEX Tools"));

        // Verify skills injection (always_active vs on-demand) & store CRUD
        let sk_always = models::SkillRecord {
            id: "skill_a".into(),
            name: "Luau Style".into(),
            description: "Coding rules".into(),
            content: "Always use task.wait()".into(),
            enabled: true,
            always_active: true,
            linked_skill_ids: vec![],
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        let sk_demand = models::SkillRecord {
            id: "skill_b".into(),
            name: "HUD Builder".into(),
            description: "Build ScreenGui HUDs".into(),
            content: "Use UICorner and UIStroke".into(),
            enabled: true,
            always_active: false,
            linked_skill_ids: vec![],
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        let p_with_skills = ai::build_roblox_system_prompt(
            &chat,
            None,
            "",
            "prepend",
            &[sk_always.clone(), sk_demand.clone()],
            &[],
        );
        assert!(p_with_skills.contains("Always use task.wait()"));
        assert!(p_with_skills.contains("HUD Builder: Build ScreenGui HUDs"));
        assert!(!p_with_skills.contains("Use UICorner and UIStroke"));

        // Pinned on-demand skill gets injected in full for that turn
        let p_pinned = ai::build_roblox_system_prompt(
            &chat,
            None,
            "",
            "prepend",
            &[sk_always.clone(), sk_demand.clone()],
            &["skill_b".into()],
        );
        assert!(p_pinned.contains("Use UICorner and UIStroke"));
        assert!(ai::is_transient_provider_error(
            "The upstream service could not complete this stream."
        ));

        let mem_store_sk = AppStore::open_in_memory().unwrap();
        // Seeded defaults include ponytail (always_active), karpathy-guidelines (always_active), and roblox-gui-ux (on-demand)
        let seeded = mem_store_sk.list_skills().unwrap();
        assert!(seeded.iter().any(|s| s.name == "ponytail" && s.always_active));
        assert!(seeded
            .iter()
            .any(|s| s.name == "karpathy-guidelines" && s.always_active));
        assert!(seeded.iter().any(|s| s.name == "roblox-gui-ux" && !s.always_active));
        let base_count = seeded.len();
        mem_store_sk.upsert_skill(&sk_always).unwrap();
        mem_store_sk.upsert_skill(&sk_demand).unwrap();
        assert_eq!(mem_store_sk.list_skills().unwrap().len(), base_count + 2);
        let found_sk = mem_store_sk.find_skill_by_name("hud builder").unwrap().unwrap();
        assert_eq!(found_sk.content, "Use UICorner and UIStroke");

        // Verify legacy settings JSON without new fields still deserializes cleanly
        let legacy_json = serde_json::json!({
            "bridge_port": 18840,
            "public_base_url": "",
            "max_depth": 4,
            "max_nodes": 600,
            "theme": "dark",
            "ui_scale": "md",
            "opencode_bin": "",
            "opencode_mode": "cli",
            "opencode_server_url": "http://127.0.0.1:4096",
            "opencode_server_port": 4096,
            "opencode_workspace": "",
            "auto_scan_on_connect": true,
            "include_snapshot_in_prompt": true
        });
        let parsed: models::AppSettings = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(parsed.custom_system_prompt, "");
        assert_eq!(parsed.custom_system_prompt_mode, "prepend");

        let wrapped = tools::wrap_luau_probe_code("```lua\nadd(\"hi\")\nreturn HttpService:JSONEncode({ ok = true })\n```");
        assert!(wrapped.contains("local HttpService = game:GetService(\"HttpService\")"));
        assert!(wrapped.contains("local UserInputService = __svc(\"UserInputService\")"));
        assert!(wrapped.contains("local UIS = UserInputService"));
        assert!(wrapped.contains("local GS = GuiService"));
        assert!(wrapped.contains("local function safeSet("));
        assert!(wrapped.contains("local function safeNew("));
        assert!(wrapped.contains("local function safeDrawing("));
        assert!(wrapped.contains("local function safeDestroy("));
        assert!(wrapped.contains("local __genv = nil"));
        assert!(wrapped.contains("setfenv(__probe_run, __env)"));
        assert!(wrapped.contains("pcall(__probe_run)"));
        assert!(wrapped.contains("local add = __appendLog"));
        assert!(!wrapped.contains("```"));
        assert!(wrapped.contains("return HttpService:JSONEncode({ ok = true })"));
        assert!(tools::tool_definitions_openai().len() >= 14);
        assert_eq!(
            tools::format_probe_error(
                "CoreGui.15340.Loadstring.loadstring:569958@agent_probe.lua:102: attempt to index nil with 'MouseBehavior'",
                96
            ),
            "line 6: attempt to index nil with 'MouseBehavior'"
        );
        assert_eq!(
            tools::format_probe_error("plain error", 96),
            "plain error"
        );

        // Verify incremental update_message persists partial streaming drafts safely
        let mem_store = AppStore::open_in_memory().unwrap();
        let c = mem_store.create_chat(Some("Draft"), None, None).unwrap();
        let m = mem_store
            .append_message(&c.id, "assistant", "partial", &[], Some("p"), Some("m"), Some(&serde_json::json!({"streaming": true})))
            .unwrap();
        let updated = mem_store
            .update_message(&m.id, &c.id, "partial + more", Some(&serde_json::json!({"streaming": false})))
            .unwrap()
            .unwrap();
        assert_eq!(updated.content, "partial + more");
        assert_eq!(updated.usage.unwrap()["streaming"], false);

        // Verify orphan </think> stripping and untagged scratchpad detection
        assert_eq!(
            ai::strip_think_blocks("internal monologue here</think>คำตอบจริงภาษาไทย"),
            "คำตอบจริงภาษาไทย"
        );
        let leaked_monologue = "Source unavailable (LuaSourceContainer not readable). Actually wait — maybe camera rotates. Hmm, let me look.\n\nLet's test: call mousemoverel(100, 0) a few times and read camera yaw change.";
        assert!(ai::looks_like_untagged_scratchpad(
            leaked_monologue,
            "ทำสคริปต์ให้หน่อยเพื่อน"
        ));
        assert!(!ai::looks_like_untagged_scratchpad(
            "## สรุปผล\n```lua\nprint('ok')\n```",
            "ทำสคริปต์ให้หน่อยเพื่อน"
        ));
        assert!(!ai::looks_like_untagged_scratchpad(
            "ตรวจเรียบร้อยแล้ว เกมนี้ใช้ Scriptable camera ครับ",
            "เช็คกล้องให้หน่อย"
        ));
    }

    #[tokio::test]
    async fn untagged_scratchpad_monologue_triggers_clean_finalization() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        let call_num = Arc::new(AtomicUsize::new(0));
        let call_num_srv = call_num.clone();

        let mock_app = axum::Router::new().route(
            "/v1/chat/completions",
            axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| {
                let n = call_num_srv.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        // Round 0: call get_session_info tool
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_s1\",\"type\":\"function\",\"function\":{\"name\":\"get_session_info\",\"arguments\":\"{}\"}}]}}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        (
                            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                    } else if n == 1 {
                        // Round 1: model emits untagged English scratchpad monologue without tool_calls
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"content\":\"Source unavailable. Actually wait — maybe camera uses Scriptable. Hmm, let me check.\\n\\nLet's test: call mousemoverel(100, 0) a few times.\"}}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        (
                            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                    } else {
                        // Round 2 (finalization pass): must have tools omitted and last message role=user
                        assert!(body.get("tools").is_none());
                        let msgs = body["messages"].as_array().unwrap();
                        assert_eq!(msgs.last().unwrap()["role"], "user");
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"content\":\"เรียบร้อยครับ นี่คือโค้ดที่พร้อมใช้งาน:\\n```lua\\nprint('ready')\\n```\"}}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        (
                            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                    }
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock_app).await.unwrap();
        });

        let store = AppStore::open_in_memory().unwrap();
        let app_state = AppState::new(
            store,
            "t".into(),
            std::env::temp_dir().join("roblox_dex_ai_test_scratch"),
            18840,
            None,
        );
        let chat = app_state
            .store
            .create_chat(Some("Scratchpad Test"), None, None)
            .unwrap();
        let prov = models::ProviderConfig {
            id: "mock_ds".into(),
            name: "MockDS".into(),
            kind: "openai_compat".into(),
            base_url: format!("http://{addr}/v1"),
            api_key: "sk-test".into(),
            models: vec!["deepseek-v4".into()],
            default_model: "deepseek-v4".into(),
            enabled: true,
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        let history = vec![models::MessageRecord {
            id: "m1".into(),
            chat_id: chat.id.clone(),
            role: "user".into(),
            content: "ทำสคริปต์ให้หน่อยเพื่อน".into(),
            attachments: vec![],
            provider_id: Some("mock_ds".into()),
            model: Some("deepseek-v4".into()),
            usage: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        }];

        let streamed = Arc::new(std::sync::Mutex::new(String::new()));
        let s_delta = streamed.clone();
        let s_reset = streamed.clone();
        let res = ai::run_agent_provider_completion(
            &app_state,
            &chat.id,
            &prov,
            "deepseek-v4",
            "You are a Roblox assistant.",
            &history,
            tokio_util::sync::CancellationToken::new(),
            |d| s_delta.lock().unwrap().push_str(d),
            |ev| {
                if matches!(ev, ai::AgentToolEvent::ResetStream) {
                    s_reset.lock().unwrap().clear();
                }
            },
        )
        .await
        .unwrap();

        assert_eq!(call_num.load(Ordering::SeqCst), 3);
        assert!(res.text.contains("```lua"));
        assert!(!res.text.contains("Source unavailable"));
        assert!(!res.text.contains("Let's test"));
        let final_streamed = streamed.lock().unwrap().clone();
        assert!(!final_streamed.contains("Source unavailable"));
        assert!(final_streamed.contains("```lua"));

        // Verify active_runs run_id ownership prevents superseded run from clearing newer run
        let (r1, tok1) = app_state.register_run(&chat.id);
        let (r2, tok2) = app_state.register_run(&chat.id);
        assert!(tok1.is_cancelled());
        assert!(!tok2.is_cancelled());
        assert!(!app_state.clear_run(&chat.id, r1));
        assert!(app_state.cancel_run(&chat.id));
        assert!(tok2.is_cancelled());
        assert!(app_state.clear_run(&chat.id, r2));

        // Verify resume checkpoint builder extracts saved plan_steps, tool_calls, and partial text
        let interrupted_msg = models::MessageRecord {
            id: "msg_int".into(),
            chat_id: chat.id.clone(),
            role: "assistant".into(),
            content: "ส่วนแรกที่เขียนค้างไว้".into(),
            attachments: vec![],
            provider_id: Some("mock_ds".into()),
            model: Some("deepseek-v4".into()),
            usage: Some(serde_json::json!({
                "streaming": true,
                "plan_steps": [
                    { "title": "ตรวจ session", "status": "done" },
                    { "title": "เขียนสคริปต์", "status": "in_progress" }
                ],
                "tool_calls": [
                    {
                        "name": "inspect_live_env",
                        "ok": true,
                        "summary": "ตรวจสำเร็จ (live environment)",
                        "output_preview": "{\"camera\":{\"cameraType\":\"Scriptable\"}}"
                    }
                ]
            })),
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        let (ckpt, seed_plan) = routes::build_resume_checkpoint(&interrupted_msg);
        assert_eq!(seed_plan.len(), 2);
        assert!(ckpt.contains("[done] ตรวจ session"));
        assert!(ckpt.contains("[in_progress] เขียนสคริปต์"));
        assert!(ckpt.contains("inspect_live_env"));
        assert!(ckpt.contains("Scriptable"));
        assert!(ckpt.contains("ส่วนแรกที่เขียนค้างไว้"));
    }

    #[tokio::test]
    async fn transient_upstream_stream_error_auto_retries_and_succeeds() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        let call_num = Arc::new(AtomicUsize::new(0));
        let call_num_srv = call_num.clone();

        let mock_app = axum::Router::new().route(
            "/v1/chat/completions",
            axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| {
                let n = call_num_srv.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        // Attempt 1 (SSE): simulate upstream stream drop exactly like maxplus/qwen4
                        let sse = "data: {\"error\":{\"message\":\"The upstream service could not complete this stream.\"}}\n\n";
                        (
                            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                            sse.to_string(),
                        )
                    } else {
                        // Attempt 2: automatically switched to stream=false and succeeds cleanly
                        assert_eq!(body["stream"], false);
                        let ok_json = serde_json::json!({
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": "รันต่อสำเร็จอัตโนมัติครับ"
                                }
                            }]
                        })
                        .to_string();
                        (
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            ok_json,
                        )
                    }
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock_app).await.unwrap();
        });

        let store = AppStore::open_in_memory().unwrap();
        let app_state = AppState::new(
            store,
            "t".into(),
            std::env::temp_dir().join("roblox_dex_ai_test_retry"),
            18840,
            None,
        );
        let chat = app_state
            .store
            .create_chat(Some("Retry Test"), None, None)
            .unwrap();
        let prov = models::ProviderConfig {
            id: "mock_retry".into(),
            name: "MockRetry".into(),
            kind: "openai_compat".into(),
            base_url: format!("http://{addr}/v1"),
            api_key: "sk-test".into(),
            models: vec!["qwen4".into()],
            default_model: "qwen4".into(),
            enabled: true,
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        let history = vec![models::MessageRecord {
            id: "m1".into(),
            chat_id: chat.id.clone(),
            role: "user".into(),
            content: "ทดสอบ".into(),
            attachments: vec![],
            provider_id: Some("mock_retry".into()),
            model: Some("qwen4".into()),
            usage: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        }];

        let res = ai::run_agent_provider_completion(
            &app_state,
            &chat.id,
            &prov,
            "qwen4",
            "sys",
            &history,
            tokio_util::sync::CancellationToken::new(),
            |_| {},
            |_| {},
        )
        .await
        .unwrap();

        assert_eq!(call_num.load(Ordering::SeqCst), 2);
        assert_eq!(res.text, "รันต่อสำเร็จอัตโนมัติครับ");
    }

    #[tokio::test]
    async fn slash_commands_grill_me_seed_and_compact_window() {
        let store = AppStore::open_in_memory().unwrap();
        let skills = store.list_skills().unwrap();
        let grill = skills
            .iter()
            .find(|s| s.id == "skill_default_grill_me")
            .expect("grill-me default skill should be seeded");
        assert_eq!(grill.name, "grill-me");
        assert!(grill.enabled);
        assert!(!grill.always_active);
        assert!(grill.content.contains("Recommended"));

        // Leading slash skill parsing: single, chained, and unknown
        let (ids, names, rem) =
            routes::parse_leading_slash_skills("/grill-me อยากทำระบบ HUD ใหม่", &skills);
        assert_eq!(ids, vec!["skill_default_grill_me"]);
        assert_eq!(names, vec!["grill-me"]);
        assert_eq!(rem, "อยากทำระบบ HUD ใหม่");

        let (ids2, names2, rem2) =
            routes::parse_leading_slash_skills("/grill-me /roblox-gui-ux", &skills);
        assert_eq!(
            ids2,
            vec!["skill_default_grill_me", "skill_default_roblox_gui_ux"]
        );
        assert_eq!(names2, vec!["grill-me", "roblox-gui-ux"]);
        assert_eq!(rem2, "");

        let (ids3, _, rem3) = routes::parse_leading_slash_skills("/unknown-cmd hello", &skills);
        assert!(ids3.is_empty());
        assert_eq!(rem3, "/unknown-cmd hello");

        // End-to-end /compact endpoint + effective_history_window boundary
        let app_state = AppState::new(
            store,
            "tok_compact".into(),
            std::env::temp_dir().join("roblox_dex_ai_test_compact"),
            18840,
            None,
        );
        let chat = app_state
            .store
            .create_chat(Some("Compact Test"), Some("opencode"), None)
            .unwrap();
        app_state
            .store
            .append_message(&chat.id, "user", "ช่วยตรวจ Workspace.Map หน่อย", &[], None, None, None)
            .unwrap();
        app_state
            .store
            .append_message(
                &chat.id,
                "assistant",
                "พบ Workspace.Map.Hub และ RemoteEvent 3 ตัว",
                &[],
                None,
                None,
                None,
            )
            .unwrap();

        let router = routes::build_router(app_state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });

        let client = reqwest::Client::new();
        let resp = client
            .post(format!("http://{addr}/api/chats/{}/compact", chat.id))
            .header("Authorization", "Bearer tok_compact")
            .json(&serde_json::json!({ "focus": "เก็บชื่อ RemoteEvent ไว้" }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        let json_body: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(json_body["ok"], true);
        assert_eq!(json_body["skipped"], false);
        assert_eq!(json_body["compacted_count"], 2);

        // Append a post-compact user message and verify effective_history_window drops pre-compact turns
        app_state
            .store
            .append_message(&chat.id, "user", "ต่อจากนี้เขียน UI ได้เลย", &[], None, None, None)
            .unwrap();
        let all_msgs = app_state.store.list_messages(&chat.id).unwrap();
        let (summary, window) = ai::effective_history_window(&all_msgs);
        assert!(summary.as_deref().unwrap_or("").contains("เก็บชื่อ RemoteEvent ไว้"));
        assert_eq!(window.len(), 1);
        assert_eq!(window[0].content, "ต่อจากนี้เขียน UI ได้เลย");
    }

    #[tokio::test]
    async fn skill_linking_cycles_markdown_refs_and_use_skill_bundling() {
        let store = AppStore::open_in_memory().unwrap();
        let now = "2026-01-01T00:00:00Z".to_string();

        // Create instance-source-ui-spec.md (~11.4k chars) and link it from roblox-gui-ux (~14.3k chars)
        let spec_body = format!(
            "# Instance Source UI Spec\nMainWindow=700x600\n{}\nEND_OF_SPEC_MARKER",
            "x".repeat(11_000)
        );
        let spec = store
            .upsert_skill(&models::SkillRecord {
                id: "skill_spec_1".into(),
                name: "instance-source-ui-spec.md".into(),
                description: "Reference UI spec".into(),
                content: spec_body,
                enabled: true,
                always_active: false,
                linked_skill_ids: vec!["skill_default_roblox_gui_ux".into()], // intentional cycle test!
                created_at: now.clone(),
                updated_at: now.clone(),
            })
            .unwrap();

        let gui_body = format!(
            "# Roblox GUI Reconstruction\nUse `references/instance-source-ui-spec.md`.\n{}\nEND_OF_GUI_MARKER",
            "y".repeat(14_000)
        );
        let gui = store
            .upsert_skill(&models::SkillRecord {
                id: "skill_default_roblox_gui_ux".into(),
                name: "roblox-gui-ux".into(),
                description: "Rebuild Roblox GUI".into(),
                content: gui_body,
                enabled: true,
                always_active: false,
                linked_skill_ids: vec![spec.id.clone()],
                created_at: now.clone(),
                updated_at: now.clone(),
            })
            .unwrap();

        assert_eq!(gui.linked_skill_ids, vec!["skill_spec_1"]);

        // Path-prefixed lookup resolves references/instance-source-ui-spec.md -> instance-source-ui-spec.md
        let found = store
            .find_skill_by_name("references/instance-source-ui-spec.md")
            .unwrap()
            .expect("path-prefixed ref should resolve");
        assert_eq!(found.id, spec.id);

        // Cycle-safe resolution returns spec once without infinite loop
        let all = store.list_skills().unwrap();
        let resolved = store::resolve_linked_skills(&[gui.id.clone()], &all);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].id, spec.id);

        // System prompt: when on-demand, shows [links -> instance-source-ui-spec.md]; when pinned, inlines BOTH full docs
        let chat = store.create_chat(Some("Link Test"), None, None).unwrap();
        let prompt_ondemand = ai::build_roblox_system_prompt(&chat, None, "", "prepend", &all, &[]);
        assert!(prompt_ondemand.contains("roblox-gui-ux [links -> instance-source-ui-spec.md]"));
        assert!(!prompt_ondemand.contains("END_OF_SPEC_MARKER"));

        let prompt_pinned =
            ai::build_roblox_system_prompt(&chat, None, "", "prepend", &all, &[gui.id.clone()]);
        assert!(prompt_pinned.contains("END_OF_GUI_MARKER"));
        assert!(prompt_pinned.contains("### Linked Reference Skill: instance-source-ui-spec.md"));
        assert!(prompt_pinned.contains("END_OF_SPEC_MARKER"));

        // Tool `use_skill("roblox-gui-ux")` bundles full linked_skills without truncating 25k combined payload
        let app_state = AppState::new(
            store.clone(),
            "tok_link".into(),
            std::env::temp_dir().join("roblox_dex_ai_test_links"),
            18840,
            None,
        );
        let rec = tools::execute_tool(
            &app_state,
            &chat.id,
            &tools::ToolCallRequest {
                id: "tc_1".into(),
                name: "use_skill".into(),
                arguments: serde_json::json!({ "name": "roblox-gui-ux" }),
            },
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
        assert!(rec.ok);
        assert!(rec.summary.contains("instance-source-ui-spec.md"));
        let linked_arr = rec.output["linked_skills"].as_array().unwrap();
        assert_eq!(linked_arr.len(), 1);
        assert_eq!(linked_arr[0]["name"], "instance-source-ui-spec.md");
        assert!(linked_arr[0]["instructions"]
            .as_str()
            .unwrap()
            .contains("END_OF_SPEC_MARKER"));

        // Deleting spec scrubs dangling link from roblox-gui-ux
        assert!(store.delete_skill(&spec.id).unwrap());
        let gui_after = store.get_skill(&gui.id).unwrap().unwrap();
        assert!(gui_after.linked_skill_ids.is_empty());

        // Verify legacy roblox_dex_ai.db auto-migrates to ryzex_dex_ai.db when target does not exist
        let mig_root = std::env::temp_dir().join(format!("ryzex_mig_{}", uuid::Uuid::new_v4().simple()));
        let legacy_db = mig_root.join("roblox-dex-ai").join("roblox_dex_ai.db");
        let new_db = mig_root.join("ryzex-dex-ai").join("ryzex_dex_ai.db");
        std::fs::create_dir_all(legacy_db.parent().unwrap()).unwrap();
        std::fs::write(&legacy_db, b"legacy-sqlite-bytes").unwrap();
        migrate_legacy_db_if_needed(&new_db, &legacy_db);
        assert_eq!(std::fs::read(&new_db).unwrap(), b"legacy-sqlite-bytes");
        let _ = std::fs::remove_dir_all(&mig_root);
    }
}
