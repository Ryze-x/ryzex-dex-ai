use crate::models::{
    AppSettings, AttachmentItem, ChatSummary, MessageRecord, ProviderConfig, RobloxCommand,
    RobloxGameInfo, RobloxPlayerInfo, SkillRecord,
};
use anyhow::{Context, Result};
use chrono::Utc;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppStore {
    conn: Arc<Mutex<Connection>>,
}

pub fn random_prefixed_token(prefix: &str, bytes_len: usize) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut raw = vec![0u8; bytes_len];
    rand::rng().fill_bytes(&mut raw);
    let mut out = String::with_capacity(prefix.len() + bytes_len);
    out.push_str(prefix);
    for b in raw {
        out.push(ALPHABET[(b as usize) % ALPHABET.len()] as char);
    }
    out
}

impl AppStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open sqlite db at {}", path.display()))?;
        Self::init_conn(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_conn(conn)
    }

    fn init_conn(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS chats (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                session_code TEXT NOT NULL,
                roblox_token TEXT NOT NULL UNIQUE,
                provider_id TEXT NOT NULL DEFAULT 'opencode',
                model TEXT NOT NULL DEFAULT '',
                opencode_session_id TEXT,
                connected INTEGER NOT NULL DEFAULT 0,
                player_json TEXT,
                game_json TEXT,
                executor TEXT NOT NULL DEFAULT '',
                connected_at TEXT,
                last_heartbeat_at TEXT,
                snapshot_json TEXT,
                snapshot_updated_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                attachments_json TEXT NOT NULL DEFAULT '[]',
                provider_id TEXT,
                model TEXT,
                usage_json TEXT,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_chat_created ON messages(chat_id, created_at);

            CREATE TABLE IF NOT EXISTS commands (
                id TEXT PRIMARY KEY,
                chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
                cmd_type TEXT NOT NULL,
                payload_json TEXT NOT NULL DEFAULT '{}',
                status TEXT NOT NULL DEFAULT 'queued',
                result_json TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_commands_chat_status ON commands(chat_id, status, created_at);

            CREATE TABLE IF NOT EXISTS providers (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                base_url TEXT NOT NULL,
                api_key TEXT NOT NULL DEFAULT '',
                default_model TEXT NOT NULL DEFAULT '',
                models_json TEXT NOT NULL DEFAULT '[]',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS skills (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                content TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                always_active INTEGER NOT NULL DEFAULT 0,
                linked_skill_ids_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            "#,
        )?;

        // Idempotent column migration for existing DBs created before linked_skill_ids_json
        {
            let mut stmt = conn.prepare("PRAGMA table_info(skills)")?;
            let cols: Vec<String> = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .collect();
            if !cols.iter().any(|c| c == "linked_skill_ids_json") {
                conn.execute(
                    "ALTER TABLE skills ADD COLUMN linked_skill_ids_json TEXT NOT NULL DEFAULT '[]'",
                    [],
                )?;
            }
        }

        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.expire_stale_commands_on_startup()?;
        store.ensure_seed_data()?;
        Ok(store)
    }

    fn expire_stale_commands_on_startup(&self) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE commands
             SET status = 'error',
                 result_json = '{\"ok\":false,\"error\":\"app_restarted\"}',
                 updated_at = ?1
             WHERE status IN ('queued', 'dispatched')",
            params![now],
        )?;
        Ok(())
    }

    fn ensure_seed_data(&self) -> Result<()> {
        let chats = self.list_chats()?;
        if chats.is_empty() {
            self.create_chat(Some("Roblox Chat"), Some("opencode"), None)?;
        }
        self.ensure_default_skills()?;
        Ok(())
    }

    fn ensure_default_skills(&self) -> Result<()> {
        let already_seeded: bool = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT value_json FROM settings WHERE key = 'default_skills_seeded_v1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .is_some()
        };
        if !already_seeded {
            let now = Utc::now().to_rfc3339();
            let defaults = [
                SkillRecord {
                    id: "skill_default_ponytail".into(),
                    name: "ponytail".into(),
                    description: "Token-saving & minimal-change coding discipline: smallest complete solution, zero bloat, verify before asserting.".into(),
                    content: r#"# Ponytail (Always-On Token & Code Discipline)
1. **Scope first**: Inspect only what the task actually touches before editing or writing code.
2. **Smallest complete change**: Pick the first clean option that fully works. Skip unasked features, extra wrappers, abstractions, or "for later" boilerplate. Shortest working code wins.
3. **Reuse**: Use existing services, helpers, patterns, and built-in tools (`inspect_live_player`, `inspect_live_path`, `list_live_remotes`, snapshot tools) before writing custom probes.
4. **Concise output**: Keep explanations short and direct; no filler, no repeating code already shown, no long recaps.
5. **Never cut**: Validation at boundaries (`pcall`, nil checks, lifetime checks), cleanup/disconnect logic, or anything explicitly requested.
6. **Verify**: Check real paths/values via tools before citing them; never guess or invent instance paths or RemoteEvents.
7. **Shortcuts**: Mark intentional limits with `-- shortcut: <limit>, <when to upgrade>` and close with 1 short line noting anything unchecked."#.into(),
                    enabled: true,
                    always_active: true,
                    linked_skill_ids: Vec::new(),
                    created_at: now.clone(),
                    updated_at: now.clone(),
                },
                SkillRecord {
                    id: "skill_default_roblox_gui_ux".into(),
                    name: "roblox-gui-ux".into(),
                    description: "Design and build Roblox ScreenGui panels, HUDs, UX/UI frameworks, and modular Luau UI scripts with dark tactical styling, safe GUI mounting, Maid cleanup, and config persistence.".into(),
                    content: r#"# Roblox GUI / UX-UI & Modular Panel Architecture

## 1. UX/UI Design Principles
- **Layout Hierarchy:** Compact floating window (default `560x380` px) with:
  - **Topbar (`38px`):** Title, build tag, minimize button, unload/close button, smooth mouse/touch dragging.
  - **Left Sidebar (`140px`):** Vertical tab navigation with clear active indicator bar.
  - **Main Content Panel:** `ScrollingFrame` with `AutomaticCanvasSize = Enum.AutomaticSize.Y`, `UIListLayout`, and grouped section cards.
  - **Floating Toggle Chip:** Small draggable toggle button on screen for mobile/touch users alongside a PC keybind (default `RightControl`).
  - **Toast Notifications:** Bottom-right stacked status alerts for config saves, toggle errors, and unload confirmation.
- **Visual Tokens (Dark Tactical Theme):**
  - Background: `RGB(18, 18, 22)` | Surface/Card: `RGB(26, 26, 34)` | Control Fill: `RGB(36, 36, 46)`
  - Border/Stroke: `RGB(52, 52, 68)` | Accent: `RGB(108, 92, 231)` | Danger: `RGB(235, 77, 75)`
  - Primary Text: `RGB(240, 240, 248)` | Muted Text: `RGB(148, 148, 166)`
- **Polish:** Use `UICorner`, `UIStroke`, `UIPadding`, and short `TweenService` transitions (`0.12s–0.18s`, `Quad`, `Out`). Let `UIListLayout` and `AutomaticSize` drive layout flow rather than fragile hardcoded pixel offsets.

## 2. Mounting, Re-Run Guard & Config Persistence
- **Safe Parenting:** Mount UI safely with `pcall` into `Players.LocalPlayer:WaitForChild("PlayerGui")` (`ResetOnSpawn = false`) and remove any existing ScreenGui with the same name before mounting.
- **Single-Instance Guard:** Store an `Unload` function in `_G[UI_ID]` (or shared registry). On startup, call any previous `Unload()` before creating a new GUI so re-running never stacks duplicate windows or leaks `RunService` connections.
- **Config Persistence:** Serialize `Flags` via `HttpService:JSONEncode` / `JSONDecode`, wrapping any storage/file APIs in capability checks + `pcall` with graceful fallback.

## 3. Script Architecture Rules
- **Decouple UI from Feature Logic:** UI controls only read/write a centralized `Flags` table and invoke callbacks. Feature modules subscribe to state changes and never manipulate UI instances directly.
- **Maid / Cleanup Discipline:** Track every `RBXScriptConnection`, created `Instance` (`ScreenGui`, `Highlight`, `BillboardGui`), and active loop in a Maid registry. Pressing **Unload** must disconnect all loops, destroy all created UI instances, and restore modified character/camera properties.
- **Lifetime & Boundary Validation:**
  - Never cache `LocalPlayer.Character` permanently; always resolve live or bind `CharacterAdded`.
  - Validate `Humanoid`, `HumanoidRootPart`, and `Humanoid.Health > 0` before reading positions or updating character state.
  - Clamp slider values, verify finite numbers, and clean up per-player caches on `Players.PlayerRemoving`.
- **No Invented Game Internals:** Never guess game-specific `RemoteEvent` paths or attribute names. Isolate game-specific references in a `GameConfig` table verified against live DEX inspection first.

## 4. UI Style Selection
- **Zero-dependency single script (default):** Build a self-contained pure-Luau UI library with no external HTTP fetches.
- **Layout Paradigms (when requested):**
  - **Dense Multi-Column (Linoria style):** Compact 2-column groupboxes, keybind modes (`Toggle`/`Hold`/`Always`), color pickers, config manager.
  - **Acrylic Card (Fluent style):** Clean spacious cards, smooth toggles and dropdowns.
  - **Banner & Tabbed (Rayfield style):** Beginner-friendly layout with clean status banners and toast alerts."#.into(),
                    enabled: true,
                    always_active: false,
                    linked_skill_ids: Vec::new(),
                    created_at: now.clone(),
                    updated_at: now,
                },
            ];

            for sk in &defaults {
                self.upsert_skill(sk)?;
            }

            let conn = self.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('default_skills_seeded_v1', 'true')
                 ON CONFLICT(key) DO UPDATE SET value_json = 'true'",
                [],
            )?;
        }

        let already_seeded_v2: bool = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT value_json FROM settings WHERE key = 'default_skills_seeded_v2'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .is_some()
        };
        if !already_seeded_v2 {
            let now = Utc::now().to_rfc3339();
            let karpathy = SkillRecord {
                id: "skill_default_karpathy_guidelines".into(),
                name: "karpathy-guidelines".into(),
                description: "Behavioral guidelines to reduce common LLM coding mistakes. Use when writing, reviewing, or refactoring code to avoid overcomplication, make surgical changes, surface assumptions, and define verifiable success criteria.".into(),
                content: r#"# Karpathy Guidelines

Behavioral guidelines to reduce common LLM coding mistakes, derived from Andrej Karpathy's observations on LLM coding pitfalls.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:
- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:
- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:
- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:
- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:
```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification."#.into(),
                enabled: true,
                always_active: true,
                linked_skill_ids: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            };
            self.upsert_skill(&karpathy)?;

            let conn = self.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('default_skills_seeded_v2', 'true')
                 ON CONFLICT(key) DO UPDATE SET value_json = 'true'",
                [],
            )?;
        }

        let already_seeded_v3: bool = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT value_json FROM settings WHERE key = 'default_skills_seeded_v3'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .is_some()
        };
        if !already_seeded_v3 {
            let now = Utc::now().to_rfc3339();
            let grill_me = SkillRecord {
                id: "skill_default_grill_me".into(),
                name: "grill-me".into(),
                description: "A relentless, structured interview to stress-test and sharpen an idea, plan, or design before coding.".into(),
                content: r#"# Grill-Me (Relentless Interview Engine)

Interview the user relentlessly until you reach a shared understanding. Map this as a **design tree**: every decision branches into the decisions that hang off it.

## When to Use
- When the user invokes `/grill-me`, says "grill me", "ย่างฉันที", "สัมภาษณ์ฉันหน่อย", "เจาะลึกไอเดีย", or wants to stress-test a raw concept, script architecture, or feature plan before writing code.
- Takes vague or half-baked ideas and extracts hidden assumptions, technical trade-offs, and design boundaries.

## Rules of Engagement

1. **Work the tree in rounds.**
   - The **frontier** is every decision whose prerequisites are already settled: the questions you can ask *now* without guessing at answers you haven't heard yet.
   - Ask the whole frontier in one round: number each question and give your recommended answer.
   - Then wait for the user's answers before moving to the next round. Do NOT jump straight into coding while open decisions remain.

2. **Formatting Each Round:**
   ```markdown
   ❓ **Q1** - **<ชื่อหัวข้อคำถาม>**: <บริบท เหตุผล และตัวเลือกที่ชัดเจน>

   ➡️ **Recommended:** <ตัวเลือกที่แนะนำ เขียนให้ตอบ "ใช่/เอาตามนี้" ได้ทันที>

   ---

   ❓ **Q2** - **<ชื่อหัวข้อคำถาม>**: <บริบท เหตุผล และตัวเลือกที่ชัดเจน>

   ➡️ **Recommended:** <ตัวเลือกที่แนะนำ>
   ```

3. **Frontier Progression:**
   - Word each question so "yes" / "ตามนี้" accepts your recommended answer.
   - Each round reshapes the tree: settled decisions push the frontier outward and unblock questions that depended on them.
   - If a question depends on an unsettled answer, leave it for a *later* round.

4. **Fact-finding vs. Decisions:**
   - Finding *facts* from the connected Roblox DataModel, snapshot, remotes, or scripts is your job — use your DEX/live inspection tools first instead of asking the user.
   - *Decisions* (UX, scope, behavior, trade-offs) belong to the user. Present clear options and let the user choose.

5. **Completion:**
   - The interview is done when the frontier is empty: every branch of the design tree is settled and no silent assumptions remain.
   - Summarize the final aligned specification clearly and confirm before writing code."#.into(),
                enabled: true,
                always_active: false,
                linked_skill_ids: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            };
            self.upsert_skill(&grill_me)?;

            let conn = self.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('default_skills_seeded_v3', 'true')
                 ON CONFLICT(key) DO UPDATE SET value_json = 'true'",
                [],
            )?;
        }

        // Auto-link roblox-gui-ux -> instance-source-ui-spec.md if both exist in DB
        let already_autolinked_v1: bool = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT value_json FROM settings WHERE key = 'default_skill_links_v1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .is_some()
        };
        if !already_autolinked_v1 {
            let all_skills = self.list_skills().unwrap_or_default();
            let gui_skill = all_skills.iter().find(|s| {
                s.id == "skill_default_roblox_gui_ux"
                    || normalize_skill_ref(&s.name) == "roblox-gui-ux"
            });
            let spec_skill = all_skills.iter().find(|s| {
                let norm = normalize_skill_ref(&s.name);
                norm == "instance-source-ui-spec"
                    || s.name.to_ascii_lowercase().contains("instance-source-ui-spec")
            });
            if let (Some(gui), Some(spec)) = (gui_skill, spec_skill) {
                if gui.id != spec.id && !gui.linked_skill_ids.contains(&spec.id) {
                    let mut updated = gui.clone();
                    updated.linked_skill_ids.push(spec.id.clone());
                    updated.updated_at = Utc::now().to_rfc3339();
                    let _ = self.upsert_skill(&updated);
                }
            }
            // Only mark complete once auto-link ran (or even if user hasn't added spec yet,
            // auto-link also detects markdown references dynamically at runtime!)
            let conn = self.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('default_skill_links_v1', 'true')
                 ON CONFLICT(key) DO UPDATE SET value_json = 'true'",
                [],
            )?;
        }
        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(s) = raw {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&s) {
                return Ok(parsed);
            }
        }
        Ok(AppSettings::default())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json],
        )?;
        Ok(())
    }

    pub fn list_chats(&self) -> Result<Vec<ChatSummary>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, title, session_code, roblox_token, provider_id, model, opencode_session_id,
                    connected, player_json, game_json, executor, connected_at, last_heartbeat_at,
                    snapshot_json, snapshot_updated_at, created_at, updated_at
             FROM chats ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], map_chat_summary)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_chat(&self, id: &str) -> Result<Option<(ChatSummary, Option<Value>)>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, title, session_code, roblox_token, provider_id, model, opencode_session_id,
                    connected, player_json, game_json, executor, connected_at, last_heartbeat_at,
                    snapshot_json, snapshot_updated_at, created_at, updated_at
             FROM chats WHERE id = ?1",
            params![id],
            |row| {
                let summary = map_chat_summary(row)?;
                let snap_str: Option<String> = row.get(13)?;
                let snap = snap_str.and_then(|s| serde_json::from_str::<Value>(&s).ok());
                Ok((summary, snap))
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn find_chat_by_token(&self, token: &str) -> Result<Option<ChatSummary>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, title, session_code, roblox_token, provider_id, model, opencode_session_id,
                    connected, player_json, game_json, executor, connected_at, last_heartbeat_at,
                    snapshot_json, snapshot_updated_at, created_at, updated_at
             FROM chats WHERE roblox_token = ?1",
            params![token],
            map_chat_summary,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn create_chat(
        &self,
        title: Option<&str>,
        provider_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<ChatSummary> {
        let now = Utc::now().to_rfc3339();
        let id = format!("chat_{}", uuid::Uuid::new_v4().simple());
        let session_code = random_prefixed_token("rbs_u_", 14);
        let roblox_token = random_prefixed_token("rbt_", 42);
        let title_str = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Roblox Chat");
        let prov = provider_id.unwrap_or("opencode");
        let mdl = model.unwrap_or("");

        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO chats (id, title, session_code, roblox_token, provider_id, model, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, title_str, session_code, roblox_token, prov, mdl, now, now],
        )?;
        drop(conn);
        Ok(self.get_chat(&id)?.expect("inserted chat").0)
    }

    pub fn update_chat_meta(
        &self,
        id: &str,
        title: Option<&str>,
        provider_id: Option<&str>,
        model: Option<&str>,
        opencode_session_id: Option<&str>,
    ) -> Result<Option<ChatSummary>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db lock");
        if let Some(t) = title {
            let clean = t.trim();
            if !clean.is_empty() {
                conn.execute(
                    "UPDATE chats SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![clean, now, id],
                )?;
            }
        }
        if let Some(p) = provider_id {
            conn.execute(
                "UPDATE chats SET provider_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![p, now, id],
            )?;
        }
        if let Some(m) = model {
            conn.execute(
                "UPDATE chats SET model = ?1, updated_at = ?2 WHERE id = ?3",
                params![m, now, id],
            )?;
        }
        if let Some(oc) = opencode_session_id {
            conn.execute(
                "UPDATE chats SET opencode_session_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![oc, now, id],
            )?;
        }
        drop(conn);
        Ok(self.get_chat(id)?.map(|(s, _)| s))
    }

    pub fn delete_chat(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute("DELETE FROM chats WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn set_chat_connected(
        &self,
        id: &str,
        player: Option<&RobloxPlayerInfo>,
        game: Option<&RobloxGameInfo>,
        executor: &str,
    ) -> Result<Option<ChatSummary>> {
        let now = Utc::now().to_rfc3339();
        let player_json = player.and_then(|p| serde_json::to_string(p).ok());
        let game_json = game.and_then(|g| serde_json::to_string(g).ok());
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE chats SET connected = 1, player_json = ?1, game_json = ?2, executor = ?3,
             connected_at = ?4, last_heartbeat_at = ?4, updated_at = ?4 WHERE id = ?5",
            params![player_json, game_json, executor, now, id],
        )?;
        drop(conn);
        Ok(self.get_chat(id)?.map(|(s, _)| s))
    }

    pub fn touch_heartbeat(&self, id: &str) -> Result<Option<String>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute(
            "UPDATE chats SET last_heartbeat_at = ?1, connected = 1 WHERE id = ?2",
            params![now, id],
        )?;
        Ok(if n > 0 { Some(now) } else { None })
    }

    pub fn disconnect_chat(&self, id: &str, rotate_token: bool) -> Result<Option<ChatSummary>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db lock");
        if rotate_token {
            let new_tok = random_prefixed_token("rbt_", 42);
            let new_code = random_prefixed_token("rbs_u_", 14);
            conn.execute(
                "UPDATE chats SET connected = 0, roblox_token = ?1, session_code = ?2, updated_at = ?3 WHERE id = ?4",
                params![new_tok, new_code, now, id],
            )?;
        } else {
            conn.execute(
                "UPDATE chats SET connected = 0, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
        }
        drop(conn);
        Ok(self.get_chat(id)?.map(|(s, _)| s))
    }

    pub fn save_snapshot(&self, chat_id: &str, snapshot: &Value) -> Result<Option<ChatSummary>> {
        let now = Utc::now().to_rfc3339();
        let snap_str = serde_json::to_string(snapshot)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE chats SET snapshot_json = ?1, snapshot_updated_at = ?2, last_heartbeat_at = ?2, updated_at = ?2 WHERE id = ?3",
            params![snap_str, now, chat_id],
        )?;
        drop(conn);
        Ok(self.get_chat(chat_id)?.map(|(s, _)| s))
    }

    pub fn list_messages(&self, chat_id: &str) -> Result<Vec<MessageRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, chat_id, role, content, attachments_json, provider_id, model, usage_json, created_at
             FROM messages WHERE chat_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![chat_id], |row| {
            let att_str: String = row.get(4)?;
            let usage_str: Option<String> = row.get(7)?;
            Ok(MessageRecord {
                id: row.get(0)?,
                chat_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                attachments: serde_json::from_str(&att_str).unwrap_or_default(),
                provider_id: row.get(5)?,
                model: row.get(6)?,
                usage: usage_str.and_then(|s| serde_json::from_str(&s).ok()),
                created_at: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn append_message(
        &self,
        chat_id: &str,
        role: &str,
        content: &str,
        attachments: &[AttachmentItem],
        provider_id: Option<&str>,
        model: Option<&str>,
        usage: Option<&Value>,
    ) -> Result<MessageRecord> {
        let now = Utc::now().to_rfc3339();
        let id = format!("msg_{}", uuid::Uuid::new_v4().simple());
        let att_json = serde_json::to_string(attachments)?;
        let usage_json = usage.and_then(|u| serde_json::to_string(u).ok());
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO messages (id, chat_id, role, content, attachments_json, provider_id, model, usage_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, chat_id, role, content, att_json, provider_id, model, usage_json, now],
        )?;
        conn.execute(
            "UPDATE chats SET updated_at = ?1 WHERE id = ?2",
            params![now, chat_id],
        )?;
        Ok(MessageRecord {
            id,
            chat_id: chat_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            attachments: attachments.to_vec(),
            provider_id: provider_id.map(str::to_string),
            model: model.map(str::to_string),
            usage: usage.cloned(),
            created_at: now,
        })
    }

    pub fn update_message(
        &self,
        id: &str,
        chat_id: &str,
        content: &str,
        usage: Option<&Value>,
    ) -> Result<Option<MessageRecord>> {
        let now = Utc::now().to_rfc3339();
        let usage_json = usage.and_then(|u| serde_json::to_string(u).ok());
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute(
            "UPDATE messages SET content = ?1, usage_json = ?2 WHERE id = ?3",
            params![content, usage_json, id],
        )?;
        if n == 0 {
            return Ok(None);
        }
        conn.execute(
            "UPDATE chats SET updated_at = ?1 WHERE id = ?2",
            params![now, chat_id],
        )?;
        conn.query_row(
            "SELECT id, chat_id, role, content, attachments_json, provider_id, model, usage_json, created_at
             FROM messages WHERE id = ?1",
            params![id],
            |row| {
                let att_str: String = row.get(4)?;
                let usage_str: Option<String> = row.get(7)?;
                Ok(MessageRecord {
                    id: row.get(0)?,
                    chat_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    attachments: serde_json::from_str(&att_str).unwrap_or_default(),
                    provider_id: row.get(5)?,
                    model: row.get(6)?,
                    usage: usage_str.and_then(|s| serde_json::from_str(&s).ok()),
                    created_at: row.get(8)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn enqueue_command(
        &self,
        chat_id: &str,
        cmd_type: &str,
        payload: Value,
    ) -> Result<RobloxCommand> {
        let now = Utc::now().to_rfc3339();
        let id = format!("cmd_{}", uuid::Uuid::new_v4().simple());
        let payload_str = serde_json::to_string(&payload)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO commands (id, chat_id, cmd_type, payload_json, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?5)",
            params![id, chat_id, cmd_type, payload_str, now],
        )?;
        Ok(RobloxCommand {
            id,
            chat_id: chat_id.to_string(),
            cmd_type: cmd_type.to_string(),
            payload,
            status: "queued".into(),
            result: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn pop_queued_commands(&self, chat_id: &str) -> Result<Vec<RobloxCommand>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, chat_id, cmd_type, payload_json, status, result_json, created_at, updated_at
             FROM commands WHERE chat_id = ?1 AND status = 'queued' ORDER BY created_at ASC LIMIT 10",
        )?;
        let rows = stmt.query_map(params![chat_id], map_command)?;
        let mut cmds = Vec::new();
        for r in rows {
            cmds.push(r?);
        }
        drop(stmt);
        for c in &mut cmds {
            conn.execute(
                "UPDATE commands SET status = 'dispatched', updated_at = ?1 WHERE id = ?2",
                params![now, c.id],
            )?;
            c.status = "dispatched".into();
            c.updated_at = now.clone();
        }
        Ok(cmds)
    }

    pub fn complete_command(
        &self,
        command_id: &str,
        ok: bool,
        result: Value,
    ) -> Result<Option<RobloxCommand>> {
        let now = Utc::now().to_rfc3339();
        let status = if ok { "done" } else { "error" };
        let res_str = serde_json::to_string(&result)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE commands SET status = ?1, result_json = ?2, updated_at = ?3 WHERE id = ?4",
            params![status, res_str, now, command_id],
        )?;
        conn.query_row(
            "SELECT id, chat_id, cmd_type, payload_json, status, result_json, created_at, updated_at
             FROM commands WHERE id = ?1",
            params![command_id],
            map_command,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_command(&self, command_id: &str) -> Result<Option<RobloxCommand>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, chat_id, cmd_type, payload_json, status, result_json, created_at, updated_at
             FROM commands WHERE id = ?1",
            params![command_id],
            map_command,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_recent_commands(&self, chat_id: &str, limit: i64) -> Result<Vec<RobloxCommand>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, chat_id, cmd_type, payload_json, status, result_json, created_at, updated_at
             FROM commands WHERE chat_id = ?1 ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![chat_id, limit], map_command)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_providers(&self) -> Result<Vec<ProviderConfig>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, base_url, api_key, default_model, models_json, enabled, created_at
             FROM providers ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], map_provider)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_provider(&self, id: &str) -> Result<Option<ProviderConfig>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, name, kind, base_url, api_key, default_model, models_json, enabled, created_at
             FROM providers WHERE id = ?1",
            params![id],
            map_provider,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn upsert_provider(&self, prov: &ProviderConfig) -> Result<ProviderConfig> {
        let models_json = serde_json::to_string(&prov.models)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO providers (id, name, kind, base_url, api_key, default_model, models_json, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               kind = excluded.kind,
               base_url = excluded.base_url,
               api_key = excluded.api_key,
               default_model = excluded.default_model,
               models_json = excluded.models_json,
               enabled = excluded.enabled",
            params![
                prov.id,
                prov.name,
                prov.kind,
                prov.base_url,
                prov.api_key,
                prov.default_model,
                models_json,
                if prov.enabled { 1 } else { 0 },
                prov.created_at
            ],
        )?;
        Ok(prov.clone())
    }

    pub fn delete_provider(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute("DELETE FROM providers WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn list_skills(&self) -> Result<Vec<SkillRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, description, content, enabled, always_active, linked_skill_ids_json, created_at, updated_at
             FROM skills ORDER BY always_active DESC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], map_skill)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_skill(&self, id: &str) -> Result<Option<SkillRecord>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, name, description, content, enabled, always_active, linked_skill_ids_json, created_at, updated_at
             FROM skills WHERE id = ?1",
            params![id],
            map_skill,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn find_skill_by_name(&self, name: &str) -> Result<Option<SkillRecord>> {
        let raw = name.trim().to_ascii_lowercase();
        let needle = normalize_skill_ref(name);
        if needle.is_empty() {
            return Ok(None);
        }
        let all = self.list_skills()?;

        // Helper: check if a disabled skill is explicitly linked from any enabled skill
        let is_reachable = |target: &SkillRecord| -> bool {
            target.enabled
                || all
                    .iter()
                    .any(|parent| parent.enabled && parent.linked_skill_ids.contains(&target.id))
        };

        // 1. Exact case-insensitive name match
        if let Some(exact) = all
            .iter()
            .find(|s| is_reachable(s) && s.name.trim().to_ascii_lowercase() == raw)
        {
            return Ok(Some(exact.clone()));
        }
        // 2. Normalized ref match (handles `references/instance-source-ui-spec.md` <-> `instance-source-ui-spec.md` <-> `instance-source-ui-spec`)
        if let Some(norm_hit) = all
            .iter()
            .find(|s| is_reachable(s) && normalize_skill_ref(&s.name) == needle)
        {
            return Ok(Some(norm_hit.clone()));
        }
        // 3. Substring fallback on normalized or raw name
        Ok(all
            .iter()
            .find(|s| {
                is_reachable(s)
                    && (s.name.to_ascii_lowercase().contains(&raw)
                        || normalize_skill_ref(&s.name).contains(&needle))
            })
            .cloned())
    }

    pub fn upsert_skill(&self, skill: &SkillRecord) -> Result<SkillRecord> {
        let mut clean_links: Vec<String> = Vec::new();
        for lid in &skill.linked_skill_ids {
            let trimmed = lid.trim();
            if !trimmed.is_empty() && trimmed != skill.id && !clean_links.iter().any(|x| x == trimmed) {
                clean_links.push(trimmed.to_string());
            }
        }
        let links_json = serde_json::to_string(&clean_links)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO skills (id, name, description, content, enabled, always_active, linked_skill_ids_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               description = excluded.description,
               content = excluded.content,
               enabled = excluded.enabled,
               always_active = excluded.always_active,
               linked_skill_ids_json = excluded.linked_skill_ids_json,
               updated_at = excluded.updated_at",
            params![
                skill.id,
                skill.name,
                skill.description,
                skill.content,
                if skill.enabled { 1 } else { 0 },
                if skill.always_active { 1 } else { 0 },
                links_json,
                skill.created_at,
                skill.updated_at,
            ],
        )?;
        let mut saved = skill.clone();
        saved.linked_skill_ids = clean_links;
        Ok(saved)
    }

    pub fn delete_skill(&self, id: &str) -> Result<bool> {
        let deleted = {
            let conn = self.conn.lock().expect("db lock");
            let n = conn.execute("DELETE FROM skills WHERE id = ?1", params![id])?;
            n > 0
        };
        if deleted {
            // Scrub dangling references from remaining skills
            if let Ok(remaining) = self.list_skills() {
                for mut sk in remaining {
                    if sk.linked_skill_ids.iter().any(|lid| lid == id) {
                        sk.linked_skill_ids.retain(|lid| lid != id);
                        let _ = self.upsert_skill(&sk);
                    }
                }
            }
        }
        Ok(deleted)
    }
}

/// Normalize a skill name or markdown reference path (e.g. `references/instance-source-ui-spec.md` -> `instance-source-ui-spec`)
pub fn normalize_skill_ref(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/").to_ascii_lowercase();
    s = s.trim_matches(|c| c == '`' || c == '"' || c == '\'' || c == '(' || c == ')').to_string();
    if let Some((_, file_part)) = s.rsplit_once('/') {
        s = file_part.to_string();
    }
    if let Some(stem) = s.strip_suffix(".md") {
        s = stem.to_string();
    }
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else if c == '_' || c.is_whitespace() {
                '-'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Resolve all linked skills transitively (explicit `linked_skill_ids` + markdown filename mentions like `instance-source-ui-spec.md`)
/// with cycle protection and max depth 4. Returns only the linked dependencies (excluding the root IDs themselves).
pub fn resolve_linked_skills(root_ids: &[String], all_skills: &[SkillRecord]) -> Vec<SkillRecord> {
    use std::collections::{HashSet, VecDeque};

    let mut visited: HashSet<String> = root_ids.iter().cloned().collect();
    let mut queue: VecDeque<(String, usize)> = root_ids.iter().cloned().map(|id| (id, 0)).collect();
    let mut resolved: Vec<SkillRecord> = Vec::new();

    while let Some((cur_id, depth)) = queue.pop_front() {
        if depth >= 4 {
            continue;
        }
        let Some(cur) = all_skills.iter().find(|s| s.id == cur_id) else {
            continue;
        };

        // 1. Explicit linked_skill_ids
        let mut next_ids: Vec<String> = cur.linked_skill_ids.clone();

        // 2. Also detect explicit markdown file mentions (e.g. `references/instance-source-ui-spec.md` or `instance-source-ui-spec.md`)
        let content_lower = cur.content.to_ascii_lowercase();
        for cand in all_skills {
            if cand.id == cur.id || next_ids.contains(&cand.id) {
                continue;
            }
            let cand_name = cand.name.trim().to_ascii_lowercase();
            let cand_norm = normalize_skill_ref(&cand.name);
            let mentions_md = (cand_name.ends_with(".md") && content_lower.contains(&cand_name))
                || (cand_norm.len() >= 6 && content_lower.contains(&format!("{cand_norm}.md")));
            if mentions_md {
                next_ids.push(cand.id.clone());
            }
        }

        for nid in next_ids {
            if visited.contains(&nid) {
                continue;
            }
            if let Some(target) = all_skills.iter().find(|s| s.id == nid) {
                visited.insert(nid.clone());
                resolved.push(target.clone());
                queue.push_back((nid, depth + 1));
            }
        }
    }

    resolved
}

fn map_chat_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatSummary> {
    let player_str: Option<String> = row.get(8)?;
    let game_str: Option<String> = row.get(9)?;
    let snap_str: Option<String> = row.get(13)?;

    let (instance_count, accessible_services, total_services) = snap_str
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .map(|v| {
            let total_nodes = v["stats"]["totalNodes"].as_u64().unwrap_or(0) as usize;
            let acc = v["stats"]["accessibleServices"].as_u64().unwrap_or(0) as usize;
            let inacc = v["stats"]["inaccessibleServices"].as_u64().unwrap_or(0) as usize;
            let svcs_len = v["services"].as_array().map(|a| a.len()).unwrap_or(acc + inacc);
            (total_nodes, acc, svcs_len)
        })
        .unwrap_or((0, 0, 9));

    Ok(ChatSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        session_code: row.get(2)?,
        roblox_token: row.get(3)?,
        provider_id: row.get(4)?,
        model: row.get(5)?,
        opencode_session_id: row.get(6)?,
        connected: row.get::<_, i64>(7)? != 0,
        player: player_str.and_then(|s| serde_json::from_str(&s).ok()),
        game: game_str.and_then(|s| serde_json::from_str(&s).ok()),
        executor: row.get(10)?,
        connected_at: row.get(11)?,
        last_heartbeat_at: row.get(12)?,
        snapshot_updated_at: row.get(14)?,
        instance_count,
        accessible_services,
        total_services,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
    })
}

fn map_command(row: &rusqlite::Row<'_>) -> rusqlite::Result<RobloxCommand> {
    let payload_str: String = row.get(3)?;
    let result_str: Option<String> = row.get(5)?;
    Ok(RobloxCommand {
        id: row.get(0)?,
        chat_id: row.get(1)?,
        cmd_type: row.get(2)?,
        payload: serde_json::from_str(&payload_str).unwrap_or_else(|_| Value::Object(Default::default())),
        status: row.get(4)?,
        result: result_str.and_then(|s| serde_json::from_str(&s).ok()),
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_provider(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProviderConfig> {
    let models_str: String = row.get(6)?;
    Ok(ProviderConfig {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: row.get(2)?,
        base_url: row.get(3)?,
        api_key: row.get(4)?,
        default_model: row.get(5)?,
        models: serde_json::from_str(&models_str).unwrap_or_default(),
        enabled: row.get::<_, i64>(7)? != 0,
        created_at: row.get(8)?,
    })
}

fn map_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<SkillRecord> {
    let links_str: String = row.get(6).unwrap_or_else(|_| "[]".into());
    Ok(SkillRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        content: row.get(3)?,
        enabled: row.get::<_, i64>(4)? != 0,
        always_active: row.get::<_, i64>(5)? != 0,
        linked_skill_ids: serde_json::from_str(&links_str).unwrap_or_default(),
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}
