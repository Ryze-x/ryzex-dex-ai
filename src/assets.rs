use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use serde_json::json;

#[cfg(has_embedded_dist)]
#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
struct EmbeddedDist;

const DESKTOP_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data: https:; connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const FALLBACK_INDEX_HTML: &str = r#"<!doctype html>
<html lang="th" class="dark" data-theme="dark">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <meta name="app-token" content="__APP_TOKEN__" />
    <title>Roblox DEX AI</title>
    <style>
      body { margin: 0; font-family: system-ui, sans-serif; background: #0f1012; color: #f3f4f6; display: grid; place-items: center; min-height: 100vh; }
      .card { background: #16181d; border: 1px solid rgba(255,255,255,0.08); border-radius: 16px; padding: 28px 32px; max-width: 480px; text-align: center; }
      h1 { margin: 0 0 8px; font-size: 20px; color: #6384ff; }
      p { margin: 0; font-size: 14px; color: #a1a7b3; line-height: 1.6; }
      code { background: #1f2229; padding: 2px 6px; border-radius: 6px; color: #e5e7eb; }
    </style>
  </head>
  <body>
    <div class="card">
      <h1>Roblox DEX AI Backend Ready</h1>
      <p>Embedded frontend bundle (<code>web/dist</code>) has not been built yet. Run <code>npm run build</code> in <code>web</code> and rebuild <code>roblox-dex-ai</code>.</p>
    </div>
  </body>
</html>"#;

pub fn is_loopback_request(headers: &HeaderMap) -> bool {
    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        let host_only = strip_port(host);
        if !is_loopback_host(host_only) {
            return false;
        }
    }
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !origin.is_empty() {
            if let Ok(parsed) = url::Url::parse(origin) {
                if let Some(h) = parsed.host_str() {
                    if !is_loopback_host(h) {
                        return false;
                    }
                } else {
                    return false;
                }
            } else {
                return false;
            }
        }
    }
    true
}

fn strip_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1" | "[::1]"
    )
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub async fn api_auth_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if !is_loopback_request(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({
                "error": "forbidden",
                "message": "local loopback origin required"
            })),
        )
            .into_response();
    }

    let provided = extract_api_token(req.headers(), req.uri());
    if !constant_time_eq(provided.as_bytes(), state.api_token.as_bytes()) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({
                "error": "unauthorized",
                "message": "missing or invalid session token"
            })),
        )
            .into_response();
    }

    next.run(req).await
}

fn extract_api_token(headers: &HeaderMap, uri: &Uri) -> String {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let t = tok.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    if let Some(hdr) = headers.get("x-app-token").and_then(|v| v.to_str().ok()) {
        let t = hdr.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Some(q) = uri.query() {
        for pair in q.split('&') {
            if let Some(val) = pair.strip_prefix("token=") {
                return url::form_urlencoded::parse(format!("t={val}").as_bytes())
                    .next()
                    .map(|(_, v)| v.into_owned())
                    .unwrap_or_else(|| val.to_string());
            }
        }
    }
    String::new()
}

pub async fn serve_index(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "local origin required").into_response();
    }

    let raw = read_index_html();
    let html = raw.replace("__APP_TOKEN__", &state.api_token);
    let mut resp = Html(html).into_response();
    let h = resp.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(DESKTOP_CSP),
    );
    resp
}

pub async fn serve_static(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "local origin required").into_response();
    }

    let path = uri.path().trim_start_matches('/');
    if path.is_empty() || path == "index.html" {
        return serve_index(State(state), headers).await;
    }

    if let Some(bytes) = read_embedded_asset(path) {
        let mime = mime_guess::from_path(path)
            .first_or_octet_stream()
            .to_string();
        let mut resp = (StatusCode::OK, bytes).into_response();
        if let Ok(val) = HeaderValue::from_str(&mime) {
            resp.headers_mut().insert(header::CONTENT_TYPE, val);
        }
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        resp.headers_mut().insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        return resp;
    }

    if !path.starts_with("api/") && !path.contains('.') {
        return serve_index(State(state), headers).await;
    }

    StatusCode::NOT_FOUND.into_response()
}

fn read_index_html() -> String {
    #[cfg(has_embedded_dist)]
    {
        if let Some(file) = EmbeddedDist::get("index.html") {
            return String::from_utf8_lossy(file.data.as_ref()).into_owned();
        }
    }
    FALLBACK_INDEX_HTML.to_string()
}

fn read_embedded_asset(path: &str) -> Option<Vec<u8>> {
    #[cfg(has_embedded_dist)]
    {
        if let Some(file) = EmbeddedDist::get(path) {
            return Some(file.data.into_owned());
        }
    }
    let _ = path;
    None
}
