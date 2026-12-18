use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use url::Url;

const MAX_DOWNLOAD_BYTES: usize = 1_048_576; // 1 MB cap
const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        // 100.64.0.0/10 (CGNAT / shared address space)
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
        // 0.0.0.0/8
        || o[0] == 0
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(mapped);
    }
    let segs = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // fc00::/7 (Unique Local Address)
        || (segs[0] & 0xfe00) == 0xfc00
        // fe80::/10 (Link-local)
        || (segs[0] & 0xffc0) == 0xfe80
}

pub fn validate_public_url_syntax(raw_url: &str) -> Result<Url, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("URL ว่าง".into());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("URL ไม่ถูกต้อง: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("ไม่อนุญาตโปรโตคอล '{other}' (รองรับเฉพาะ http/https)")),
    }
    let host = parsed
        .host_str()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "URL ไม่มี hostname".to_string())?;
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower == "metadata.google.internal"
    {
        return Err(format!("ไม่อนุญาตเข้าถึง host ภายใน ({host})"));
    }
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(format!("ไม่อนุญาตเข้าถึง IP ภายใน ({ip})"));
        }
    }
    Ok(parsed)
}

async fn validate_public_url_resolved(raw_url: &str) -> Result<Url, String> {
    let parsed = validate_public_url_syntax(raw_url)?;
    let host = parsed.host_str().unwrap_or_default();
    let port = parsed.port_or_known_default().unwrap_or(443);

    if host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>().is_ok() {
        return Ok(parsed);
    }

    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("แปลงโดเมนไม่สำเร็จ ({host}): {e}"))?;
    let mut found_any = false;
    for addr in addrs {
        found_any = true;
        if is_forbidden_ip(addr.ip()) {
            return Err(format!("ไม่อนุญาตเข้าถึง IP ภายใน ({})", addr.ip()));
        }
    }
    if !found_any {
        return Err(format!("ไม่พบ DNS ของ {host}"));
    }
    Ok(parsed)
}

fn web_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(DEFAULT_USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("สร้าง HTTP client ไม่สำเร็จ: {e}"))
}

async fn fetch_url_text_with_safe_redirects(
    client: &reqwest::Client,
    initial_url: &str,
    max_bytes: usize,
) -> Result<(Url, reqwest::StatusCode, String, String), String> {
    let mut current = validate_public_url_resolved(initial_url).await?;
    for _hop in 0..5 {
        let resp = client
            .get(current.clone())
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,text/plain,application/json;q=0.9,*/*;q=0.8",
            )
            .header(reqwest::header::ACCEPT_LANGUAGE, "th,en-US;q=0.9,en;q=0.8")
            .send()
            .await
            .map_err(|e| format!("เชื่อมต่อ {current} ไม่สำเร็จ: {e}"))?;

        let status = resp.status();
        if status.is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Redirect ไม่มี Location header".to_string())?;
            let next_url = current
                .join(loc.trim())
                .map_err(|e| format!("Redirect URL ไม่ถูกต้อง: {e}"))?;
            current = validate_public_url_resolved(next_url.as_str()).await?;
            continue;
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let bytes = read_limited_body(resp, max_bytes).await?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        return Ok((current, status, content_type, text));
    }
    Err("Redirect มากเกิน 5 ครั้ง".into())
}

async fn read_limited_body(mut resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("อ่านข้อมูลจากเว็บไม่สำเร็จ: {e}"))?
    {
        let remaining = max_bytes.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        if chunk.len() <= remaining {
            out.extend_from_slice(&chunk);
        } else {
            out.extend_from_slice(&chunk[..remaining]);
            break;
        }
    }
    Ok(out)
}

pub fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&i| i <= 12) {
            let entity = &after[..semi];
            let replaced = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" | "#x27" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = replaced {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn strip_tag_block(lower_html: &str, html: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(html.len());
    let mut idx = 0usize;
    while idx < html.len() {
        if let Some(rel_start) = lower_html[idx..].find(&open) {
            let start = idx + rel_start;
            // Ensure tag name boundary (`>` or whitespace)
            let next_ch = lower_html.as_bytes().get(start + open.len()).copied();
            if !matches!(next_ch, Some(b'>' | b' ' | b'\n' | b'\r' | b'\t' | b'/')) {
                out.push_str(&html[idx..start + open.len()]);
                idx = start + open.len();
                continue;
            }
            out.push_str(&html[idx..start]);
            if let Some(rel_end) = lower_html[start..].find(&close) {
                idx = start + rel_end + close.len();
            } else {
                break;
            }
        } else {
            out.push_str(&html[idx..]);
            break;
        }
    }
    out
}

pub fn html_to_clean_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript", "svg", "template"] {
        let lower = s.to_ascii_lowercase();
        s = strip_tag_block(&lower, &s, tag);
    }

    // Preserve line breaks for block tags & headings/code blocks before stripping tags
    let mut text = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < s.len() {
        if bytes[i] == b'<' {
            if let Some(rel_gt) = s[i..].find('>') {
                let tag_inner = s[i + 1..i + rel_gt].trim();
                let tag_name = tag_inner
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(
                    tag_name.as_str(),
                    "p" | "div"
                        | "br"
                        | "li"
                        | "tr"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "pre"
                        | "blockquote"
                        | "section"
                        | "article"
                ) {
                    text.push('\n');
                }
                i += rel_gt + 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        text.push(ch);
        i += ch.len_utf8();
    }

    let decoded = decode_html_entities(&text);
    let mut lines = Vec::new();
    let mut blank_run = 0usize;
    for raw_line in decoded.lines() {
        let collapsed: String = raw_line.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !lines.is_empty() {
                lines.push(String::new());
            }
        } else {
            blank_run = 0;
            lines.push(collapsed);
        }
    }
    lines.join("\n").trim().to_string()
}

pub fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let gt = lower[start..].find('>')?;
    let body_start = start + gt + 1;
    let end = lower[body_start..].find("</title>")?;
    let raw = &html[body_start..body_start + end];
    let clean = decode_html_entities(raw).split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

pub fn resolve_ddg_href(raw_href: &str) -> String {
    let unescaped = decode_html_entities(raw_href.trim());
    let candidate = if unescaped.starts_with("//") {
        format!("https:{unescaped}")
    } else if unescaped.starts_with('/') {
        format!("https://duckduckgo.com{unescaped}")
    } else {
        unescaped
    };
    if let Ok(parsed) = Url::parse(&candidate) {
        if let Some((_, val)) = parsed.query_pairs().find(|(k, _)| k == "uddg") {
            let target = val.trim().to_string();
            if target.starts_with("http://") || target.starts_with("https://") {
                return target;
            }
        }
    }
    candidate
}

fn strip_inline_tags(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for ch in fragment.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    for quote in ['"', '\''] {
        let needle = format!("{attr}={quote}");
        if let Some(pos) = lower.find(&needle) {
            let val_start = pos + needle.len();
            if let Some(val_end) = tag[val_start..].find(quote) {
                return Some(&tag[val_start..val_start + val_end]);
            }
        }
    }
    None
}

pub fn parse_ddg_html_results(html: &str, limit: usize) -> Vec<Value> {
    let mut results = Vec::new();
    let mut cursor = 0usize;

    while results.len() < limit && cursor < html.len() {
        let Some(rel_anchor) = html[cursor..].find("<a ") else {
            break;
        };
        let a_start = cursor + rel_anchor;
        let Some(rel_gt) = html[a_start..].find('>') else {
            break;
        };
        let open_tag = &html[a_start..a_start + rel_gt + 1];
        let after_tag = a_start + rel_gt + 1;
        cursor = after_tag;

        let cls = extract_attr(open_tag, "class").unwrap_or("");
        if !cls.split_whitespace().any(|c| c == "result__a") {
            continue;
        }
        let Some(raw_href) = extract_attr(open_tag, "href") else {
            continue;
        };
        let Some(rel_close) = html[after_tag..].find("</a>") else {
            continue;
        };
        let title = strip_inline_tags(&html[after_tag..after_tag + rel_close]);
        cursor = after_tag + rel_close + 4;

        let target_url = resolve_ddg_href(raw_href);
        if title.is_empty() || (!target_url.starts_with("http://") && !target_url.starts_with("https://")) {
            continue;
        }

        // Look ahead within next ~2.5 KB before the following result block for `result__snippet`
        let lookahead_end = (cursor + 2500).min(html.len());
        let mut snippet = String::new();
        let next_result = html[cursor..lookahead_end]
            .find("class=\"result__a\"")
            .map(|p| cursor + p)
            .unwrap_or(lookahead_end);
        let slice = &html[cursor..next_result];
        if let Some(snip_pos) = slice.find("result__snippet") {
            if let Some(gt) = slice[snip_pos..].find('>') {
                let s_start = snip_pos + gt + 1;
                let s_end = slice[s_start..]
                    .find("</a>")
                    .or_else(|| slice[s_start..].find("</div>"))
                    .or_else(|| slice[s_start..].find("</span>"))
                    .unwrap_or(slice.len().saturating_sub(s_start));
                snippet = strip_inline_tags(&slice[s_start..s_start + s_end]);
            }
        }

        results.push(json!({
            "title": title,
            "url": target_url,
            "snippet": snippet,
        }));
    }

    results
}

pub fn parse_ddg_lite_results(html: &str, limit: usize) -> Vec<Value> {
    let mut results = Vec::new();
    let mut cursor = 0usize;
    while results.len() < limit && cursor < html.len() {
        let Some(rel_anchor) = html[cursor..].find("<a ") else {
            break;
        };
        let a_start = cursor + rel_anchor;
        let Some(rel_gt) = html[a_start..].find('>') else {
            break;
        };
        let open_tag = &html[a_start..a_start + rel_gt + 1];
        let after_tag = a_start + rel_gt + 1;
        cursor = after_tag;

        let cls = extract_attr(open_tag, "class").unwrap_or("");
        if !cls.split_whitespace().any(|c| c == "result-link") {
            continue;
        }
        let Some(raw_href) = extract_attr(open_tag, "href") else {
            continue;
        };
        let Some(rel_close) = html[after_tag..].find("</a>") else {
            continue;
        };
        let title = strip_inline_tags(&html[after_tag..after_tag + rel_close]);
        cursor = after_tag + rel_close + 4;

        let target_url = resolve_ddg_href(raw_href);
        if title.is_empty() || (!target_url.starts_with("http://") && !target_url.starts_with("https://")) {
            continue;
        }

        let lookahead_end = (cursor + 1800).min(html.len());
        let slice = &html[cursor..lookahead_end];
        let mut snippet = String::new();
        if let Some(sp) = slice.find("result-snippet") {
            if let Some(gt) = slice[sp..].find('>') {
                let s_start = sp + gt + 1;
                if let Some(end) = slice[s_start..].find("</td>") {
                    snippet = strip_inline_tags(&slice[s_start..s_start + end]);
                }
            }
        }
        results.push(json!({
            "title": title,
            "url": target_url,
            "snippet": snippet,
        }));
    }
    results
}

pub async fn execute_web_search(args: &Value) -> (bool, String, Value) {
    let raw_query = args["query"].as_str().unwrap_or("").trim();
    if raw_query.is_empty() {
        return (
            false,
            "ต้องระบุคำค้นหา (query)".into(),
            json!({ "ok": false, "error": "missing_query" }),
        );
    }
    let limit = args["limit"].as_u64().unwrap_or(5).clamp(1, 8) as usize;
    let site = args["site"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let effective_query = match site {
        Some(s) if !raw_query.to_ascii_lowercase().contains("site:") => format!("site:{s} {raw_query}"),
        _ => raw_query.to_string(),
    };

    let client = match web_http_client() {
        Ok(c) => c,
        Err(e) => return (false, e.clone(), json!({ "ok": false, "error": e })),
    };

    let mut source = "duckduckgo_html";
    let mut results: Vec<Value> = Vec::new();
    let mut last_err = String::new();

    // 1. DuckDuckGo HTML endpoint
    match client
        .post("https://html.duckduckgo.com/html/")
        .form(&[("q", effective_query.as_str()), ("kl", "wt-wt")])
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(bytes) = read_limited_body(resp, MAX_DOWNLOAD_BYTES).await {
                let html = String::from_utf8_lossy(&bytes);
                results = parse_ddg_html_results(&html, limit);
            }
        }
        Ok(resp) => {
            last_err = format!("ddg_html HTTP {}", resp.status().as_u16());
        }
        Err(e) => {
            last_err = format!("ddg_html error: {e}");
        }
    }

    // 2. Fallback to DuckDuckGo Lite if HTML returned empty or got throttled (e.g. 202/403)
    if results.is_empty() {
        source = "duckduckgo_lite";
        match client
            .post("https://lite.duckduckgo.com/lite/")
            .form(&[("q", effective_query.as_str()), ("kl", "wt-wt")])
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = read_limited_body(resp, MAX_DOWNLOAD_BYTES).await {
                    let html = String::from_utf8_lossy(&bytes);
                    results = parse_ddg_lite_results(&html, limit);
                }
            }
            Ok(resp) => {
                last_err = format!("{last_err}; ddg_lite HTTP {}", resp.status().as_u16());
            }
            Err(e) => {
                last_err = format!("{last_err}; ddg_lite error: {e}");
            }
        }
    }

    if results.is_empty() {
        let msg = if last_err.is_empty() {
            format!("ไม่พบผลลัพธ์บนเว็บสำหรับ \"{effective_query}\"")
        } else {
            format!("ค้นหาเว็บไม่สำเร็จหรือยังไม่มีผลลัพธ์ ({last_err})")
        };
        return (
            true,
            msg,
            json!({
                "ok": true,
                "query": effective_query,
                "source": source,
                "count": 0,
                "results": [],
                "note": if last_err.is_empty() { Value::Null } else { json!(last_err) },
            }),
        );
    }

    let summary = format!("พบ {} ผลลัพธ์บนเว็บสำหรับ \"{}\"", results.len(), raw_query);
    (
        true,
        summary,
        json!({
            "ok": true,
            "query": effective_query,
            "source": source,
            "count": results.len(),
            "results": results,
        }),
    )
}

pub async fn execute_fetch_webpage(args: &Value) -> (bool, String, Value) {
    let raw_url = args["url"].as_str().unwrap_or("").trim();
    if raw_url.is_empty() {
        return (
            false,
            "ต้องระบุ url ที่ต้องการอ่าน".into(),
            json!({ "ok": false, "error": "missing_url" }),
        );
    }
    let max_chars = args["max_chars"].as_u64().unwrap_or(10_000).clamp(500, 20_000) as usize;

    let client = match web_http_client() {
        Ok(c) => c,
        Err(e) => return (false, e.clone(), json!({ "ok": false, "error": e })),
    };

    let (final_url, status, content_type, raw_body) =
        match fetch_url_text_with_safe_redirects(&client, raw_url, MAX_DOWNLOAD_BYTES).await {
            Ok(res) => res,
            Err(e) => {
                return (
                    false,
                    format!("ดึงหน้าเว็บไม่สำเร็จ: {e}"),
                    json!({ "ok": false, "url": raw_url, "error": e }),
                )
            }
        };

    if !status.is_success() {
        return (
            false,
            format!("เว็บตอบกลับ HTTP {}", status.as_u16()),
            json!({
                "ok": false,
                "url": final_url.as_str(),
                "status": status.as_u16(),
                "error": format!("http_{}", status.as_u16()),
            }),
        );
    }

    let is_html = content_type.is_empty()
        || content_type.to_ascii_lowercase().contains("html")
        || raw_body.trim_start().starts_with('<');

    let title = if is_html {
        extract_html_title(&raw_body)
    } else {
        None
    };
    let clean = if is_html {
        html_to_clean_text(&raw_body)
    } else {
        raw_body.trim().to_string()
    };

    let total_chars = clean.chars().count();
    let truncated = total_chars > max_chars;
    let content: String = if truncated {
        clean.chars().take(max_chars).collect()
    } else {
        clean
    };

    let summary = match title.as_deref() {
        Some(t) => format!("อ่านหน้า \"{t}\" ({total_chars} ตัวอักษร)"),
        None => format!("อ่านหน้าเว็บสำเร็จ ({total_chars} ตัวอักษร)"),
    };
    (
        true,
        summary,
        json!({
            "ok": true,
            "url": final_url.as_str(),
            "status": status.as_u16(),
            "title": title,
            "content_type": content_type,
            "total_chars": total_chars,
            "truncated": truncated,
            "content": content,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_blocks_localhost_and_private_ips() {
        assert!(validate_public_url_syntax("http://127.0.0.1:8080/api").is_err());
        assert!(validate_public_url_syntax("http://localhost:3000").is_err());
        assert!(validate_public_url_syntax("http://192.168.1.1/").is_err());
        assert!(validate_public_url_syntax("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_public_url_syntax("http://[::1]:18840/").is_err());
        assert!(validate_public_url_syntax("file:///etc/passwd").is_err());
        assert!(validate_public_url_syntax("https://create.roblox.com/docs").is_ok());
    }

    #[test]
    fn decode_ddg_redirect_and_html_entities() {
        let u = resolve_ddg_href("//duckduckgo.com/l/?uddg=https%3A%2F%2Fcreate.roblox.com%2Fdocs%3Fa%3D1&amp;rut=xyz");
        assert_eq!(u, "https://create.roblox.com/docs?a=1");
        assert_eq!(decode_html_entities("A &amp; B &lt;tag&gt; &#39;hi&#39;"), "A & B <tag> 'hi'");
    }

    #[test]
    fn parse_ddg_html_extracts_title_url_and_snippet() {
        let sample = r##"
        <div class="result">
          <h2 class="result__title">
            <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fcreate.roblox.com%2Fdocs%2Freference%2Fengine%2Fclasses%2FWorkspace">Workspace | Roblox Docs</a>
          </h2>
          <a class="result__snippet" href="#">Houses &amp; renders 3D objects in the game world.</a>
        </div>"##;
        let items = parse_ddg_html_results(sample, 5);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], "Workspace | Roblox Docs");
        assert_eq!(
            items[0]["url"],
            "https://create.roblox.com/docs/reference/engine/classes/Workspace"
        );
        assert_eq!(
            items[0]["snippet"],
            "Houses & renders 3D objects in the game world."
        );
    }

    #[test]
    fn html_to_clean_text_strips_scripts_and_keeps_content() {
        let html = "<html><head><title>Test &amp; Doc</title><style>.x{}</style></head><body><script>alert(1)</script><h1>Hello</h1><p>Line &lt;1&gt;</p></body></html>";
        assert_eq!(extract_html_title(html).as_deref(), Some("Test & Doc"));
        let txt = html_to_clean_text(html);
        assert!(!txt.contains("alert(1)"));
        assert!(!txt.contains(".x{}"));
        assert!(txt.contains("Hello"));
        assert!(txt.contains("Line <1>"));
    }
}
