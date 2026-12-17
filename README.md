<div align="center">

<img src="assets/logo.jpg" width="120" alt="Ryzex DEX AI logo" style="border-radius: 24px">

# Ryzex DEX AI

**Live Roblox DataModel DEX Explorer + Multi-Provider AI & OpenCode Agent Studio.**

A fast, single-binary native desktop app for Windows built in Rust. Connect any live Roblox session over a local loopback bridge, inspect the full DataModel tree and properties in real time, and let an agentic AI with 15 built-in Roblox tools analyze, plan, and run Luau scripts alongside you.

<a href="https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe"><img src="assets/button-download.svg" alt="Download ryzex-dex-ai.exe for Windows" width="262"></a>

<sub>Windows 10 / 11 · [Release notes](https://github.com/ZixRead/ryzex-dex-ai/releases/latest) · [ภาษาไทย](README.th.md)</sub>

[![Release](https://img.shields.io/github/v/release/ZixRead/ryzex-dex-ai?label=download&color=6366F1)](https://github.com/ZixRead/ryzex-dex-ai/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-34D399)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ZixRead/ryzex-dex-ai?color=FBBF24)](https://github.com/ZixRead/ryzex-dex-ai/stargazers)
![Windows 10 / 11](https://img.shields.io/badge/Windows-10%20%2F%2011-38BDF8)
![Rust + React 19](https://img.shields.io/badge/Rust%20%2B%20React%2019-Native%20WebView2-818CF8)

<br>

<img src="assets/hero-showcase.jpg" alt="Ryzex DEX AI three-column native desktop workspace showing chat sessions, AI agent plan with Luau runner, and live DEX Explorer" width="900">

**Inspect live. Plan cleanly. Ship working Luau without guesswork.**

<a href="https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe"><img src="assets/button-download.svg" alt="Download ryzex-dex-ai.exe for Windows" width="262"></a>

</div>

---

## Why

Writing Roblox Luau scripts with a generic AI chat usually means copying instance names by hand, guessing `RemoteEvent` paths, and debugging nil errors over and over because the model cannot see your live game.

**Ryzex DEX AI** bridges your live Roblox DataModel directly into a local AI agent workspace. Each chat gets its own isolated connection token, live DEX Explorer tree, and 15 structured inspection tools — so the AI checks real paths, properties, attributes, remotes, camera modes, and UI capabilities before writing a single line of code.

- **Single native binary (~11 MB).** Rust (`tao` + `wry` WebView2 + `axum` + `rusqlite`) with the React 19 UI embedded inside. No Electron bloat, no cloud backend.
- **Bring any AI provider or OpenCode.** Works with OpenAI-compatible APIs, Anthropic Claude, Ollama, LM Studio, OpenRouter, DeepSeek, Gemini, and local **OpenCode** (`CLI` or `opencode serve`).
- **Built for long agentic runs.** Auto-retries flaky upstream streams (SSE → non-stream fallback), queues messages while busy with inline edit, and resumes interrupted runs **in-place** from saved checkpoints.
- **100% local data.** Chats, snapshots, skills, and provider configs stay on your PC in SQLite (`WAL` mode).

## Get started

1. [**Download `ryzex-dex-ai.exe`**](https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe) (or [build it yourself](#build-it-yourself)) and launch it.
2. Add an AI provider in **Settings → AI Providers** (or use **OpenCode** automatically if installed on your PC).
3. Copy the one-line Connector snippet from the top of your chat (or download the Roblox Studio Plugin `.lua`) and run it in Roblox. Your live **DEX Explorer** populates automatically — start asking the AI right away.

> Windows SmartScreen may show a warning because the binary is unsigned: click *More info → Run anyway*, or build directly from source in two commands below.

## What you get

### 15 Built-in Agent Tools (Zero-Error Live Inspection)

Instead of blindly guessing game internals or throwing nil errors in hand-written probes, the agent uses dedicated, `pcall`-hardened live tools backed by your connected Roblox bridge:

| Category | Tools | What they do |
|---|---|---|
| **Snapshot DEX** | `get_session_info`, `list_services`, `search_instances`, `inspect_instance`, `get_class_stats`, `find_nearby_instances`, `trigger_rescan` | Instant local search across the captured DataModel snapshot (up to 1,500+ nodes) with zero network round-trips. |
| **Live Runtime** | `inspect_live_path`, `inspect_live_player`, `list_live_remotes`, `inspect_live_env`, `run_luau_probe` | Safely reads live `Workspace` / `ReplicatedStorage` trees, `LocalPlayer` (`leaderstats`, `Backpack`, `Attributes`, `PlayerGui`), all `RemoteEvent`/`RemoteFunction`s, plus Camera, `GuiInset`, `UserInputService`, Teams, `Highlight`/`UIStroke`/`Drawing` capabilities, and custom probes with pre-bound `safeGet`/`safeSet`/`safeNew`/`safeDrawing`/`safeDestroy`. |
| **Agent Workflow** | `update_plan`, `list_skills`, `use_skill` | Renders a live visual checklist plan card as the agent works and loads modular Markdown skills on demand. |

### Slash Commands, Context Compaction & Linked Skills

<div align="center">
  <img src="assets/feature-workflow.jpg" alt="Ryzex DEX AI slash command palette, linked markdown skills graph, and context compaction pill" width="860">
</div>

Type **`/`** in the chat composer (or click **`/ คำสั่ง`**) to trigger commands and skills with keyboard navigation (`↑↓`, `Enter`/`Tab`, `Esc`):

- **`/compact [focus]`** — Compacts long chat history into a high-signal collapsible summary checkpoint (works across Custom Providers and resets OpenCode sessions cleanly seeded with the summary) to cut token usage and prevent upstream stream drops.
- **`/rescan`** — Triggers a fresh live Roblox DataModel scan into the DEX Explorer immediately.
- **`/grill-me`** — Relentless design-tree interview skill that stress-tests your idea in structured rounds before writing code.
- **`/ponytail`** & **`/karpathy-guidelines`** — Pre-seeded coding discipline skills (Always-On by default) for minimal, surgical, verified code with zero bloat.
- **Linked Skills (Split `.md` Specs)** — Link any parent skill to one or more reference `.md` skills (e.g., `roblox-gui-ux` → `instance-source-ui-spec.md`) in **Settings → Skills**. Calling `/skill`, pinning it, or letting the AI invoke `use_skill` automatically bundles linked references (with cycle protection and a 36k-char `use_skill` output cap) while keeping idle turns lean.

### Resilient Streaming, Queues & In-Place Resume

- **In-Place Checkpoint Resume:** If a network drop, proxy error, or app shutdown interrupts a multi-step run, click **Resume** to continue directly inside the **same assistant card** — preserving prior tool calls, plan steps, and elapsed time with no duplicate bubbles.
- **Upstream Stream Self-Healing:** Automatically retries transient upstream drops (`429` / `5xx` / `"The upstream service could not complete this stream."`) up to 4 times with exponential backoff and SSE → non-stream fallback.
- **Message Queue & Multimodal Input:** Keep typing while the AI works — queued messages auto-send in order and can be edited or reordered inline. Paste screenshots directly (`Ctrl+V`) or attach `.lua`/`.luau` files (up to 40 MB body limit with automatic client-side image compression).

## Architecture

```mermaid
flowchart LR
  subgraph Desktop["Ryzex DEX AI (Single Native Rust Binary)"]
    UI["WebView2 UI\nReact 19 + Tailwind v4"]
    API["Embedded Axum Server\n127.0.0.1:18840 · SSE"]
    Agent["Agent Loop\n15 Tools · Skills · /compact"]
    DB[("SQLite WAL\n%LOCALAPPDATA%\\ryzex-dex-ai")]
  end

  LLM["AI Providers / OpenCode\nOpenAI · Claude · Ollama · CLI"]
  RBX["Roblox Client / Studio\nPer-Chat Connector (rbt_ token)"]

  UI <-->|"Loopback + Bearer + SSE"| API
  API <--> DB
  API <--> Agent
  Agent <-->|"Stream / Tools"| LLM
  RBX <-->|"HTTP JSON Poll (2s) & Heartbeat (15s)"| API
```

## Security and privacy

- **Loopback-only API:** The embedded Axum server binds to `127.0.0.1` and enforces a random 256-bit per-session Bearer token plus loopback `Host`/`Origin` checks on all desktop API routes.
- **Per-chat isolated bridge tokens:** Every chat generates its own `rbt_...` token. Clicking **Disconnect** immediately rotates the token so the old script receives `401 Unauthorized`.
- **Single-instance connector guard:** Re-running a connector script cleanly stops any previous loop for that chat token (`__RYZEX_DEX_AI_CONN_<token>`).
- **Local storage with automatic migration:** Data lives in `%LOCALAPPDATA%\ryzex-dex-ai\ryzex_dex_ai.db`. Upgrading from legacy `roblox-dex-ai` automatically migrates your existing chats, providers, prompts, and skills on first launch.

## Build it yourself

Requires **Node.js 20+** and **Rust 1.80+** on Windows 10/11:

```powershell
# 1. Build the embedded React frontend
cd web
npm install
npm run check
npm run build

# 2. Build the single-file native release binary
cd ..
cargo build --release
.\target\release\ryzex-dex-ai.exe
```

Optional headless mode (HTTP/SSE API without opening a native window):

```powershell
.\target\release\ryzex-dex-ai.exe --headless-port 18840
```

### Tests

```powershell
cargo test
```

10 automated integration tests cover the full Roblox bridge contract (loader, connect, snapshot, execute, result, 2.6 MB image upload), custom provider tool calling & UTF-8 streaming, empty-SSE non-stream fallback, transient upstream stream auto-retry, think-block & scratchpad filtering, `/compact` history windowing, `/skill` slash parsing, cycle-safe linked skill bundling, and legacy DB auto-migration.

## Questions people ask

**Does Ryzex DEX AI require a paid subscription or cloud account?**
No. It runs 100% locally on your Windows PC. Connect your own API key (OpenRouter, DeepSeek, Anthropic, Gemini, OpenAI, etc.), a local Ollama / LM Studio server, or your local OpenCode CLI.

**Why split long skills into two `.md` files and link them?**
Keeping a large specification (e.g. a 14 KB workflow + 11 KB UI spec) split and linked via **Linked Skills** means normal chats stay cheap and fast, while invoking `/roblox-gui-ux` or `use_skill` automatically loads both files together with zero truncation.

**Will my old chats and skills survive upgrading from `roblox-dex-ai`?**
Yes. On first startup, `ryzex-dex-ai.exe` checks `%LOCALAPPDATA%\roblox-dex-ai\roblox_dex_ai.db` and copies your database automatically into `%LOCALAPPDATA%\ryzex-dex-ai\ryzex_dex_ai.db`.

## License

[MIT](LICENSE) © 2026 [ZixRead](https://github.com/ZixRead)
