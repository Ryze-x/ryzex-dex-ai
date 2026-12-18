use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Write a temporary MCP client config JSON pointing to this executable's `mcp` subcommand
/// so official CLIs (Claude Code, Gemini CLI, etc.) can invoke Ryzex's live Roblox DEX & workspace tools.
pub fn write_mcp_config_file(
    data_dir: &Path,
    chat_id: &str,
    server_url: &str,
    api_token: &str,
) -> Result<PathBuf> {
    let exe = std::env::current_exe().context("failed to resolve current exe for MCP config")?;
    let cfg_dir = data_dir.join("mcp_configs");
    std::fs::create_dir_all(&cfg_dir).ok();
    let cfg_path = cfg_dir.join(format!("{chat_id}_mcp.json"));
    let cfg = json!({
        "mcpServers": {
            "ryzex-dex": {
                "command": exe.to_string_lossy(),
                "args": [
                    "mcp",
                    "--chat", chat_id,
                    "--server", server_url,
                    "--token", api_token
                ]
            }
        }
    });
    std::fs::write(&cfg_path, serde_json::to_string_pretty(&cfg)?)?;
    Ok(cfg_path)
}

/// Convert Ryzex's OpenAI tool definitions into MCP `tools/list` schema objects.
pub fn mcp_tool_list() -> Vec<Value> {
    crate::tools::tool_definitions_openai()
        .into_iter()
        .map(|t| {
            let f = &t["function"];
            json!({
                "name": f["name"],
                "description": f["description"],
                "inputSchema": f["parameters"],
            })
        })
        .collect()
}

/// Handle one JSON-RPC 2.0 MCP message (used by both stdio loop and unit tests).
pub async fn handle_mcp_request(
    msg: &Value,
    http: &reqwest::Client,
    server_url: &str,
    chat_id: &str,
    api_token: &str,
) -> Option<Value> {
    let method = msg["method"].as_str().unwrap_or("");
    let id = msg.get("id").cloned();

    // JSON-RPC notifications have no id and expect no response
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let req_id = id.unwrap();

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "ryzex-dex-ai",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "tools": mcp_tool_list()
            }
        })),
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("").trim();
            let arguments = msg["params"]
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if name.is_empty() {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32602, "message": "missing tool name" }
                }));
            }

            let endpoint = format!(
                "{}/api/chats/{}/tools/invoke",
                server_url.trim_end_matches('/'),
                chat_id
            );
            let resp = http
                .post(&endpoint)
                .header("x-app-token", api_token)
                .json(&json!({ "name": name, "arguments": arguments }))
                .send()
                .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    let body: Value = r.json().await.unwrap_or_else(|_| json!({ "ok": false }));
                    let ok = body["ok"].as_bool().unwrap_or(false);
                    let text = serde_json::to_string_pretty(&body["output"])
                        .unwrap_or_else(|_| body["output"].to_string());
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": !ok
                        }
                    }))
                }
                Ok(r) => {
                    let status = r.status();
                    let err_txt = r.text().await.unwrap_or_default();
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("HTTP {status}: {err_txt}") }],
                            "isError": true
                        }
                    }))
                }
                Err(e) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": format!("bridge request failed: {e}") }],
                        "isError": true
                    }
                })),
            }
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {other}")
            }
        })),
    }
}

/// Run the JSON-RPC 2.0 MCP server over stdin/stdout (newline-delimited JSON).
pub async fn run_stdio_mcp_server(
    chat_id: &str,
    server_url: &str,
    api_token: &str,
) -> Result<()> {
    if chat_id.trim().is_empty() || server_url.trim().is_empty() {
        return Err(anyhow!("--chat and --server are required for MCP mode"));
    }
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(330))
        .build()?;

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(reply) = handle_mcp_request(&msg, &http, server_url, chat_id, api_token).await {
            let encoded = serde_json::to_string(&reply)?;
            writeln!(stdout, "{encoded}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
