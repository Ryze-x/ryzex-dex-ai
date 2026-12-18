use crate::state::AppState;
use axum::extract::State;
use axum::response::Html;

/// Native Rust SSR Dashboard served at `/dashboard` on both `:18840` and `:20128` (`ryzex-dex-ai router`)
/// — gives a true 1:1 9Router browser dashboard directly from the single `.exe` with zero Node.js!
pub async fn gateway_dashboard_html(State(state): State<AppState>) -> Html<String> {
    let stats = state.store.compute_gateway_stats().ok();
    let combos = state.store.list_combos().unwrap_or_default();
    let providers = state.store.list_providers().unwrap_or_default();
    let accounts = state.store.list_accounts().unwrap_or_default();
    let keys = state.store.list_gateway_api_keys().unwrap_or_default();
    let logs = state.store.list_request_logs(30).unwrap_or_default();
    let port = *state.bound_port.lock().expect("port lock");

    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };

    let mut combo_rows = String::new();
    for c in &combos {
        let chain: Vec<String> = c
            .entries
            .iter()
            .map(|e| format!("{}/{}", esc(&e.provider_id), esc(&e.model)))
            .collect();
        combo_rows.push_str(&format!(
            "<tr><td><code>combo/{}</code></td><td>{}</td><td><code>{}</code></td></tr>",
            esc(&c.name),
            esc(&c.strategy),
            chain.join(" &rarr; ")
        ));
    }
    if combo_rows.is_empty() {
        combo_rows.push_str("<tr><td colspan='3' class='muted'>No combos configured yet (create in Ryzex Settings &rarr; Router 1:1)</td></tr>");
    }

    let mut key_rows = String::new();
    for k in &keys {
        key_rows.push_str(&format!(
            "<tr><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&k.name),
            esc(&k.key_prefix),
            k.total_requests,
            k.total_tokens,
            k.saved_tokens
        ));
    }

    let mut log_rows = String::new();
    for l in &logs {
        let cls = if l.status_code < 400 { "ok" } else { "err" };
        log_rows.push_str(&format!(
            "<tr><td class='{cls}'>{}</td><td>{}</td><td><code>{}/{}</code></td><td>{}</td><td>{}</td><td>{}ms</td></tr>",
            l.status_code,
            esc(&l.api_format),
            esc(&l.provider_id),
            esc(&l.model),
            l.input_tokens + l.output_tokens,
            l.saved_tokens,
            l.latency_ms
        ));
    }
    if log_rows.is_empty() {
        log_rows.push_str("<tr><td colspan='6' class='muted'>No gateway requests logged yet.</td></tr>");
    }

    let (tot_req, ok_req, tot_tok, saved_tok, avg_ms) = stats
        .as_ref()
        .map(|s| {
            (
                s.total_requests,
                s.success_requests,
                s.total_input_tokens + s.total_output_tokens,
                s.total_saved_tokens,
                s.avg_latency_ms,
            )
        })
        .unwrap_or((0, 0, 0, 0, 0));

    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>Ryzex Native AI Router Dashboard</title>
<style>
  body{{margin:0;background:#0f1012;color:#f3f4f6;font-family:system-ui,-apple-system,sans-serif;padding:24px}}
  .wrap{{max-width:1100px;margin:0 auto}}
  h1{{font-size:20px;margin:0 0 4px}} .sub{{color:#a1a7b3;font-size:13px;margin-bottom:20px}}
  .grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:12px;margin-bottom:20px}}
  .card{{background:#181a1f;border:1px solid rgba(255,255,255,.1);border-radius:14px;padding:14px;margin-bottom:16px}}
  .k{{color:#7b8190;font-size:11px;text-transform:uppercase}} .v{{font-size:22px;font-weight:700;margin-top:4px;font-family:ui-monospace,monospace}}
  table{{width:100%;border-collapse:collapse;font-size:12px}} th,td{{text-align:left;padding:8px;border-bottom:1px solid rgba(255,255,255,.07)}}
  th{{color:#7b8190;font-weight:600}} code{{background:#0f1012;padding:2px 6px;border-radius:6px;color:#7dd3fc}}
  .ok{{color:#4ade80;font-weight:600}} .err{{color:#f87171;font-weight:600}} .muted{{color:#7b8190;text-align:center}}
</style>
</head>
<body>
<div class="wrap">
  <h1>Ryzex Native AI Router (Rust 1:1 Gateway)</h1>
  <div class="sub">OpenAI / Anthropic / Responses Endpoint: <code>http://127.0.0.1:{port}/v1</code> · Providers: {} · Pool Accounts: {}</div>
  <div class="grid">
    <div class="card"><div class="k">Total Requests</div><div class="v">{tot_req}</div></div>
    <div class="card"><div class="k">Successful</div><div class="v ok">{ok_req}</div></div>
    <div class="card"><div class="k">Total Tokens</div><div class="v">{tot_tok}</div></div>
    <div class="card"><div class="k">RTK Tokens Saved</div><div class="v ok">{saved_tok}</div></div>
    <div class="card"><div class="k">Avg Latency</div><div class="v">{avg_ms}ms</div></div>
  </div>
  <div class="card"><strong>Combo Fallback Chains</strong><table><thead><tr><th>Combo</th><th>Strategy</th><th>Chain</th></tr></thead><tbody>{combo_rows}</tbody></table></div>
  <div class="card"><strong>Gateway API Keys (rzx_...)</strong><table><thead><tr><th>Name</th><th>Prefix</th><th>Requests</th><th>Tokens</th><th>Saved</th></tr></thead><tbody>{key_rows}</tbody></table></div>
  <div class="card"><strong>Recent Requests</strong><table><thead><tr><th>Status</th><th>Format</th><th>Route</th><th>Tokens</th><th>RTK Saved</th><th>Latency</th></tr></thead><tbody>{log_rows}</tbody></table></div>
</div>
</body>
</html>"#,
        providers.len(),
        accounts.len()
    );

    Html(html)
}
