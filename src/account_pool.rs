use crate::models::{AiAccountPublic, AiAccountRecord};
use crate::store::AppStore;
use crate::vault;
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const BACKOFF_BASE_MS: u64 = 1_000;
const BACKOFF_MAX_MS: u64 = 240_000; // 4 minutes (mirrors 9Router accountFallback.js)
const BACKOFF_MAX_LEVEL: u32 = 8;
const AUTH_ERROR_COOLDOWN_MS: u64 = 600_000; // 10 minutes
const TRANSIENT_COOLDOWN_MS: u64 = 15_000;

#[derive(Debug, Clone)]
pub struct FallbackDecision {
    pub should_fallback: bool,
    pub cooldown_ms: u64,
    pub new_backoff_level: Option<u32>,
    pub model_scoped: bool,
    #[allow(dead_code)]
    pub request_scoped: bool,
}

/// Exponential backoff matching 9Router: 1s, 2s, 4s, 8s, ... capped at 4 minutes.
pub fn quota_cooldown_ms(backoff_level: u32) -> u64 {
    let shift = backoff_level.saturating_sub(1).min(10);
    BACKOFF_BASE_MS
        .saturating_mul(1u64 << shift)
        .min(BACKOFF_MAX_MS)
}

/// Extract HTTP status code from upstream provider error strings like `HTTP 429 ...` or `status 401`.
pub fn extract_http_status(err_text: &str) -> Option<u16> {
    let lower = err_text.to_ascii_lowercase();
    for marker in ["http ", "status ", "status: ", "code "] {
        if let Some(pos) = lower.find(marker) {
            let rest = &lower[pos + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 3 {
                if let Ok(code) = digits.parse::<u16>() {
                    if (400..=599).contains(&code) {
                        return Some(code);
                    }
                }
            }
        }
    }
    None
}

/// Classify an upstream failure to decide whether to rotate to the next account.
/// Mirrors 9Router's `checkFallbackError`: request-scoped 400s never lock a healthy account.
pub fn classify_fallback_error(
    status_opt: Option<u16>,
    err_text: &str,
    backoff_level: u32,
) -> FallbackDecision {
    let status = status_opt.or_else(|| extract_http_status(err_text));
    let lower = err_text.to_ascii_lowercase();

    // 1. Rate-limit / quota / capacity text rules (win even over status codes)
    let is_rate_or_quota = [
        "rate limit",
        "rate_limit",
        "too many requests",
        "quota",
        "usage limit",
        "at capacity",
        "overloaded",
        "resource_exhausted",
        "try again later",
        "limit reached",
    ]
    .iter()
    .any(|kw| lower.contains(kw));

    if status == Some(429) || is_rate_or_quota {
        let next_lvl = (backoff_level + 1).min(BACKOFF_MAX_LEVEL);
        let model_scoped = lower.contains("model")
            && (lower.contains("capacity") || lower.contains("quota") || lower.contains("limit"));
        return FallbackDecision {
            should_fallback: true,
            cooldown_ms: quota_cooldown_ms(next_lvl),
            new_backoff_level: Some(next_lvl),
            model_scoped,
            request_scoped: false,
        };
    }

    // 2. Credential / billing / permission failures
    let is_auth_or_billing = [
        "invalid_api_key",
        "invalid api key",
        "incorrect api key",
        "unauthorized",
        "authentication_error",
        "insufficient_quota",
        "insufficient credits",
        "billing",
        "not logged in",
        "please login",
        "expired token",
    ]
    .iter()
    .any(|kw| lower.contains(kw));

    if matches!(status, Some(401) | Some(402) | Some(403)) || is_auth_or_billing {
        return FallbackDecision {
            should_fallback: true,
            cooldown_ms: AUTH_ERROR_COOLDOWN_MS,
            new_backoff_level: Some((backoff_level + 1).min(BACKOFF_MAX_LEVEL)),
            model_scoped: false,
            request_scoped: false,
        };
    }

    // 3. Request-scoped client errors (400/413/422) -> do NOT lock a healthy credential!
    if let Some(code) = status {
        if (400..500).contains(&code) && !matches!(code, 401 | 402 | 403 | 404 | 429) {
            return FallbackDecision {
                should_fallback: false,
                cooldown_ms: 0,
                new_backoff_level: None,
                model_scoped: false,
                request_scoped: true,
            };
        }
    }

    // 4. Server / transient network errors (5xx / timeout / connection reset)
    if matches!(status, Some(500..=599))
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("connection")
        || lower.contains("upstream")
    {
        return FallbackDecision {
            should_fallback: true,
            cooldown_ms: TRANSIENT_COOLDOWN_MS,
            new_backoff_level: None,
            model_scoped: false,
            request_scoped: false,
        };
    }

    FallbackDecision {
        should_fallback: false,
        cooldown_ms: 0,
        new_backoff_level: None,
        model_scoped: false,
        request_scoped: true,
    }
}

pub fn remaining_cooldown_secs(until_iso: Option<&str>) -> i64 {
    let Some(iso) = until_iso else {
        return 0;
    };
    let Ok(dt) = DateTime::parse_from_rfc3339(iso) else {
        return 0;
    };
    let diff = dt.with_timezone(&Utc).signed_duration_since(Utc::now());
    diff.num_seconds().max(0)
}

pub fn is_account_available_for_model(acc: &AiAccountRecord, model: &str) -> bool {
    if !acc.enabled {
        return false;
    }
    if remaining_cooldown_secs(acc.rate_limited_until.as_deref()) > 0 {
        return false;
    }
    let m = model.trim();
    if !m.is_empty() {
        if let Some(lock_until) = acc.model_locks.get(m) {
            if remaining_cooldown_secs(Some(lock_until.as_str())) > 0 {
                return false;
            }
        }
    }
    true
}

/// Select ordered candidate accounts for `(provider_id, model)` using either
/// `priority` (fill lowest priority number first) or `round_robin` rotation.
pub fn select_candidate_accounts(
    store: &AppStore,
    provider_id: &str,
    model: &str,
    strategy: &str,
    rr_counter: &AtomicUsize,
) -> (Vec<AiAccountRecord>, Option<String>) {
    let all = store
        .list_accounts_for_provider(provider_id)
        .unwrap_or_default();
    if all.is_empty() {
        return (Vec::new(), None);
    }

    let mut available: Vec<AiAccountRecord> = all
        .iter()
        .filter(|a| is_account_available_for_model(a, model))
        .cloned()
        .collect();

    if available.is_empty() {
        // Compute earliest unlock hint
        let mut min_secs: Option<(i64, String)> = None;
        for a in &all {
            if !a.enabled {
                continue;
            }
            let s1 = remaining_cooldown_secs(a.rate_limited_until.as_deref());
            let s2 = a
                .model_locks
                .get(model.trim())
                .map(|u| remaining_cooldown_secs(Some(u.as_str())))
                .unwrap_or(0);
            let wait = s1.max(s2);
            if wait > 0 {
                if min_secs.as_ref().map(|(cur, _)| wait < *cur).unwrap_or(true) {
                    min_secs = Some((wait, a.label.clone()));
                }
            }
        }
        let hint = min_secs.map(|(secs, lbl)| {
            if secs >= 60 {
                format!(
                    "ทุกบัญชีของ {provider_id} ติด cooldown ชั่วคราว — บัญชี '{lbl}' จะพร้อมอีกครั้งใน {}m {}s",
                    secs / 60,
                    secs % 60
                )
            } else {
                format!(
                    "ทุกบัญชีของ {provider_id} ติด cooldown ชั่วคราว — บัญชี '{lbl}' จะพร้อมอีกครั้งใน {secs}s"
                )
            }
        });
        return (Vec::new(), hint);
    }

    if strategy.eq_ignore_ascii_case("round_robin") && available.len() > 1 {
        let idx = rr_counter.fetch_add(1, Ordering::Relaxed) % available.len();
        available.rotate_left(idx);
    }

    (available, None)
}

/// Check if an isolated CLI profile directory appears to hold saved auth credentials.
pub fn check_profile_logged_in(provider_id: &str, profile_dir: &str) -> bool {
    let trimmed = profile_dir.trim();
    if trimmed.is_empty() {
        return false;
    }
    let dir = Path::new(trimmed);
    if !dir.is_dir() {
        return false;
    }
    match provider_id {
        "cli_claude" => {
            dir.join(".credentials.json").is_file()
                || dir.join("credentials.json").is_file()
                || dir.join(".claude.json").is_file()
        }
        "cli_codex" => dir.join("auth.json").is_file() || dir.join("config.toml").is_file(),
        "cli_gemini" => {
            dir.join("oauth_creds.json").is_file()
                || dir.join(".gemini").join("oauth_creds.json").is_file()
                || dir.join("settings.json").is_file()
        }
        "opencode" => {
            dir.join("data").join("opencode").join("auth.json").is_file()
                || dir.join("config").join("opencode").is_dir()
        }
        _ => false,
    }
}

pub fn ensure_cli_profile_dir(data_dir: &Path, account_id: &str) -> PathBuf {
    let dir = data_dir.join("cli_profiles").join(account_id);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Convert internal DB record into a safe public DTO (never leaks decrypted secrets).
pub fn to_public_account(acc: &AiAccountRecord) -> AiAccountPublic {
    let cooldown_secs = remaining_cooldown_secs(acc.rate_limited_until.as_deref());
    let effective_status = if !acc.enabled {
        "disabled".to_string()
    } else if cooldown_secs > 0 {
        "cooldown".to_string()
    } else if acc.status == "cooldown" {
        "active".to_string()
    } else {
        acc.status.clone()
    };

    let active_locks = acc
        .model_locks
        .iter()
        .filter(|(_, until)| remaining_cooldown_secs(Some(until.as_str())) > 0)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    AiAccountPublic {
        id: acc.id.clone(),
        provider_id: acc.provider_id.clone(),
        label: acc.label.clone(),
        auth_kind: acc.auth_kind.clone(),
        has_secret: !acc.secret_enc.trim().is_empty(),
        encrypted: vault::is_encrypted(&acc.secret_enc),
        profile_dir: acc.profile_dir.clone(),
        profile_logged_in: acc.auth_kind == "cli_profile"
            && check_profile_logged_in(&acc.provider_id, &acc.profile_dir),
        account_hint: acc.account_hint.clone(),
        priority: acc.priority,
        enabled: acc.enabled,
        status: effective_status,
        rate_limited_until: if cooldown_secs > 0 {
            acc.rate_limited_until.clone()
        } else {
            None
        },
        cooldown_remaining_secs: cooldown_secs,
        backoff_level: acc.backoff_level,
        model_locks: active_locks,
        success_count: acc.success_count,
        error_count: acc.error_count,
        last_used_at: acc.last_used_at.clone(),
        last_error: acc.last_error.clone(),
        created_at: acc.created_at.clone(),
        updated_at: acc.updated_at.clone(),
    }
}
