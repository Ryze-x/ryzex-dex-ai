use serde_json::{json, Value};

/// Centralized Rust catalog for Provider Presets & Skill Templates (keeps UI thin in TSX).
pub fn catalog_json() -> Value {
    json!({
        "provider_presets": [
            {
                "id": "gemini",
                "name": "Google Gemini",
                "kind": "openai_compat",
                "base_url": "https://generativelanguage.googleapis.com/v1beta/openai",
                "default_model": "gemini-2.5-flash",
                "subtitle": "OpenAI-compat · Gemini"
            },
            {
                "id": "openai",
                "name": "OpenAI",
                "kind": "openai_compat",
                "base_url": "https://api.openai.com/v1",
                "default_model": "gpt-4.1-mini",
                "subtitle": "GPT · API Key"
            },
            {
                "id": "claude",
                "name": "Anthropic Claude",
                "kind": "anthropic",
                "base_url": "https://api.anthropic.com",
                "default_model": "claude-sonnet-4-5",
                "subtitle": "Claude Messages API"
            },
            {
                "id": "openrouter",
                "name": "OpenRouter",
                "kind": "openai_compat",
                "base_url": "https://openrouter.ai/api/v1",
                "default_model": "qwen/qwen3-coder:free",
                "subtitle": "รวมหลายค่าย · API Key"
            },
            {
                "id": "deepseek",
                "name": "DeepSeek",
                "kind": "openai_compat",
                "base_url": "https://api.deepseek.com/v1",
                "default_model": "deepseek-chat",
                "subtitle": "DeepSeek API"
            },
            {
                "id": "groq",
                "name": "Groq",
                "kind": "openai_compat",
                "base_url": "https://api.groq.com/openai/v1",
                "default_model": "llama-3.3-70b-versatile",
                "subtitle": "Fast LPU · API Key"
            },
            {
                "id": "nvidia",
                "name": "NVIDIA NIM",
                "kind": "openai_compat",
                "base_url": "https://integrate.api.nvidia.com/v1",
                "default_model": "meta/llama-3.3-70b-instruct",
                "subtitle": "NVIDIA API"
            },
            {
                "id": "ollama",
                "name": "Ollama (Local)",
                "kind": "ollama",
                "base_url": "http://127.0.0.1:11434",
                "default_model": "qwen2.5-coder:7b",
                "subtitle": "โลคอล · ไม่ต้องใช้ Key"
            },
            {
                "id": "lmstudio",
                "name": "LM Studio (Local)",
                "kind": "openai_compat",
                "base_url": "http://127.0.0.1:1234/v1",
                "default_model": "local-model",
                "subtitle": "โลคอล · OpenAI-compat"
            },
            {
                "id": "custom",
                "name": "Custom Provider",
                "kind": "openai_compat",
                "base_url": "https://your-api.example.com/v1",
                "default_model": "",
                "subtitle": "กำหนด Endpoint เอง (เช่น linkzy.ink/api/v1)"
            }
        ],
        "skill_templates": [
            {
                "id": "luau-clean",
                "name": "Roblox Luau Clean Architecture",
                "description": "Use when writing or refactoring Roblox Luau scripts for clean structure, modern task APIs, and safe error handling.",
                "always_active": false,
                "content": "# Roblox Luau Clean Architecture\n- Use `task.wait`, `task.spawn`, `task.delay`, and `task.defer` instead of legacy `wait` / `spawn`.\n- Cache services at top of file via `game:GetService(...)`.\n- Guard optional instances with `FindFirstChild` / `WaitForChild` with timeout and wrap fallible calls in `pcall`.\n- Provide a clean cleanup/disconnect function for all `RBXScriptConnection` listeners and created UI/instances.\n- Keep configuration knobs in a single top `local Config = { ... }` table."
            },
            {
                "id": "hud-ui",
                "name": "Roblox ScreenGui & Modern HUD",
                "description": "Use when building or styling in-game Roblox ScreenGui panels, HUDs, status monitors, or draggable windows.",
                "always_active": false,
                "content": "# Roblox ScreenGui & Modern HUD\n- Mount UI safely in `Players.LocalPlayer:WaitForChild(\"PlayerGui\")` with `ResetOnSpawn = false` and clean up any previous instance with the same Name.\n- Use `UICorner`, `UIStroke`, `UIPadding`, and `UIListLayout` for crisp dark-theme layout with clear typography (`Enum.Font.GothamMedium` / `Code`).\n- Keep updates throttled (`0.1s–0.25s`) or event-driven instead of heavy per-frame work.\n- Include a toggle hotkey or minimize button and a clean Close button that disconnects all loops."
            },
            {
                "id": "map-analyzer",
                "name": "DataModel & Map Deep Analyzer",
                "description": "Use when analyzing Roblox map layout, zones, plots, remotes, interactive prompts, or player state.",
                "always_active": false,
                "content": "# DataModel & Map Deep Analyzer\n1. Call `get_session_info` first to check `bridge_live`.\n2. Prefer built-in zero-error live tools: `inspect_live_path`, `inspect_live_player`, and `list_live_remotes` before writing custom `run_luau_probe`.\n3. Cross-check coordinates (`Position`), `ProximityPrompt` texts, `Attributes`, and `RemoteEvent` paths.\n4. Present findings grouped by Zone / Interactive Points / Remotes / Player State with exact instance paths."
            }
        ],
        "cli_account_targets": [
            { "id": "cli_claude", "label": "Claude Code (Pro/Max)" },
            { "id": "cli_codex", "label": "OpenAI Codex (Plus/Pro)" },
            { "id": "cli_gemini", "label": "Gemini CLI (Google)" },
            { "id": "opencode", "label": "OpenCode CLI" }
        ]
    })
}

/// Parse `SKILL.md` YAML frontmatter on the Rust backend.
pub fn parse_skill_markdown(raw: &str, fallback_name: &str) -> (String, String, String) {
    let fallback = fallback_name
        .trim()
        .strip_suffix(".md")
        .or_else(|| fallback_name.trim().strip_suffix(".txt"))
        .or_else(|| fallback_name.trim().strip_suffix(".prompt"))
        .unwrap_or(fallback_name.trim())
        .to_string();

    let norm = raw.replace("\r\n", "\n");
    let trimmed = norm.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---\n") {
        if let Some((fm, body)) = rest.split_once("\n---") {
            let mut name = fallback.clone();
            let mut desc = String::new();
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches(|c| c == '"' || c == '\'').trim();
                    if key == "name" && !val.is_empty() {
                        name = val.to_string();
                    } else if key == "description" && !val.is_empty() {
                        desc = val.to_string();
                    }
                }
            }
            let body_clean = body.trim().to_string();
            return (
                name,
                desc,
                if body_clean.is_empty() { norm.trim().to_string() } else { body_clean },
            );
        }
    }
    (fallback, String::new(), norm.trim().to_string())
}
