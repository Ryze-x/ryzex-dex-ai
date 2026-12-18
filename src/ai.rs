use crate::models::{AttachmentItem, ChatSummary, MessageRecord, ProviderConfig, SkillRecord};
use crate::state::AppState;
use crate::tools::{
    describe_tool_action, execute_tool, parse_plan_steps, tool_definitions_anthropic,
    tool_definitions_openai, PlanStep, ToolCallRequest, ToolExecutionRecord,
};
use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

const MAX_TOOL_ROUNDS: usize = 22;

#[derive(Debug, Clone)]
pub struct AgentCompletionResult {
    pub text: String,
    pub usage: Option<Value>,
    pub tool_calls: Vec<ToolExecutionRecord>,
    pub plan_steps: Vec<PlanStep>,
}

#[derive(Debug, Clone)]
pub enum AgentToolEvent {
    Status {
        phase: String,
        label: String,
    },
    PlanUpdated(Vec<PlanStep>),
    ResetStream,
    Started {
        id: String,
        name: String,
        running_label: String,
        arguments: Value,
    },
    Finished(ToolExecutionRecord),
}

pub fn strip_think_blocks(raw: &str) -> String {
    let mut out = raw.to_string();
    for (open_tag, close_tag) in [
        ("<think>", "</think>"),
        ("<thinking>", "</thinking>"),
        ("<thought>", "</thought>"),
        ("<reasoning>", "</reasoning>"),
    ] {
        loop {
            let lower = out.to_ascii_lowercase();
            if let Some(start) = lower.find(open_tag) {
                if let Some(rel_end) = lower[start + open_tag.len()..].find(close_tag) {
                    let end = start + open_tag.len() + rel_end + close_tag.len();
                    out.replace_range(start..end, "");
                } else {
                    out.truncate(start);
                    break;
                }
            } else if let Some(orphan_close) = lower.find(close_tag) {
                // Some OpenAI-compat proxies omit the opening <think> tag and only emit </think>
                out.drain(..orphan_close + close_tag.len());
            } else {
                break;
            }
        }
    }
    out.trim().to_string()
}

fn has_thai(s: &str) -> bool {
    s.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
}

fn contains_user_facing_signal(s: &str, user_has_thai: bool) -> bool {
    if s.contains("```") {
        return true;
    }
    if user_has_thai && has_thai(s) {
        return true;
    }
    if !user_has_thai && (s.contains("\n## ") || s.starts_with("## ") || s.starts_with("# ")) {
        return true;
    }
    false
}

pub fn looks_like_untagged_scratchpad(text: &str, user_text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Never discard an answer that already contains a fenced code block
    if trimmed.contains("```") {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();
    let last_line = lower
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();

    let trailing_tool_intent = [
        "let's test",
        "let me test",
        "let me run",
        "let me try",
        "let me check",
        "let me inspect",
        "let's check",
        "let's run",
        "let's inspect",
        "let's verify",
        "let's probe",
        "need to test",
        "i should test",
        "i will test",
        "i'll test",
        "i'll probe",
        "now let's",
        "next, let's",
    ];
    let ends_with_probe_intent = trailing_tool_intent.iter().any(|p| last_line.contains(p));
    if ends_with_probe_intent {
        return true;
    }

    let user_is_thai = has_thai(user_text);
    if user_is_thai && !has_thai(trimmed) && trimmed.len() >= 180 {
        let self_talk_markers = [
            "actually wait",
            "hmm,",
            "hmm.",
            "wait:",
            "wait —",
            "wait -",
            "let's test",
            "let me look",
            "let me run",
            "let me try",
            "let me check",
            "either way,",
            "need to test",
            "bridge is stale",
            "use existing snapshot tools",
            "source unavailable",
            "let's check how",
        ];
        let hits = self_talk_markers
            .iter()
            .filter(|m| lower.contains(**m))
            .count();
        if hits >= 2 {
            return true;
        }
    }

    false
}

fn finalization_user_prompt(user_has_thai: bool, budget_reached: bool) -> &'static str {
    match (user_has_thai, budget_reached) {
        (true, true) => "หมดรอบการเรียก tool แล้ว — ห้ามเรียก tool เพิ่มและห้ามเขียนข้อความคิดในใจหรือวางแผนเทสเป็นภาษาอังกฤษ ให้สรุปและส่งคำตอบสุดท้ายที่สมบูรณ์พร้อมโค้ด Luau ที่ใช้งานได้จริงครบทุกส่วน (ในบล็อก ```lua ... ```) เป็นภาษาไทยทันทีจากข้อมูลทั้งหมดที่ตรวจได้ข้างต้น",
        (true, false) => "ข้อความเมื่อครู่เป็นเพียงบันทึกความคิดภายใน ยังไม่ใช่คำตอบสำหรับผู้ใช้ ห้ามเขียนบันทึกความคิดหรือแผนเทสต่อ ให้ส่งคำตอบสุดท้ายที่สมบูรณ์พร้อมโค้ด Luau ที่ใช้งานได้จริงครบทุกส่วน (ในบล็อก ```lua ... ```) เป็นภาษาไทยตรงๆ ทันทีจากข้อมูลที่ตรวจได้ทั้งหมด",
        (false, true) => "Tool budget reached — no more tool calls are available. Stop all testing and internal monologue. Using all gathered data above, write ONLY the complete, final user-facing answer (including the full runnable Luau code inside ```lua ... ``` if requested).",
        (false, false) => "Your previous output was internal scratchpad reasoning rather than a finished user-facing answer. Do NOT write self-talk or plans for further tests. Write ONLY the complete, final answer directly to the user (including complete runnable code inside ```lua ... ``` if requested).",
    }
}

struct ThinkStreamFilter {
    in_think: bool,
    pending: String,
}

impl ThinkStreamFilter {
    fn new() -> Self {
        Self {
            in_think: false,
            pending: String::new(),
        }
    }

    fn push(&mut self, chunk: &str) -> String {
        self.pending.push_str(chunk);
        let mut emit = String::new();
        loop {
            let lower = self.pending.to_ascii_lowercase();
            if self.in_think {
                if let Some((pos, len)) = find_earliest_tag(&lower, &["</think>", "</thinking>"]) {
                    self.pending.drain(..pos + len);
                    self.in_think = false;
                } else {
                    // Keep tail in case closing tag splits across chunks
                    let keep = 12usize;
                    if self.pending.len() > keep {
                        let cut = floor_char_boundary(&self.pending, self.pending.len() - keep);
                        self.pending.drain(..cut);
                    }
                    break;
                }
            } else if let Some((pos, len)) = find_earliest_tag(&lower, &["<think>", "<thinking>"]) {
                emit.push_str(&self.pending[..pos]);
                self.pending.drain(..pos + len);
                self.in_think = true;
            } else {
                // Hold back partial `<` tag prefix at end of chunk
                if let Some(lt) = self.pending.rfind('<') {
                    let tail = &self.pending[lt..];
                    if tail.len() < 11
                        && ("<think>".starts_with(&tail.to_ascii_lowercase())
                            || "<thinking>".starts_with(&tail.to_ascii_lowercase()))
                    {
                        emit.push_str(&self.pending[..lt]);
                        let rem = self.pending[lt..].to_string();
                        self.pending = rem;
                        break;
                    }
                }
                emit.push_str(&self.pending);
                self.pending.clear();
                break;
            }
        }
        emit
    }

    fn finish(&mut self) -> String {
        if self.in_think {
            self.pending.clear();
            return String::new();
        }
        std::mem::take(&mut self.pending)
    }
}

fn find_earliest_tag(lower: &str, tags: &[&str]) -> Option<(usize, usize)> {
    tags.iter()
        .filter_map(|t| lower.find(t).map(|pos| (pos, t.len())))
        .min_by_key(|(pos, _)| *pos)
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

const DEFAULT_ROBLOX_SYSTEM_PROMPT: &str = "\
You are an expert Roblox Luau developer and live DataModel Inspector Agent inside Ryzex DEX AI Desktop.\n\
Respond in Thai (unless the user writes in English), keep explanations clear, structured, and accurate, and format Luau scripts inside ```lua code fences so the user can copy or run them directly.";

const ROBLOX_TOOLS_SYSTEM_GUIDE: &str = "\
Built-in Roblox DEX Tools available in this workspace:\n\
- update_plan: show and update a live visual step-by-step checklist for multi-step tasks (3-6 steps: start with step 1 'in_progress', advance 'done' -> next 'in_progress' as you work, and mark all 'done' before finishing)\n\
- get_session_info: check connection, bridge_live status, player, game, and snapshot stats\n\
- list_services / search_instances / inspect_instance / get_class_stats / find_nearby_instances: fast snapshot inspection tools\n\
- inspect_live_player: safely read live LocalPlayer state (UserId, Attributes, leaderstats, Backpack tools/values, Character position/Humanoid/equipped tools, PlayerGui) with zero script errors\n\
- inspect_live_path: safely traverse any live Roblox path (e.g. ReplicatedStorage, Workspace.Map, Workspace.Plots, StarterGui) with positions, attributes, ValueBase values, ProximityPrompt texts, and TextLabels\n\
- list_live_remotes: safely list all live RemoteEvent / RemoteFunction / BindableEvent instances in the game\n\
- inspect_live_env: safely inspect live Camera (ViewportSize, CameraType, WorldToViewportPoint/WorldToScreenPoint), GuiInset, UserInputService (MouseBehavior), Teams, players summary, UI/Rendering capabilities (Highlight+Adornee, UIStroke, UICorner, BillboardGui, ScreenGui containers gethui/CoreGui/PlayerGui, Drawing.new Square/Line/Text/Circle), and executor capabilities with ZERO script errors\n\
- trigger_rescan: request a fresh DEX snapshot scan\n\
- run_luau_probe: custom Luau probe ONLY when the dedicated live tools above cannot answer the question (NEVER use this to test Highlight, Adornee, UIStroke, BillboardGui, Drawing.new, GUI containers, Camera, or Teams — inspect_live_env ALREADY returns all of those! Pre-bound: HttpService, Players, Workspace/WS, ReplicatedStorage/RS, UserInputService/UIS, GuiService/GS, Teams, TweenService/TS, CoreGui/CG, LocalPlayer/LP, Camera, all PascalCase Roblox services auto-resolved, plus print/add/log/safeGet/safeSet/safeCall/safeNew/safeDrawing/safeDestroy; ALWAYS check `if obj then` before indexing)\n\
- list_workspace_files / read_workspace_file: inspect and read local script files inside the folder linked to this chat\n\
- write_workspace_file / edit_workspace_file / create_workspace_folder: write or edit real script files on the user's disk outside the chat (automatically prompts the user for approval unless auto-write is enabled; if the user denies, show the code directly in chat without retrying the write tool)\n\
- web_search / fetch_webpage: search the web (DuckDuckGo) and read public web pages whenever you encounter an unfamiliar Roblox game, PlaceId, executor compatibility quirk, Luau API, or error you are unsure about (always verify facts from retrieved results)\n\
Execution & Response Discipline:\n\
- ALWAYS prefer inspect_live_player, inspect_live_path, list_live_remotes, and inspect_live_env over hand-writing run_luau_probe so probes never fail with nil/property errors.\n\
- Batch related checks into 2-4 focused tool calls rather than running 10+ tiny micro-probes. Once you have the core structure, stop probing and write the complete, runnable solution.\n\
- NEVER output English chain-of-thought, scratchpad monologue, or unfinished test plans (e.g. 'Hmm...', 'Actually wait...', 'Let me run a test...') in your visible reply. Always deliver a clean, finished Thai answer with complete working code.\n\
- For any non-trivial or multi-step request, call update_plan first to outline your plan and keep it updated as you execute each step.\n\
- When useful next steps or follow-up actions exist at the end of your reply (e.g. after checking game/executor info, scanning, or explaining options), append 2-3 short clickable button lines at the very end using the exact format `[[action:ชื่อปุ่มสั้นๆ|คำสั่งที่จะส่งให้ทำต่อทันที]]` (never explain the tag syntax in prose).";

pub fn build_roblox_system_prompt(
    chat: &ChatSummary,
    snapshot: Option<&Value>,
    custom_prompt: &str,
    custom_mode: &str,
    skills: &[SkillRecord],
    pinned_skill_ids: &[String],
) -> String {
    let mut prompt = String::new();
    let custom_clean = custom_prompt.trim();

    if !custom_clean.is_empty() {
        prompt.push_str(custom_clean);
        prompt.push_str("\n\n");
        if custom_mode.trim() != "replace" {
            prompt.push_str(ROBLOX_TOOLS_SYSTEM_GUIDE);
            prompt.push_str("\n\n");
        }
    } else {
        prompt.push_str(DEFAULT_ROBLOX_SYSTEM_PROMPT);
        prompt.push_str("\n\n");
        prompt.push_str(ROBLOX_TOOLS_SYSTEM_GUIDE);
        prompt.push_str("\n\n");
    }

    let is_pinned = |s: &SkillRecord| {
        pinned_skill_ids
            .iter()
            .any(|pid| pid == &s.id || pid.eq_ignore_ascii_case(s.name.trim()))
    };
    let enabled_skills: Vec<&SkillRecord> = skills
        .iter()
        .filter(|s| s.enabled || is_pinned(s))
        .collect();
    let always_on: Vec<&SkillRecord> = enabled_skills
        .iter()
        .copied()
        .filter(|s| (s.always_active || is_pinned(s)) && !s.content.trim().is_empty())
        .collect();
    let active_root_ids: Vec<String> = always_on.iter().map(|s| s.id.clone()).collect();
    let active_linked: Vec<SkillRecord> =
        crate::store::resolve_linked_skills(&active_root_ids, skills);

    let active_all_ids: std::collections::HashSet<String> = active_root_ids
        .iter()
        .cloned()
        .chain(active_linked.iter().map(|s| s.id.clone()))
        .collect();

    let on_demand: Vec<&SkillRecord> = enabled_skills
        .iter()
        .copied()
        .filter(|s| !active_all_ids.contains(&s.id))
        .collect();

    if !always_on.is_empty() {
        prompt.push_str("# Active Skills (Always Follow)\n");
        for sk in &always_on {
            prompt.push_str(&format!("\n## Skill: {}\n", sk.name.trim()));
            if !sk.description.trim().is_empty() {
                prompt.push_str(&format!("_{}_\n", sk.description.trim()));
            }
            prompt.push_str(sk.content.trim());
            prompt.push('\n');
        }
        // Auto-inline linked reference skills (e.g., roblox-gui-ux -> instance-source-ui-spec.md)
        // within a safe character budget so split .md specs load together seamlessly
        let mut linked_budget_chars: usize = 36_000;
        let mut deferred_links: Vec<&SkillRecord> = Vec::new();
        for ref_sk in &active_linked {
            if ref_sk.content.trim().is_empty() {
                continue;
            }
            let len = ref_sk.content.chars().count();
            if len <= linked_budget_chars {
                linked_budget_chars = linked_budget_chars.saturating_sub(len);
                prompt.push_str(&format!(
                    "\n### Linked Reference Skill: {}\n",
                    ref_sk.name.trim()
                ));
                if !ref_sk.description.trim().is_empty() {
                    prompt.push_str(&format!("_{}_\n", ref_sk.description.trim()));
                }
                prompt.push_str(ref_sk.content.trim());
                prompt.push('\n');
            } else {
                deferred_links.push(ref_sk);
            }
        }
        if !deferred_links.is_empty() {
            prompt.push_str("\n### Additional Linked References (call `use_skill` by name to read full text):\n");
            for ref_sk in deferred_links {
                prompt.push_str(&format!(
                    "- {}: {}\n",
                    ref_sk.name.trim(),
                    ref_sk.description.trim()
                ));
            }
        }
        prompt.push('\n');
    }

    if !on_demand.is_empty() {
        prompt.push_str("# Available On-Demand Skills\nIf the user's task matches any skill below, call `use_skill` with its exact name BEFORE answering to load its full instructions (linked reference files load automatically with the parent skill):\n");
        for sk in on_demand {
            let desc = if sk.description.trim().is_empty() {
                "(no description)"
            } else {
                sk.description.trim()
            };
            let linked_names: Vec<String> =
                crate::store::resolve_linked_skills(&[sk.id.clone()], skills)
                    .into_iter()
                    .map(|l| l.name)
                    .collect();
            if linked_names.is_empty() {
                prompt.push_str(&format!("- {}: {}\n", sk.name.trim(), desc));
            } else {
                prompt.push_str(&format!(
                    "- {} [links -> {}]: {}\n",
                    sk.name.trim(),
                    linked_names.join(", "),
                    desc
                ));
            }
        }
        prompt.push('\n');
    }

    if let Some(ref game) = chat.game {
        prompt.push_str(&format!(
            "Connected Roblox Session:\n- Game: {} (PlaceId: {}, GameId: {}, Creator: {})\n",
            game.name, game.place_id, game.game_id, game.creator
        ));
    }
    if let Some(ref player) = chat.player {
        prompt.push_str(&format!(
            "- Player: {} (@{}, UserId: {})\n",
            player.display_name, player.username, player.user_id
        ));
    }
    if let Some(ref ws) = chat.workspace_dir {
        if !ws.trim().is_empty() {
            prompt.push_str(&format!(
                "\nLinked Local Workspace Folder:\n- Path: {}\n- Write Policy: {} (use write_workspace_file / edit_workspace_file / create_workspace_folder when the user asks to write or save scripts to files)\n",
                ws.trim(),
                chat.workspace_write_policy
            ));
        }
    } else {
        prompt.push_str("\nLocal Workspace Folder: Not linked yet (you may still call write_workspace_file if the user explicitly asks to write/save to a file — the app will prompt the user to pick a folder and approve).\n");
    }

    if let Some(snap) = snapshot {
        prompt.push_str("\nLive Roblox DataModel Snapshot (brief preview — use tools for full search/inspection):\n");
        let summary = summarize_snapshot_for_llm(snap, 140);
        prompt.push_str(&summary);
    } else {
        prompt.push_str("\nNo live DataModel snapshot has been captured yet.\n");
    }
    prompt
}

pub fn summarize_snapshot_for_llm(snapshot: &Value, max_lines: usize) -> String {
    let mut lines = Vec::new();
    let total = snapshot["stats"]["totalNodes"].as_u64().unwrap_or(0);
    let acc = snapshot["stats"]["accessibleServices"].as_u64().unwrap_or(0);
    let trunc = snapshot["stats"]["truncated"].as_bool().unwrap_or(false);
    lines.push(format!(
        "Stats: totalNodes={total}, accessibleServices={acc}, truncated={trunc}"
    ));

    if let Some(services) = snapshot["services"].as_array() {
        for svc in services {
            if lines.len() >= max_lines {
                break;
            }
            let name = svc["name"].as_str().unwrap_or("Service");
            let ok = svc["accessible"].as_bool().unwrap_or(false);
            let kids = svc["children"].as_array();
            let count = kids.map(|k| k.len()).unwrap_or(0);
            lines.push(format!("- game.{name} (accessible={ok}, topChildren={count})"));
            if let Some(children) = kids {
                for child in children {
                    collect_node_lines(child, 1, max_lines, &mut lines);
                    if lines.len() >= max_lines {
                        break;
                    }
                }
            }
        }
    }
    if lines.len() >= max_lines {
        lines.push("... (preview truncated — use search_instances / inspect_instance / run_luau_probe for full data)".into());
    }
    lines.join("\n")
}

fn collect_node_lines(node: &Value, indent: usize, max_lines: usize, out: &mut Vec<String>) {
    if out.len() >= max_lines {
        return;
    }
    let pad = "  ".repeat(indent);
    let name = node["name"].as_str().unwrap_or("?");
    let cls = node["className"].as_str().unwrap_or("Instance");
    let count = node["childCount"].as_u64().unwrap_or(0);
    let pos = node["properties"]["Position"]
        .as_object()
        .map(|p| {
            format!(
                " pos=({},{},{})",
                p.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
                p.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
                p.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0)
            )
        })
        .unwrap_or_default();
    out.push(format!("{pad}- {name} [{cls}] (children={count}){pos}"));

    if let Some(children) = node["children"].as_array() {
        for child in children {
            collect_node_lines(child, indent + 1, max_lines, out);
            if out.len() >= max_lines {
                break;
            }
        }
    }
}

pub async fn test_provider(
    client: &reqwest::Client,
    prov: &ProviderConfig,
) -> Result<(bool, String, Vec<String>)> {
    let base = prov.base_url.trim().trim_end_matches('/');
    match prov.kind.as_str() {
        "ollama" => {
            let url = format!("{base}/api/tags");
            let resp = client.get(&url).send().await.context("failed to reach Ollama")?;
            let status = resp.status();
            if !status.is_success() {
                return Ok((false, format!("HTTP {status}"), vec![]));
            }
            let body: Value = resp.json().await.unwrap_or(json!({}));
            let models = body["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok((true, format!("เชื่อมต่อสำเร็จ ({} โมเดล)", models.len()), models))
        }
        "anthropic" => {
            let url = if base.ends_with("/v1") {
                format!("{base}/models")
            } else {
                format!("{base}/v1/models")
            };
            let mut req = client.get(&url).header("anthropic-version", "2023-06-01");
            if !prov.api_key.trim().is_empty() {
                req = req.header("x-api-key", prov.api_key.trim());
            }
            let resp = req.send().await.context("failed to reach Anthropic")?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Ok((false, format!("HTTP {status}: {}", truncate_err(&text)), vec![]));
            }
            let body: Value = serde_json::from_str(&text).unwrap_or(json!({}));
            let models = extract_model_ids(&body);
            Ok((true, format!("เชื่อมต่อสำเร็จ ({} โมเดล)", models.len()), models))
        }
        _ => {
            let url = if base.ends_with("/models") {
                base.to_string()
            } else if base.ends_with("/chat/completions") {
                format!("{}/models", base.trim_end_matches("/chat/completions"))
            } else {
                format!("{base}/models")
            };
            let mut req = client.get(&url).header(reqwest::header::ACCEPT, "application/json");
            if !prov.api_key.trim().is_empty() {
                req = req.bearer_auth(prov.api_key.trim());
            }
            let resp = req.send().await.context("failed to reach provider")?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Ok((false, format!("HTTP {status}: {}", truncate_err(&text)), vec![]));
            }
            let body: Value = serde_json::from_str(&text).unwrap_or(json!({}));
            let models = extract_model_ids(&body);
            Ok((true, format!("เชื่อมต่อสำเร็จ ({} โมเดล)", models.len()), models))
        }
    }
}

fn extract_model_ids(body: &Value) -> Vec<String> {
    if let Some(arr) = body["data"].as_array() {
        return arr
            .iter()
            .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()).map(str::to_string))
            .collect();
    }
    if let Some(arr) = body["models"].as_array() {
        return arr
            .iter()
            .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()).map(str::to_string))
            .collect();
    }
    if let Some(arr) = body.as_array() {
        return arr
            .iter()
            .filter_map(|m| {
                m.as_str()
                    .or_else(|| m["id"].as_str())
                    .or_else(|| m["name"].as_str())
                    .map(str::to_string)
            })
            .collect();
    }
    Vec::new()
}

pub async fn run_agent_provider_completion<F, T>(
    state: &AppState,
    chat_id: &str,
    prov: &ProviderConfig,
    model: &str,
    system_prompt: &str,
    history: &[MessageRecord],
    cancel: CancellationToken,
    mut on_delta: F,
    mut on_tool: T,
) -> Result<AgentCompletionResult>
where
    F: FnMut(&str),
    T: FnMut(AgentToolEvent),
{
    let effective_model = if !model.trim().is_empty() {
        model.trim()
    } else if !prov.default_model.trim().is_empty() {
        prov.default_model.trim()
    } else if let Some(first) = prov.models.first() {
        first.as_str()
    } else {
        return Err(anyhow!("ยังไม่ได้เลือกโมเดลสำหรับผู้ให้บริการ {}", prov.name));
    };

    match prov.kind.as_str() {
        "anthropic" => {
            run_anthropic_agent(
                state,
                chat_id,
                prov,
                effective_model,
                system_prompt,
                history,
                cancel,
                &mut on_delta,
                &mut on_tool,
            )
            .await
        }
        "ollama" => {
            run_ollama_agent(
                state,
                chat_id,
                prov,
                effective_model,
                system_prompt,
                history,
                cancel,
                &mut on_delta,
                &mut on_tool,
            )
            .await
        }
        _ => {
            run_openai_compat_agent(
                state,
                chat_id,
                prov,
                effective_model,
                system_prompt,
                history,
                cancel,
                &mut on_delta,
                &mut on_tool,
            )
            .await
        }
    }
}

fn format_user_text_with_attachments(content: &str, attachments: &[AttachmentItem]) -> String {
    let mut out = content.to_string();
    for att in attachments {
        if att.kind == "code" {
            if let Some(ref txt) = att.content_text {
                out.push_str(&format!(
                    "\n\n--- Attached file: {} ---\n{}\n--- End file ---",
                    att.name, txt
                ));
            }
        }
    }
    out
}

fn extract_content_text(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    if let Some(arr) = val.as_array() {
        return arr
            .iter()
            .filter_map(|part| {
                part["text"]
                    .as_str()
                    .or_else(|| part["content"].as_str())
                    .or_else(|| part.as_str())
            })
            .collect::<Vec<_>>()
            .join("");
    }
    String::new()
}

fn parse_tool_args(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| json!({ "raw": trimmed }))
}

struct OpenAiTurnOutput {
    text: String,
    tool_calls: Vec<ToolCallRequest>,
    raw_tool_calls: Vec<Value>,
    usage: Option<Value>,
}

enum TurnStreamEvent<'a> {
    Delta(&'a str),
    Retry { label: String, reset: bool },
}

enum TurnAttemptError {
    Cancelled,
    StreamFailedBeforeOutput(anyhow::Error),
    Transient(anyhow::Error),
    ToolsRejected(anyhow::Error),
    Fatal(anyhow::Error),
}

pub fn is_transient_provider_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    let patterns = [
        "upstream",
        "could not complete",
        "complete this stream",
        "stream read error",
        "unexpected eof",
        "overloaded",
        "rate limit",
        "too many requests",
        "timeout",
        "timed out",
        "temporarily unavailable",
        "service unavailable",
        "bad gateway",
        "gateway timeout",
        "internal server error",
        "try again",
        "connection reset",
        "connection closed",
        "broken pipe",
        "server error",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

fn compact_old_tool_messages(messages: &mut [Value]) {
    let tool_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| (m["role"].as_str() == Some("tool")).then_some(i))
        .collect();
    if tool_indices.len() <= 4 {
        return;
    }
    let cutoff = tool_indices.len() - 4;
    for &idx in &tool_indices[..cutoff] {
        let is_skill_doc = messages[idx]["name"].as_str() == Some("use_skill");
        let max_keep = if is_skill_doc { 8000 } else { 2200 };
        if let Some(content) = messages[idx]["content"].as_str() {
            let char_count = content.chars().count();
            if char_count > max_keep {
                let head_n = if is_skill_doc { 6200 } else { 1500 };
                let tail_n = if is_skill_doc { 1400 } else { 450 };
                let head: String = content.chars().take(head_n).collect();
                let tail: String = content
                    .chars()
                    .skip(char_count.saturating_sub(tail_n))
                    .collect();
                messages[idx]["content"] = Value::String(format!(
                    "{head}\n... [compacted {} chars from earlier tool output] ...\n{tail}",
                    char_count.saturating_sub(head_n + tail_n)
                ));
            }
        }
    }
}

fn unique_step_id(round: usize, idx: usize) -> String {
    let raw = uuid::Uuid::new_v4().simple().to_string();
    format!("step_{round}_{idx}_{}", &raw[..8])
}

pub fn effective_history_window(history: &[MessageRecord]) -> (Option<String>, &[MessageRecord]) {
    if let Some((idx, msg)) = history.iter().enumerate().rev().find(|(_, m)| {
        m.role == "system"
            && m.usage
                .as_ref()
                .and_then(|u| u.get("compacted").and_then(|v| v.as_bool()))
                == Some(true)
            && !m.content.trim().is_empty()
    }) {
        return (Some(msg.content.trim().to_string()), &history[idx + 1..]);
    }
    (None, history)
}

fn attach_compact_context(system_prompt: &str, compact_summary: Option<&str>) -> String {
    match compact_summary {
        Some(summary) if !summary.trim().is_empty() => format!(
            "{system_prompt}\n\n# Compacted Earlier Conversation Summary\nThe earlier turns in this chat were compacted to save context window. Treat this summary as authoritative prior state:\n\n{}",
            summary.trim()
        ),
        _ => system_prompt.to_string(),
    }
}

pub fn build_extractive_compact_summary(messages: &[MessageRecord], focus: &str) -> String {
    let (prior_compact, window) = effective_history_window(messages);
    let mut out = String::new();
    out.push_str("### สรุปบริบทที่บีบอัดไว้\n");
    if !focus.trim().is_empty() {
        out.push_str(&format!("- **โฟกัสเพิ่มเติม:** {}\n", focus.trim()));
    }
    if let Some(prev) = prior_compact {
        let clipped: String = prev.chars().take(1800).collect();
        out.push_str("\n#### บริบทจากรอบบีบอัดก่อนหน้า\n");
        out.push_str(&clipped);
        out.push('\n');
    }

    let user_reqs: Vec<String> = window
        .iter()
        .filter(|m| m.role == "user" && !m.content.trim().is_empty())
        .map(|m| {
            let clean = m.content.trim().replace('\n', " ");
            if clean.chars().count() > 260 {
                format!("{}...", clean.chars().take(260).collect::<String>())
            } else {
                clean
            }
        })
        .collect();
    if !user_reqs.is_empty() {
        out.push_str("\n#### คำสั่ง/เป้าหมายของผู้ใช้\n");
        let start = user_reqs.len().saturating_sub(10);
        for (i, req) in user_reqs[start..].iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, req));
        }
    }

    let mut tool_notes = Vec::new();
    for m in window.iter().filter(|m| m.role == "assistant") {
        if let Some(calls) = m
            .usage
            .as_ref()
            .and_then(|u| u.get("tool_calls"))
            .and_then(|v| v.as_array())
        {
            for tc in calls {
                let name = tc["name"].as_str().unwrap_or("tool");
                let summary = tc["summary"].as_str().unwrap_or("").trim();
                if !summary.is_empty() {
                    tool_notes.push(format!("- `{name}`: {summary}"));
                }
            }
        }
    }
    if !tool_notes.is_empty() {
        out.push_str("\n#### ผลการตรวจจาก Tools\n");
        let start = tool_notes.len().saturating_sub(14);
        for note in &tool_notes[start..] {
            out.push_str(note);
            out.push('\n');
        }
    }

    if let Some(last_ai) = window
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && !m.content.trim().is_empty())
    {
        let text = last_ai.content.trim();
        let clipped: String = if text.chars().count() > 1600 {
            format!("{}...", text.chars().take(1600).collect::<String>())
        } else {
            text.to_string()
        };
        out.push_str("\n#### สถานะ/คำตอบล่าสุดของ AI\n");
        out.push_str(&clipped);
        out.push('\n');
    }

    out.trim().to_string()
}

pub async fn summarize_history_for_compact(
    client: &reqwest::Client,
    prov: Option<&ProviderConfig>,
    model: &str,
    messages: &[MessageRecord],
    focus: &str,
) -> (String, bool) {
    let fallback = build_extractive_compact_summary(messages, focus);
    let Some(prov) = prov else {
        return (fallback, false);
    };

    let effective_model = if !model.trim().is_empty() {
        model.trim()
    } else if !prov.default_model.trim().is_empty() {
        prov.default_model.trim()
    } else if let Some(first) = prov.models.first() {
        first.as_str()
    } else {
        return (fallback, false);
    };

    let (prior_compact, window) = effective_history_window(messages);
    let mut transcript = String::new();
    if let Some(prev) = prior_compact {
        transcript.push_str("[PREVIOUS COMPACT SUMMARY]\n");
        transcript.push_str(&prev.chars().take(5000).collect::<String>());
        transcript.push_str("\n\n");
    }

    for msg in window {
        if msg.role != "user" && msg.role != "assistant" {
            continue;
        }
        let body = msg.content.trim();
        if body.is_empty() {
            continue;
        }
        let clipped: String = if body.chars().count() > 2400 {
            let head: String = body.chars().take(1600).collect();
            let tail: String = body
                .chars()
                .skip(body.chars().count().saturating_sub(500))
                .collect();
            format!("{head}\n...[trimmed]...\n{tail}")
        } else {
            body.to_string()
        };
        transcript.push_str(&format!("[{}]\n{}\n\n", msg.role.to_uppercase(), clipped));
        if transcript.len() > 28_000 {
            break;
        }
    }

    let focus_line = if focus.trim().is_empty() {
        String::new()
    } else {
        format!("\nSpecial focus requested by user: {}\n", focus.trim())
    };
    let sys_prompt = "You are a precise conversation compactor for a Roblox Luau / DEX AI workspace. Summarize the conversation concisely in Thai so the next AI turn can continue seamlessly without losing verified facts, paths, RemoteEvents, code decisions, or pending work. Do NOT invent facts. Output clean Markdown sections only (no preamble).";
    let user_prompt = format!(
        "Compact this conversation into a concise, high-signal checkpoint with these sections:\n\
         1. เป้าหมายและคำขอหลักของผู้ใช้\n\
         2. ข้อมูลจริงที่ตรวจพบ (Paths, Remotes, Attributes, Environment)\n\
         3. การตัดสินใจ / โค้ดหรือระบบล่าสุดที่ทำไปแล้ว\n\
         4. งานที่ค้างอยู่และขั้นตอนถัดไป\n\
         {focus_line}\n\
         Conversation transcript:\n\n{transcript}"
    );

    let base = prov.base_url.trim().trim_end_matches('/');
    let llm_result: Result<String> = match prov.kind.as_str() {
        "anthropic" => {
            let url = if base.ends_with("/v1/messages") {
                base.to_string()
            } else if base.ends_with("/v1") {
                format!("{base}/messages")
            } else {
                format!("{base}/v1/messages")
            };
            let payload = json!({
                "model": effective_model,
                "max_tokens": 1600,
                "system": sys_prompt,
                "messages": [{ "role": "user", "content": user_prompt }],
            });
            let mut req = client
                .post(&url)
                .header("anthropic-version", "2023-06-01")
                .json(&payload);
            if !prov.api_key.trim().is_empty() {
                req = req.header("x-api-key", prov.api_key.trim());
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    let body: Value = resp.json().await.unwrap_or(json!({}));
                    let text = body["content"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|b| (b["type"] == "text").then(|| b["text"].as_str()).flatten())
                                .collect::<Vec<_>>()
                                .join("")
                        })
                        .unwrap_or_default();
                    Ok(strip_think_blocks(&text))
                }
                Ok(resp) => Err(anyhow!("HTTP {}", resp.status())),
                Err(e) => Err(e.into()),
            }
        }
        "ollama" => {
            let url = format!("{base}/api/chat");
            let payload = json!({
                "model": effective_model,
                "stream": false,
                "messages": [
                    { "role": "system", "content": sys_prompt },
                    { "role": "user", "content": user_prompt },
                ],
            });
            match client.post(&url).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let body: Value = resp.json().await.unwrap_or(json!({}));
                    let text = body["message"]["content"].as_str().unwrap_or("");
                    Ok(strip_think_blocks(text))
                }
                Ok(resp) => Err(anyhow!("HTTP {}", resp.status())),
                Err(e) => Err(e.into()),
            }
        }
        _ => {
            let url = if base.ends_with("/chat/completions") {
                base.to_string()
            } else {
                format!("{base}/chat/completions")
            };
            let payload = json!({
                "model": effective_model,
                "stream": false,
                "temperature": 0.2,
                "messages": [
                    { "role": "system", "content": sys_prompt },
                    { "role": "user", "content": user_prompt },
                ],
            });
            let mut req = client.post(&url).json(&payload);
            if !prov.api_key.trim().is_empty() {
                req = req.bearer_auth(prov.api_key.trim());
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    let body: Value = resp.json().await.unwrap_or(json!({}));
                    let text = extract_content_text(&body["choices"][0]["message"]["content"]);
                    Ok(strip_think_blocks(&text))
                }
                Ok(resp) => Err(anyhow!("HTTP {}", resp.status())),
                Err(e) => Err(e.into()),
            }
        }
    };

    match llm_result {
        Ok(s) if !s.trim().is_empty() => (s.trim().to_string(), true),
        _ => (fallback, false),
    }
}

async fn run_openai_compat_agent<F, T>(
    state: &AppState,
    chat_id: &str,
    prov: &ProviderConfig,
    model: &str,
    system_prompt: &str,
    history: &[MessageRecord],
    cancel: CancellationToken,
    on_delta: &mut F,
    on_tool: &mut T,
) -> Result<AgentCompletionResult>
where
    F: FnMut(&str),
    T: FnMut(AgentToolEvent),
{
    let base = prov.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };

    let (compact_summary, effective_history) = effective_history_window(history);
    let effective_system = attach_compact_context(system_prompt, compact_summary.as_deref());
    let recent_cutoff = effective_history.len().saturating_sub(12);
    let mut messages = vec![json!({ "role": "system", "content": effective_system })];
    for (idx, msg) in effective_history.iter().enumerate() {
        let is_old = idx < recent_cutoff;
        if msg.role == "user" {
            let text = format_user_text_with_attachments(&msg.content, &msg.attachments);
            let images: Vec<&AttachmentItem> = if is_old {
                // Skip re-sending heavy base64 images from very old turns to prevent proxy payload bloat
                Vec::new()
            } else {
                msg.attachments
                    .iter()
                    .filter(|a| a.kind == "image" && a.data_url.is_some())
                    .collect()
            };
            if images.is_empty() {
                messages.push(json!({ "role": "user", "content": text }));
            } else {
                let mut parts = vec![json!({ "type": "text", "text": text })];
                for img in images {
                    if let Some(ref du) = img.data_url {
                        parts.push(json!({ "type": "image_url", "image_url": { "url": du } }));
                    }
                }
                messages.push(json!({ "role": "user", "content": parts }));
            }
        } else if msg.role == "assistant" && !msg.content.trim().is_empty() {
            let content = if is_old && msg.content.chars().count() > 2800 {
                let head: String = msg.content.chars().take(1800).collect();
                let tail: String = msg
                    .content
                    .chars()
                    .skip(msg.content.chars().count().saturating_sub(600))
                    .collect();
                format!("{head}\n... [older assistant reply trimmed for context stability] ...\n{tail}")
            } else {
                msg.content.clone()
            };
            messages.push(json!({ "role": "assistant", "content": content }));
        }
    }

    let last_user_text = history
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let user_is_thai = has_thai(last_user_text);

    let tools = tool_definitions_openai();
    let mut tools_enabled = true;
    let mut prefer_stream = true;
    let mut all_text = String::new();
    let mut last_usage: Option<Value> = None;
    let mut all_tool_records: Vec<ToolExecutionRecord> = Vec::new();
    let mut plan_steps: Vec<PlanStep> = Vec::new();

    for round in 0..=MAX_TOOL_ROUNDS {
        let send_tools = tools_enabled && round < MAX_TOOL_ROUNDS;
        if !send_tools && tools_enabled && round == MAX_TOOL_ROUNDS {
            messages.push(json!({
                "role": "user",
                "content": finalization_user_prompt(user_is_thai, true),
            }));
        }
        on_tool(AgentToolEvent::Status {
            phase: if round == 0 {
                "thinking".into()
            } else {
                "synthesizing".into()
            },
            label: if round == 0 {
                "Thinking and planning...".into()
            } else if !send_tools && round == MAX_TOOL_ROUNDS {
                "Writing final summary...".into()
            } else {
                format!("Analyzing tool results (step {})...", round + 1)
            },
        });

        if round >= 5 {
            compact_old_tool_messages(&mut messages);
        }
        let rtk_on = state
            .store
            .get_settings()
            .map(|s| s.rtk_enabled)
            .unwrap_or(true);
        if rtk_on {
            let _ = crate::rtk::compress_openai_messages(&mut messages, true);
        }
        let mut think_filter = ThinkStreamFilter::new();
        let mut round_streamed_any = false;
        let buffer_until_verified = send_tools && round > 0;
        let mut held_buf = String::new();
        let mut live_streaming = !buffer_until_verified;
        let turn = {
            let mut on_stream_event = |ev: TurnStreamEvent<'_>| match ev {
                TurnStreamEvent::Delta(chunk) => {
                    let clean = think_filter.push(chunk);
                    if clean.is_empty() {
                        return;
                    }
                    if live_streaming {
                        round_streamed_any = true;
                        on_delta(&clean);
                    } else {
                        held_buf.push_str(&clean);
                        if contains_user_facing_signal(&held_buf, user_is_thai) {
                            live_streaming = true;
                            round_streamed_any = true;
                            on_delta(&held_buf);
                            held_buf.clear();
                        }
                    }
                }
                TurnStreamEvent::Retry { label, reset } => {
                    if reset && round_streamed_any {
                        round_streamed_any = false;
                        on_tool(AgentToolEvent::ResetStream);
                    }
                    held_buf.clear();
                    think_filter = ThinkStreamFilter::new();
                    on_tool(AgentToolEvent::Status {
                        phase: "thinking".into(),
                        label,
                    });
                }
            };
            match openai_compat_turn_with_fallbacks(
                &state.http,
                &url,
                prov,
                model,
                &messages,
                if send_tools { Some(&tools) } else { None },
                &mut prefer_stream,
                &mut tools_enabled,
                cancel.clone(),
                &mut on_stream_event,
            )
            .await
            {
                Ok(t) => t,
                Err(e) => return Err(e),
            }
        };
        let tail = think_filter.finish();
        if !tail.is_empty() {
            if live_streaming {
                round_streamed_any = true;
                on_delta(&tail);
            } else {
                held_buf.push_str(&tail);
            }
        }

        if let Some(u) = turn.usage {
            last_usage = Some(u);
        }

        if turn.tool_calls.is_empty() || !send_tools {
            let mut clean_final = strip_think_blocks(&turn.text);
            let needs_finalization = clean_final.is_empty()
                || looks_like_untagged_scratchpad(&clean_final, last_user_text);

            // If model returned only internal reasoning or untagged scratchpad monologue, run 1 clean finalization pass
            if needs_finalization && !cancel.is_cancelled() {
                if round_streamed_any {
                    on_tool(AgentToolEvent::ResetStream);
                }
                on_tool(AgentToolEvent::Status {
                    phase: "synthesizing".into(),
                    label: "Finalizing user-facing answer...".into(),
                });
                let final_prompt = finalization_user_prompt(user_is_thai, !send_tools);
                if !send_tools
                    && round == MAX_TOOL_ROUNDS
                    && messages.last().and_then(|m| m["role"].as_str()) == Some("user")
                {
                    if let Some(last) = messages.last_mut() {
                        *last = json!({ "role": "user", "content": final_prompt });
                    }
                } else {
                    messages.push(json!({
                        "role": "user",
                        "content": final_prompt,
                    }));
                }
                let mut fb_filter = ThinkStreamFilter::new();
                let mut fb_event = |ev: TurnStreamEvent<'_>| match ev {
                    TurnStreamEvent::Delta(chunk) => {
                        let c = fb_filter.push(chunk);
                        if !c.is_empty() {
                            on_delta(&c);
                        }
                    }
                    TurnStreamEvent::Retry { label, reset } => {
                        if reset {
                            on_tool(AgentToolEvent::ResetStream);
                        }
                        fb_filter = ThinkStreamFilter::new();
                        on_tool(AgentToolEvent::Status {
                            phase: "synthesizing".into(),
                            label,
                        });
                    }
                };
                if let Ok(final_turn) = openai_compat_turn_with_fallbacks(
                    &state.http,
                    &url,
                    prov,
                    model,
                    &messages,
                    None,
                    &mut prefer_stream,
                    &mut tools_enabled,
                    cancel.clone(),
                    &mut fb_event,
                )
                .await
                {
                    let tail2 = fb_filter.finish();
                    if !tail2.is_empty() {
                        on_delta(&tail2);
                    }
                    if let Some(u) = final_turn.usage {
                        last_usage = Some(u);
                    }
                    let candidate = strip_think_blocks(&final_turn.text);
                    if !candidate.is_empty() {
                        clean_final = candidate;
                    }
                }
            } else if !live_streaming && !held_buf.is_empty() {
                // Buffered clean answer on a tool-enabled round that finished without calling tools
                on_delta(&held_buf);
            }
            all_text = clean_final;
            break;
        }

        // Intermediate tool-calling round: discard scratchpad monologue from user-visible stream
        if round_streamed_any {
            on_tool(AgentToolEvent::ResetStream);
        }

        // Append assistant tool_calls turn
        messages.push(json!({
            "role": "assistant",
            "content": if turn.text.is_empty() { Value::Null } else { Value::String(turn.text.clone()) },
            "tool_calls": turn.raw_tool_calls,
        }));

        let remaining_after = MAX_TOOL_ROUNDS.saturating_sub(round + 1);
        let tc_len = turn.tool_calls.len();
        for (tc_idx, tc) in turn.tool_calls.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(anyhow!("cancelled"));
            }
            let budget_suffix = if tc_idx + 1 == tc_len && remaining_after <= 3 {
                format!(
                    "\n\n[BUDGET NOTICE: Only {remaining_after} tool round(s) remaining. Stop running minor probes — finish now and write the complete final user-facing answer + full code in Thai.]"
                )
            } else {
                String::new()
            };
            if tc.name == "update_plan" {
                let parsed = parse_plan_steps(&tc.arguments);
                let rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
                if !parsed.is_empty() {
                    plan_steps = parsed.clone();
                    on_tool(AgentToolEvent::PlanUpdated(parsed));
                }
                let mut result_str = serialize_tool_output_for_llm(&rec.output, 12_000);
                result_str.push_str(&budget_suffix);
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": tc.id,
                    "name": tc.name,
                    "content": result_str,
                }));
                continue;
            }
            let (running_label, _) = describe_tool_action(&tc.name, &tc.arguments);
            let step_id = unique_step_id(round, tc_idx);
            on_tool(AgentToolEvent::Started {
                id: step_id.clone(),
                name: tc.name.clone(),
                running_label,
                arguments: tc.arguments.clone(),
            });
            let mut rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
            rec.id = step_id;
            on_tool(AgentToolEvent::Finished(rec.clone()));
            let out_limit = if tc.name == "use_skill" { 36_000 } else { 10_000 };
            let mut result_str = serialize_tool_output_for_llm(&rec.output, out_limit);
            result_str.push_str(&budget_suffix);
            messages.push(json!({
                "role": "tool",
                "tool_call_id": tc.id,
                "name": tc.name,
                "content": result_str,
            }));
            all_tool_records.push(rec);
        }
    }

    Ok(AgentCompletionResult {
        text: all_text,
        usage: last_usage,
        tool_calls: all_tool_records,
        plan_steps,
    })
}

#[allow(clippy::too_many_arguments)]
async fn openai_compat_turn_with_fallbacks<F>(
    client: &reqwest::Client,
    url: &str,
    prov: &ProviderConfig,
    model: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    prefer_stream: &mut bool,
    tools_enabled: &mut bool,
    cancel: CancellationToken,
    on_event: &mut F,
) -> Result<OpenAiTurnOutput>
where
    F: FnMut(TurnStreamEvent<'_>),
{
    let mut use_tools = tools;
    let mut use_stream = *prefer_stream;
    let mut last_err: Option<anyhow::Error> = None;
    let max_attempts = 4usize;

    for attempt in 0..max_attempts {
        let mut emit_delta = |chunk: &str| on_event(TurnStreamEvent::Delta(chunk));
        match openai_compat_single_request(
            client,
            url,
            prov,
            model,
            messages,
            use_tools,
            use_stream,
            cancel.clone(),
            &mut emit_delta,
        )
        .await
        {
            Ok(out) => return Ok(out),
            Err(TurnAttemptError::Cancelled) => return Err(anyhow!("cancelled")),
            Err(TurnAttemptError::StreamFailedBeforeOutput(err)) => {
                last_err = Some(err);
                if attempt + 1 >= max_attempts {
                    break;
                }
                if use_stream {
                    // Proxy dropped SSE — fall back to non-stream for reliability
                    use_stream = false;
                    *prefer_stream = false;
                }
                on_event(TurnStreamEvent::Retry {
                    label: format!(
                        "Stream dropped — retrying smoothly ({}/{})...",
                        attempt + 2,
                        max_attempts
                    ),
                    reset: true,
                });
                let wait_ms = 900u64 * (attempt as u64 + 1);
                tokio::select! {
                    _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                    _ = tokio::time::sleep(std::time::Duration::from_millis(wait_ms)) => {}
                }
                continue;
            }
            Err(TurnAttemptError::Transient(err)) => {
                last_err = Some(err);
                if attempt + 1 >= max_attempts {
                    break;
                }
                // After first upstream SSE hiccup, switch to stream=false so proxy buffers cleanly
                if use_stream {
                    use_stream = false;
                    *prefer_stream = false;
                }
                let wait_ms = match attempt {
                    0 => 1_200,
                    1 => 2_500,
                    _ => 4_500,
                };
                on_event(TurnStreamEvent::Retry {
                    label: format!(
                        "Upstream hiccup — retrying automatically ({}/{})...",
                        attempt + 2,
                        max_attempts
                    ),
                    reset: true,
                });
                tokio::select! {
                    _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                    _ = tokio::time::sleep(std::time::Duration::from_millis(wait_ms)) => {}
                }
                continue;
            }
            Err(TurnAttemptError::ToolsRejected(_err)) if use_tools.is_some() => {
                // Retry automatically without tools for models/gateways that don't support function calling
                use_tools = None;
                *tools_enabled = false;
                continue;
            }
            Err(TurnAttemptError::ToolsRejected(e)) | Err(TurnAttemptError::Fatal(e)) => {
                return Err(e)
            }
        }
    }

    Err(last_err
        .unwrap_or_else(|| anyhow!("ไม่สามารถรับคำตอบจากผู้ให้บริการได้หลังจากลองใหม่แล้ว")))
}

async fn openai_compat_single_request<F>(
    client: &reqwest::Client,
    url: &str,
    prov: &ProviderConfig,
    model: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    stream: bool,
    cancel: CancellationToken,
    on_delta: &mut F,
) -> std::result::Result<OpenAiTurnOutput, TurnAttemptError>
where
    F: FnMut(&str),
{
    let mut payload = json!({
        "model": model,
        "messages": messages,
        "stream": stream,
    });
    if let Some(t) = tools {
        payload["tools"] = Value::Array(t.to_vec());
        payload["tool_choice"] = json!("auto");
    }

    let mut req = client
        .post(url)
        .header(
            reqwest::header::ACCEPT,
            if stream {
                "text/event-stream, application/json"
            } else {
                "application/json"
            },
        )
        .json(&payload);
    if !prov.api_key.trim().is_empty() {
        req = req.bearer_auth(prov.api_key.trim());
    }

    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(TurnAttemptError::Cancelled),
        r = req.send() => r.map_err(|e| TurnAttemptError::Transient(anyhow!("ส่งคำขอไม่สำเร็จ: {e}")))?,
    };

    let status = resp.status();
    if !status.is_success() {
        let err_text = resp.text().await.unwrap_or_default();
        let lower = err_text.to_ascii_lowercase();
        let err = anyhow!("Provider error ({status}): {}", truncate_err(&err_text));
        if tools.is_some()
            && (status.as_u16() == 400 || status.as_u16() == 422)
            && (lower.contains("tool")
                || lower.contains("function")
                || lower.contains("unsupported")
                || lower.contains("invalid_request"))
        {
            return Err(TurnAttemptError::ToolsRejected(err));
        }
        let code = status.as_u16();
        if code == 408
            || code == 429
            || (500..=599).contains(&code)
            || is_transient_provider_error(&err_text)
        {
            return Err(TurnAttemptError::Transient(err));
        }
        return Err(TurnAttemptError::Fatal(err));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if !stream || !content_type.contains("text/event-stream") {
        let raw_text = tokio::select! {
            _ = cancel.cancelled() => return Err(TurnAttemptError::Cancelled),
            r = resp.text() => r.map_err(|e| TurnAttemptError::Transient(anyhow!("อ่านคำตอบไม่สำเร็จ: {e}")))?,
        };
        if raw_text.trim_start().starts_with("data:") {
            return parse_sse_text_fallback(&raw_text, on_delta).map_err(|e| {
                let s = e.to_string();
                if is_transient_provider_error(&s) {
                    TurnAttemptError::Transient(e)
                } else {
                    TurnAttemptError::Fatal(e)
                }
            });
        }
        let body: Value = serde_json::from_str(&raw_text).map_err(|e| {
            let err = anyhow!("คำตอบไม่ใช่ JSON ({e}): {}", truncate_err(&raw_text));
            if raw_text.trim().is_empty() || is_transient_provider_error(&raw_text) {
                TurnAttemptError::Transient(err)
            } else {
                TurnAttemptError::Fatal(err)
            }
        })?;
        if let Some(err_val) = body.get("error").filter(|v| !v.is_null()) {
            let msg = err_val["message"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| truncate_err(&err_val.to_string()));
            let err = anyhow!("Provider error: {msg}");
            if is_transient_provider_error(&msg) {
                return Err(TurnAttemptError::Transient(err));
            }
            return Err(TurnAttemptError::Fatal(err));
        }
        let msg = &body["choices"][0]["message"];
        let text = extract_content_text(&msg["content"]);
        if !text.is_empty() {
            on_delta(&text);
        }
        let (tool_calls, raw_tool_calls) = extract_openai_message_tool_calls(msg);
        return Ok(OpenAiTurnOutput {
            text,
            tool_calls,
            raw_tool_calls,
            usage: body.get("usage").filter(|u| !u.is_null()).cloned(),
        });
    }

    // Streamed SSE reading with raw byte buffering so UTF-8 Thai chars never corrupt across chunks
    let mut full = String::new();
    let mut reasoning_fallback = String::new();
    let mut usage: Option<Value> = None;
    let mut raw_buf: Vec<u8> = Vec::new();
    let mut tc_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    let mut byte_stream = resp.bytes_stream();
    let mut saw_done = false;

    loop {
        let chunk_opt = tokio::select! {
            _ = cancel.cancelled() => return Err(TurnAttemptError::Cancelled),
            next = byte_stream.next() => next,
        };
        let Some(chunk_res) = chunk_opt else {
            break;
        };
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => {
                // Only accept abrupt EOF if we received valid completed tool calls or visible content
                let tool_calls_valid = !tc_acc.is_empty()
                    && tc_acc.values().all(|(_, name, args)| {
                        !name.trim().is_empty()
                            && (args.trim().is_empty()
                                || serde_json::from_str::<Value>(args.trim()).is_ok())
                    });
                if (!full.is_empty() && tc_acc.is_empty()) || tool_calls_valid {
                    break;
                }
                return Err(TurnAttemptError::Transient(anyhow!(
                    "stream read error: {e}"
                )));
            }
        };

        raw_buf.extend_from_slice(&chunk);

        while let Some(nl_pos) = raw_buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = raw_buf.drain(..=nl_pos).collect();
            let line = String::from_utf8_lossy(&line_bytes).trim().to_string();
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if !line.starts_with("data:") {
                // Some proxies send raw JSON error without `data:` prefix
                if line.starts_with('{') {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if let Some(err_val) = v.get("error").filter(|e| !e.is_null()) {
                            let msg = err_val["message"]
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| truncate_err(&err_val.to_string()));
                            let err = anyhow!("Provider error: {msg}");
                            if is_transient_provider_error(&msg) {
                                return Err(TurnAttemptError::Transient(err));
                            }
                            return Err(TurnAttemptError::Fatal(err));
                        }
                    }
                }
                continue;
            }
            let data = line.trim_start_matches("data:").trim();
            if data == "[DONE]" {
                saw_done = true;
                break;
            }
            if data.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if let Some(err_val) = v.get("error").filter(|e| !e.is_null()) {
                let msg = err_val["message"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| truncate_err(&err_val.to_string()));
                let err = anyhow!("Provider error: {msg}");
                if is_transient_provider_error(&msg) {
                    return Err(TurnAttemptError::Transient(err));
                }
                return Err(TurnAttemptError::Fatal(err));
            }
            if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
                usage = Some(u.clone());
            }
            process_openai_sse_chunk(
                &v,
                &mut full,
                &mut reasoning_fallback,
                &mut tc_acc,
                on_delta,
            );
        }

        if saw_done {
            break;
        }
    }

    // Flush any remaining trailing SSE line without newline
    if !raw_buf.is_empty() {
        let line = String::from_utf8_lossy(&raw_buf).trim().to_string();
        if let Some(data) = line.strip_prefix("data:").map(str::trim) {
            if !data.is_empty() && data != "[DONE]" {
                if let Ok(v) = serde_json::from_str::<Value>(data) {
                    process_openai_sse_chunk(
                        &v,
                        &mut full,
                        &mut reasoning_fallback,
                        &mut tc_acc,
                        on_delta,
                    );
                }
            }
        }
    }

    let (tool_calls, raw_tool_calls) = finalize_accumulated_tool_calls(tc_acc);

    // If SSE ended cleanly with zero visible content and zero tool calls (and no reasoning either), retry non-stream once
    if full.is_empty() && tool_calls.is_empty() && reasoning_fallback.is_empty() && stream {
        return Err(TurnAttemptError::StreamFailedBeforeOutput(anyhow!(
            "empty SSE response"
        )));
    }

    Ok(OpenAiTurnOutput {
        text: full,
        tool_calls,
        raw_tool_calls,
        usage,
    })
}

fn process_openai_sse_chunk<F>(
    v: &Value,
    full: &mut String,
    reasoning_fallback: &mut String,
    tc_acc: &mut BTreeMap<usize, (String, String, String)>,
    on_delta: &mut F,
) where
    F: FnMut(&str),
{
    let choice = &v["choices"][0];
    let delta = &choice["delta"];

    let delta_text = extract_content_text(&delta["content"]);
    if !delta_text.is_empty() {
        full.push_str(&delta_text);
        on_delta(&delta_text);
    }

    let r_text = extract_content_text(&delta["reasoning_content"]);
    if !r_text.is_empty() {
        reasoning_fallback.push_str(&r_text);
    } else {
        let r2 = extract_content_text(&delta["reasoning"]);
        if !r2.is_empty() {
            reasoning_fallback.push_str(&r2);
        }
    }

    if let Some(arr) = delta["tool_calls"].as_array() {
        for (fallback_idx, item) in arr.iter().enumerate() {
            let idx = item["index"].as_u64().map(|n| n as usize).unwrap_or(fallback_idx);
            let entry = tc_acc
                .entry(idx)
                .or_insert_with(|| (String::new(), String::new(), String::new()));
            if let Some(id) = item["id"].as_str().filter(|s| !s.is_empty()) {
                entry.0 = id.to_string();
            }
            if let Some(name) = item["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                entry.1.push_str(name);
            }
            if let Some(args) = item["function"]["arguments"].as_str() {
                entry.2.push_str(args);
            }
        }
    }
}

fn finalize_accumulated_tool_calls(
    tc_acc: BTreeMap<usize, (String, String, String)>,
) -> (Vec<ToolCallRequest>, Vec<Value>) {
    let mut requests = Vec::new();
    let mut raw = Vec::new();
    for (idx, (id, name, args_str)) in tc_acc {
        let clean_name = name.trim().to_string();
        if clean_name.is_empty() {
            continue;
        }
        let call_id = if id.trim().is_empty() {
            format!("call_{}_{}", idx, uuid::Uuid::new_v4().simple())
        } else {
            id
        };
        let args_val = parse_tool_args(&args_str);
        let args_json = if args_str.trim().is_empty() {
            "{}".to_string()
        } else {
            args_str
        };
        raw.push(json!({
            "id": call_id,
            "type": "function",
            "function": {
                "name": clean_name,
                "arguments": args_json,
            }
        }));
        requests.push(ToolCallRequest {
            id: call_id,
            name: clean_name,
            arguments: args_val,
        });
    }
    (requests, raw)
}

fn extract_openai_message_tool_calls(msg: &Value) -> (Vec<ToolCallRequest>, Vec<Value>) {
    let mut requests = Vec::new();
    let mut raw = Vec::new();
    if let Some(arr) = msg["tool_calls"].as_array() {
        for (idx, item) in arr.iter().enumerate() {
            let name = item["function"]["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let id = item["id"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{}_{}", idx, uuid::Uuid::new_v4().simple()));
            let raw_args = item["function"]["arguments"].as_str().unwrap_or("{}");
            let args_val = if item["function"]["arguments"].is_object() {
                item["function"]["arguments"].clone()
            } else {
                parse_tool_args(raw_args)
            };
            let args_str = if item["function"]["arguments"].is_string() {
                raw_args.to_string()
            } else {
                serde_json::to_string(&args_val).unwrap_or_else(|_| "{}".into())
            };
            raw.push(json!({
                "id": id,
                "type": "function",
                "function": {
                    "name": name,
                    "arguments": args_str,
                }
            }));
            requests.push(ToolCallRequest {
                id,
                name,
                arguments: args_val,
            });
        }
    }
    (requests, raw)
}

fn parse_sse_text_fallback<F>(raw: &str, on_delta: &mut F) -> Result<OpenAiTurnOutput>
where
    F: FnMut(&str),
{
    let mut full = String::new();
    let mut reasoning_fallback = String::new();
    let mut usage: Option<Value> = None;
    let mut tc_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(data) {
            if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
                usage = Some(u.clone());
            }
            process_openai_sse_chunk(
                &v,
                &mut full,
                &mut reasoning_fallback,
                &mut tc_acc,
                on_delta,
            );
        }
    }

    let (tool_calls, raw_tool_calls) = finalize_accumulated_tool_calls(tc_acc);
    let _ = reasoning_fallback;
    Ok(OpenAiTurnOutput {
        text: full,
        tool_calls,
        raw_tool_calls,
        usage,
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_anthropic_agent<F, T>(
    state: &AppState,
    chat_id: &str,
    prov: &ProviderConfig,
    model: &str,
    system_prompt: &str,
    history: &[MessageRecord],
    cancel: CancellationToken,
    on_delta: &mut F,
    on_tool: &mut T,
) -> Result<AgentCompletionResult>
where
    F: FnMut(&str),
    T: FnMut(AgentToolEvent),
{
    let base = prov.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/v1/messages") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    };

    let (compact_summary, effective_history) = effective_history_window(history);
    let effective_system = attach_compact_context(system_prompt, compact_summary.as_deref());
    let system_prompt = effective_system.as_str();
    let mut messages = Vec::new();
    for msg in effective_history {
        if msg.role == "user" {
            let text = format_user_text_with_attachments(&msg.content, &msg.attachments);
            let images: Vec<&AttachmentItem> = msg
                .attachments
                .iter()
                .filter(|a| a.kind == "image" && a.data_url.is_some())
                .collect();
            if images.is_empty() {
                messages.push(json!({ "role": "user", "content": text }));
            } else {
                let mut blocks = vec![json!({ "type": "text", "text": text })];
                for img in images {
                    if let Some(ref du) = img.data_url {
                        if let Some((meta, b64)) = du.split_once(',') {
                            let media_type = meta
                                .strip_prefix("data:")
                                .and_then(|s| s.strip_suffix(";base64"))
                                .unwrap_or("image/png");
                            blocks.push(json!({
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": media_type,
                                    "data": b64,
                                }
                            }));
                        }
                    }
                }
                messages.push(json!({ "role": "user", "content": blocks }));
            }
        } else if msg.role == "assistant" && !msg.content.trim().is_empty() {
            messages.push(json!({ "role": "assistant", "content": msg.content }));
        }
    }

    let last_user_text = history
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let user_is_thai = has_thai(last_user_text);

    let tools = tool_definitions_anthropic();
    let mut tools_enabled = true;
    let mut all_text = String::new();
    let mut last_usage: Option<Value> = None;
    let mut all_tool_records = Vec::new();
    let mut plan_steps: Vec<PlanStep> = Vec::new();

    for round in 0..=MAX_TOOL_ROUNDS {
        let send_tools = tools_enabled && round < MAX_TOOL_ROUNDS;
        if !send_tools && tools_enabled && round == MAX_TOOL_ROUNDS {
            messages.push(json!({
                "role": "user",
                "content": finalization_user_prompt(user_is_thai, true),
            }));
        }
        on_tool(AgentToolEvent::Status {
            phase: if round == 0 {
                "thinking".into()
            } else {
                "synthesizing".into()
            },
            label: if round == 0 {
                "Thinking and planning...".into()
            } else if !send_tools && round == MAX_TOOL_ROUNDS {
                "Writing final summary...".into()
            } else {
                format!("Analyzing tool results (step {})...", round + 1)
            },
        });

        let mut retry_attempts = 0usize;
        let body = loop {
            let mut payload = json!({
                "model": model,
                "max_tokens": 4096,
                "system": system_prompt,
                "messages": messages,
            });
            if send_tools && tools_enabled {
                payload["tools"] = Value::Array(tools.clone());
            }

            let req = state
                .http
                .post(&url)
                .header("anthropic-version", "2023-06-01")
                .header("x-api-key", prov.api_key.trim())
                .json(&payload);

            let resp = tokio::select! {
                _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                r = req.send() => match r {
                    Ok(resp) => resp,
                    Err(_e) if retry_attempts < 2 => {
                        retry_attempts += 1;
                        on_tool(AgentToolEvent::Status {
                            phase: "thinking".into(),
                            label: format!("Upstream hiccup — retrying ({}/3)...", retry_attempts + 1),
                        });
                        tokio::select! {
                            _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                            _ = tokio::time::sleep(std::time::Duration::from_millis(1500 * retry_attempts as u64)) => {}
                        }
                        continue;
                    }
                    Err(e) => return Err(anyhow!("failed to call Anthropic: {e}")),
                },
            };
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                if send_tools && tools_enabled && status.as_u16() == 400 && raw.to_ascii_lowercase().contains("tool") {
                    tools_enabled = false;
                    continue;
                }
                let code = status.as_u16();
                if (code == 429 || (500..=599).contains(&code) || is_transient_provider_error(&raw))
                    && retry_attempts < 2
                {
                    retry_attempts += 1;
                    on_tool(AgentToolEvent::Status {
                        phase: "thinking".into(),
                        label: format!("Anthropic busy ({status}) — retrying ({}/3)...", retry_attempts + 1),
                    });
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                        _ = tokio::time::sleep(std::time::Duration::from_millis(1500 * retry_attempts as u64)) => {}
                    }
                    continue;
                }
                return Err(anyhow!("Anthropic error ({status}): {}", truncate_err(&raw)));
            }
            break serde_json::from_str::<Value>(&raw).context("invalid Anthropic JSON")?;
        };

        if let Some(u) = body.get("usage").filter(|u| !u.is_null()) {
            last_usage = Some(u.clone());
        }

        let content_blocks = body["content"].as_array().cloned().unwrap_or_default();
        let mut round_text = String::new();
        let mut tool_uses = Vec::new();

        for block in &content_blocks {
            match block["type"].as_str().unwrap_or("") {
                "text" => {
                    if let Some(t) = block["text"].as_str() {
                        round_text.push_str(t);
                    }
                }
                "tool_use" => {
                    let id = block["id"].as_str().unwrap_or("").to_string();
                    let name = block["name"].as_str().unwrap_or("").to_string();
                    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    if !name.is_empty() {
                        tool_uses.push(ToolCallRequest {
                            id: if id.is_empty() {
                                format!("tu_{}", uuid::Uuid::new_v4().simple())
                            } else {
                                id
                            },
                            name,
                            arguments: input,
                        });
                    }
                }
                _ => {}
            }
        }

        if tool_uses.is_empty() || !send_tools {
            let clean_final = strip_think_blocks(&round_text);
            if !clean_final.is_empty() {
                all_text = clean_final.clone();
                on_delta(&clean_final);
            }
            break;
        }

        messages.push(json!({ "role": "assistant", "content": content_blocks }));

        let mut tool_result_blocks = Vec::new();
        for (tc_idx, tc) in tool_uses.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(anyhow!("cancelled"));
            }
            if tc.name == "update_plan" {
                let parsed = parse_plan_steps(&tc.arguments);
                let rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
                if !parsed.is_empty() {
                    plan_steps = parsed.clone();
                    on_tool(AgentToolEvent::PlanUpdated(parsed));
                }
                let out_str = serialize_tool_output_for_llm(&rec.output, 10_000);
                tool_result_blocks.push(json!({
                    "type": "tool_result",
                    "tool_use_id": tc.id,
                    "content": out_str,
                    "is_error": !rec.ok,
                }));
                continue;
            }
            let (running_label, _) = describe_tool_action(&tc.name, &tc.arguments);
            let step_id = unique_step_id(round, tc_idx);
            on_tool(AgentToolEvent::Started {
                id: step_id.clone(),
                name: tc.name.clone(),
                running_label,
                arguments: tc.arguments.clone(),
            });
            let mut rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
            rec.id = step_id;
            on_tool(AgentToolEvent::Finished(rec.clone()));
            let out_limit = if tc.name == "use_skill" { 36_000 } else { 10_000 };
            let out_str = serialize_tool_output_for_llm(&rec.output, out_limit);
            tool_result_blocks.push(json!({
                "type": "tool_result",
                "tool_use_id": tc.id,
                "content": out_str,
                "is_error": !rec.ok,
            }));
            all_tool_records.push(rec);
        }
        messages.push(json!({ "role": "user", "content": tool_result_blocks }));
    }

    Ok(AgentCompletionResult {
        text: all_text,
        usage: last_usage,
        tool_calls: all_tool_records,
        plan_steps,
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_ollama_agent<F, T>(
    state: &AppState,
    chat_id: &str,
    prov: &ProviderConfig,
    model: &str,
    system_prompt: &str,
    history: &[MessageRecord],
    cancel: CancellationToken,
    on_delta: &mut F,
    on_tool: &mut T,
) -> Result<AgentCompletionResult>
where
    F: FnMut(&str),
    T: FnMut(AgentToolEvent),
{
    let base = prov.base_url.trim().trim_end_matches('/');
    let url = format!("{base}/api/chat");

    let (compact_summary, effective_history) = effective_history_window(history);
    let effective_system = attach_compact_context(system_prompt, compact_summary.as_deref());
    let mut messages = vec![json!({ "role": "system", "content": effective_system })];
    for msg in effective_history {
        if msg.role == "user" {
            let text = format_user_text_with_attachments(&msg.content, &msg.attachments);
            let images: Vec<String> = msg
                .attachments
                .iter()
                .filter(|a| a.kind == "image")
                .filter_map(|a| a.data_url.as_deref())
                .filter_map(|du| du.split_once(',').map(|(_, b64)| b64.trim().to_string()))
                .filter(|b| !b.is_empty())
                .collect();
            if images.is_empty() {
                messages.push(json!({ "role": "user", "content": text }));
            } else {
                messages.push(json!({ "role": "user", "content": text, "images": images }));
            }
        } else if msg.role == "assistant" && !msg.content.trim().is_empty() {
            messages.push(json!({ "role": "assistant", "content": msg.content }));
        }
    }

    let last_user_text = history
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let user_is_thai = has_thai(last_user_text);

    let tools = tool_definitions_openai();
    let mut tools_enabled = true;
    let mut prefer_stream = true;
    let mut all_text = String::new();
    let mut all_tool_records = Vec::new();
    let mut plan_steps: Vec<PlanStep> = Vec::new();

    for round in 0..=MAX_TOOL_ROUNDS {
        let send_tools = tools_enabled && round < MAX_TOOL_ROUNDS;
        if !send_tools && tools_enabled && round == MAX_TOOL_ROUNDS {
            messages.push(json!({
                "role": "user",
                "content": finalization_user_prompt(user_is_thai, true),
            }));
        }
        on_tool(AgentToolEvent::Status {
            phase: if round == 0 {
                "thinking".into()
            } else {
                "synthesizing".into()
            },
            label: if round == 0 {
                "Thinking and planning...".into()
            } else if !send_tools && round == MAX_TOOL_ROUNDS {
                "Writing final summary...".into()
            } else {
                format!("Analyzing tool results (step {})...", round + 1)
            },
        });

        let mut think_filter = ThinkStreamFilter::new();
        let mut round_streamed_any = false;
        let (round_text, tool_calls, raw_tool_calls) = {
            let mut filtered_delta = |chunk: &str| {
                let clean = think_filter.push(chunk);
                if !clean.is_empty() {
                    round_streamed_any = true;
                    on_delta(&clean);
                }
            };
            ollama_single_turn(
                &state.http,
                &url,
                model,
                &messages,
                if send_tools { Some(&tools) } else { None },
                &mut prefer_stream,
                &mut tools_enabled,
                cancel.clone(),
                &mut filtered_delta,
            )
            .await?
        };
        let tail = think_filter.finish();
        if !tail.is_empty() {
            round_streamed_any = true;
            on_delta(&tail);
        }

        if tool_calls.is_empty() || !send_tools {
            all_text = strip_think_blocks(&round_text);
            break;
        }

        if round_streamed_any {
            on_tool(AgentToolEvent::ResetStream);
        }

        messages.push(json!({
            "role": "assistant",
            "content": round_text,
            "tool_calls": raw_tool_calls,
        }));

        for (tc_idx, tc) in tool_calls.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(anyhow!("cancelled"));
            }
            if tc.name == "update_plan" {
                let parsed = parse_plan_steps(&tc.arguments);
                let rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
                if !parsed.is_empty() {
                    plan_steps = parsed.clone();
                    on_tool(AgentToolEvent::PlanUpdated(parsed));
                }
                let out_str = serialize_tool_output_for_llm(&rec.output, 10_000);
                messages.push(json!({
                    "role": "tool",
                    "content": out_str,
                }));
                continue;
            }
            let (running_label, _) = describe_tool_action(&tc.name, &tc.arguments);
            let step_id = unique_step_id(round, tc_idx);
            on_tool(AgentToolEvent::Started {
                id: step_id.clone(),
                name: tc.name.clone(),
                running_label,
                arguments: tc.arguments.clone(),
            });
            let mut rec = execute_tool(state, chat_id, tc, cancel.clone()).await;
            rec.id = step_id;
            on_tool(AgentToolEvent::Finished(rec.clone()));
            let out_limit = if tc.name == "use_skill" { 36_000 } else { 10_000 };
            let out_str = serialize_tool_output_for_llm(&rec.output, out_limit);
            messages.push(json!({
                "role": "tool",
                "content": out_str,
            }));
            all_tool_records.push(rec);
        }
    }

    Ok(AgentCompletionResult {
        text: all_text,
        usage: None,
        tool_calls: all_tool_records,
        plan_steps,
    })
}

#[allow(clippy::too_many_arguments)]
async fn ollama_single_turn<F>(
    client: &reqwest::Client,
    url: &str,
    model: &str,
    messages: &[Value],
    mut tools: Option<&[Value]>,
    prefer_stream: &mut bool,
    tools_enabled: &mut bool,
    cancel: CancellationToken,
    on_delta: &mut F,
) -> Result<(String, Vec<ToolCallRequest>, Vec<Value>)>
where
    F: FnMut(&str),
{
    let mut use_stream = *prefer_stream;

    for _attempt in 0..3 {
        let mut payload = json!({
            "model": model,
            "messages": messages,
            "stream": use_stream,
        });
        if let Some(t) = tools {
            payload["tools"] = Value::Array(t.to_vec());
        }

        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
            r = client.post(url).json(&payload).send() => r.context("failed to call Ollama")?,
        };
        let status = resp.status();
        if !status.is_success() {
            let err_text = resp.text().await.unwrap_or_default();
            if tools.is_some()
                && status.as_u16() == 400
                && err_text.to_ascii_lowercase().contains("tool")
            {
                tools = None;
                *tools_enabled = false;
                continue;
            }
            return Err(anyhow!("Ollama error ({status}): {}", truncate_err(&err_text)));
        }

        if !use_stream {
            let body: Value = resp.json().await.context("invalid Ollama JSON")?;
            let text = body["message"]["content"].as_str().unwrap_or("").to_string();
            if !text.is_empty() {
                on_delta(&text);
            }
            let (calls, raw) = extract_ollama_tool_calls(&body["message"]);
            return Ok((text, calls, raw));
        }

        let mut full = String::new();
        let mut raw_buf: Vec<u8> = Vec::new();
        let mut calls = Vec::new();
        let mut raw_calls = Vec::new();
        let mut stream = resp.bytes_stream();
        let mut failed_early = false;

        loop {
            let chunk_opt = tokio::select! {
                _ = cancel.cancelled() => return Err(anyhow!("cancelled")),
                next = stream.next() => next,
            };
            let Some(chunk_res) = chunk_opt else {
                break;
            };
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    if !full.is_empty() || !calls.is_empty() {
                        break;
                    }
                    if use_stream {
                        use_stream = false;
                        *prefer_stream = false;
                        failed_early = true;
                        break;
                    }
                    return Err(anyhow!("ollama stream read error: {e}"));
                }
            };
            raw_buf.extend_from_slice(&chunk);
            while let Some(pos) = raw_buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = raw_buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line_bytes).trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if let Some(delta) = v["message"]["content"].as_str() {
                        if !delta.is_empty() {
                            full.push_str(delta);
                            on_delta(delta);
                        }
                    }
                    let (c, r) = extract_ollama_tool_calls(&v["message"]);
                    calls.extend(c);
                    raw_calls.extend(r);
                    if v["done"].as_bool() == Some(true) {
                        return Ok((full, calls, raw_calls));
                    }
                }
            }
        }

        if failed_early {
            continue;
        }
        return Ok((full, calls, raw_calls));
    }

    Err(anyhow!("ไม่สามารถรับคำตอบจาก Ollama ได้"))
}

fn extract_ollama_tool_calls(msg: &Value) -> (Vec<ToolCallRequest>, Vec<Value>) {
    let mut calls = Vec::new();
    let mut raw = Vec::new();
    if let Some(arr) = msg["tool_calls"].as_array() {
        for (idx, item) in arr.iter().enumerate() {
            let name = item["function"]["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let args = if item["function"]["arguments"].is_string() {
                parse_tool_args(item["function"]["arguments"].as_str().unwrap_or("{}"))
            } else {
                item["function"]["arguments"].clone()
            };
            let id = format!("ollama_{}_{}", idx, uuid::Uuid::new_v4().simple());
            raw.push(item.clone());
            calls.push(ToolCallRequest {
                id,
                name,
                arguments: args,
            });
        }
    }
    (calls, raw)
}

fn serialize_tool_output_for_llm(output: &Value, max_chars: usize) -> String {
    let raw = serde_json::to_string(output).unwrap_or_else(|_| "{}".into());
    if raw.chars().count() > max_chars {
        let cut: String = raw.chars().take(max_chars).collect();
        format!("{cut}... (truncated for model context)")
    } else {
        raw
    }
}

fn truncate_err(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() > 280 {
        let prefix: String = trimmed.chars().take(280).collect();
        format!("{prefix}...")
    } else {
        trimmed.to_string()
    }
}
