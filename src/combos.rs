use crate::models::{ComboEntry, ComboRecord};
use crate::state::AppState;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone)]
pub struct ResolvedRouteTarget {
    pub combo_name: Option<String>,
    pub provider_id: String,
    pub model: String,
}

/// Resolve a model specifier (e.g. `combo/coding-free`, `provider_id/model`, or plain model name)
/// into an ordered list of `(provider_id, model)` execution targets for multi-provider fallback.
pub fn resolve_route_targets(
    state: &AppState,
    raw_model: &str,
    hint_provider_id: Option<&str>,
) -> Vec<ResolvedRouteTarget> {
    let trimmed = raw_model.trim();

    // 1. Check Combo match first (`combo/<name>` or direct combo name)
    if let Ok(Some(combo)) = state.store.find_combo(trimmed) {
        if combo.enabled && !combo.entries.is_empty() {
            return expand_combo_targets(state, &combo);
        }
    }

    // 2. If explicit `hint_provider_id` is supplied and it's not a combo
    if let Some(pid) = hint_provider_id.map(str::trim).filter(|s| !s.is_empty()) {
        if pid != "combo" {
            return vec![ResolvedRouteTarget {
                combo_name: None,
                provider_id: pid.to_string(),
                model: trimmed.to_string(),
            }];
        }
    }

    // 3. `provider_id/model` prefix notation (e.g. `openrouter_oauth/qwen/qwen3-coder:free`, `cli_claude/sonnet`)
    if let Some((prefix, rest)) = trimmed.split_once('/') {
        let p_low = prefix.trim();
        let rest_m = rest.trim();
        if p_low == "opencode" || crate::cli_agents::is_cli_agent_provider(p_low) {
            return vec![ResolvedRouteTarget {
                combo_name: None,
                provider_id: p_low.to_string(),
                model: rest_m.to_string(),
            }];
        }
        if let Ok(Some(prov)) = state.store.get_provider(p_low) {
            return vec![ResolvedRouteTarget {
                combo_name: None,
                provider_id: prov.id,
                model: rest_m.to_string(),
            }];
        }
    }

    // 4. Match exact model inside enabled providers
    if let Ok(providers) = state.store.list_providers() {
        for prov in &providers {
            if !prov.enabled {
                continue;
            }
            if prov.default_model == trimmed || prov.models.iter().any(|m| m == trimmed) {
                return vec![ResolvedRouteTarget {
                    combo_name: None,
                    provider_id: prov.id.clone(),
                    model: trimmed.to_string(),
                }];
            }
        }
    }

    // 5. Match OpenCode cache (e.g. `opencode/big-pickle`)
    {
        let oc_models = state.opencode_models_cache.lock().expect("oc cache");
        if oc_models.iter().any(|m| m == trimmed) {
            return vec![ResolvedRouteTarget {
                combo_name: None,
                provider_id: "opencode".into(),
                model: trimmed.to_string(),
            }];
        }
    }

    // 6. Heuristic match for Official CLI short models (sonnet/opus/haiku, gpt-5.3-codex, gemini-2.5-pro)
    let low = trimmed.to_ascii_lowercase();
    if matches!(low.as_str(), "sonnet" | "opus" | "haiku") || low.starts_with("claude-") {
        if let Ok(providers) = state.store.list_providers() {
            if let Some(p) = providers.iter().find(|p| p.enabled && p.kind == "anthropic") {
                return vec![ResolvedRouteTarget {
                    combo_name: None,
                    provider_id: p.id.clone(),
                    model: trimmed.to_string(),
                }];
            }
        }
        return vec![ResolvedRouteTarget {
            combo_name: None,
            provider_id: "cli_claude".into(),
            model: trimmed.to_string(),
        }];
    }
    if low.contains("codex") {
        return vec![ResolvedRouteTarget {
            combo_name: None,
            provider_id: "cli_codex".into(),
            model: trimmed.to_string(),
        }];
    }

    // 7. Fallback to first enabled provider
    if let Ok(providers) = state.store.list_providers() {
        if let Some(p) = providers.into_iter().find(|p| p.enabled) {
            return vec![ResolvedRouteTarget {
                combo_name: None,
                provider_id: p.id,
                model: trimmed.to_string(),
            }];
        }
    }

    vec![ResolvedRouteTarget {
        combo_name: None,
        provider_id: "opencode".into(),
        model: trimmed.to_string(),
    }]
}

pub fn expand_combo_targets(state: &AppState, combo: &ComboRecord) -> Vec<ResolvedRouteTarget> {
    let mut active: Vec<ComboEntry> = combo
        .entries
        .iter()
        .filter(|e| e.enabled && !e.provider_id.trim().is_empty())
        .cloned()
        .collect();
    if active.is_empty() {
        return Vec::new();
    }
    if combo.strategy.eq_ignore_ascii_case("round_robin") && active.len() > 1 {
        let idx = state.account_rr_cursor.fetch_add(1, Ordering::Relaxed) % active.len();
        active.rotate_left(idx);
    }
    active
        .into_iter()
        .map(|e| ResolvedRouteTarget {
            combo_name: Some(combo.name.clone()),
            provider_id: e.provider_id,
            model: e.model,
        })
        .collect()
}
