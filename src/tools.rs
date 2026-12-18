use crate::state::AppState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub title: String,
    pub status: String, // "pending" | "in_progress" | "done" | "skipped" | "failed"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolExecutionRecord {
    pub id: String,
    pub name: String,
    pub running_label: String,
    pub done_label: String,
    pub arguments: Value,
    pub ok: bool,
    pub summary: String,
    pub output: Value,
    pub duration_ms: u64,
}

pub fn describe_tool_action(name: &str, args: &Value) -> (String, String) {
    match name {
        "get_session_info" => (
            "Checking Roblox session info".into(),
            "Checked Roblox session info".into(),
        ),
        "list_services" => (
            "Listing DataModel services".into(),
            "Listed DataModel services".into(),
        ),
        "search_instances" => {
            let mut parts = Vec::new();
            if let Some(q) = args["query"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(format!("\"{q}\""));
            }
            if let Some(c) = args["class_name"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(format!("[{c}]"));
            }
            if let Some(s) = args["service"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(format!("in {s}"));
            }
            let suffix = if parts.is_empty() {
                "DataModel instances".to_string()
            } else {
                parts.join(" ")
            };
            (format!("Searching {suffix}"), format!("Searched {suffix}"))
        }
        "inspect_instance" => {
            let path = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("instance");
            (format!("Inspecting {path}"), format!("Inspected {path}"))
        }
        "get_class_stats" => {
            let scope = args["service"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("all services");
            (
                format!("Analyzing class stats ({scope})"),
                format!("Analyzed class stats ({scope})"),
            )
        }
        "find_nearby_instances" => {
            let x = args["x"].as_f64().unwrap_or(0.0);
            let y = args["y"].as_f64().unwrap_or(0.0);
            let z = args["z"].as_f64().unwrap_or(0.0);
            (
                format!("Finding instances near ({x:.0}, {y:.0}, {z:.0})"),
                format!("Found instances near ({x:.0}, {y:.0}, {z:.0})"),
            )
        }
        "trigger_rescan" => (
            "Rescanning Roblox DataModel".into(),
            "Rescanned Roblox DataModel".into(),
        ),
        "run_luau_probe" => {
            let reason = args["reason"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(r) = reason {
                let short = if r.chars().count() > 72 {
                    let cut: String = r.chars().take(72).collect();
                    format!("{cut}...")
                } else {
                    r.to_string()
                };
                (format!("Running {short}"), format!("Ran {short}"))
            } else {
                (
                    "Running live Luau probe".into(),
                    "Ran live Luau probe".into(),
                )
            }
        }
        "inspect_live_path" => {
            let path = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Workspace");
            (
                format!("Inspecting live {path}"),
                format!("Inspected live {path}"),
            )
        }
        "inspect_live_player" => (
            "Inspecting live player state (tools, stats, attributes, GUI)".into(),
            "Inspected live player state".into(),
        ),
        "list_live_remotes" => {
            let svc = args["service"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("all services");
            (
                format!("Listing live remotes ({svc})"),
                format!("Listed live remotes ({svc})"),
            )
        }
        "inspect_live_env" => (
            "Inspecting live camera, input, teams & runtime capabilities".into(),
            "Inspected live camera, input, teams & runtime capabilities".into(),
        ),
        "list_skills" => (
            "Listing installed skills".into(),
            "Listed installed skills".into(),
        ),
        "use_skill" => {
            let sname = args["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("skill");
            (
                format!("Loading skill: {sname}"),
                format!("Loaded skill: {sname}"),
            )
        }
        "update_plan" => (
            "Updating task plan".into(),
            "Updated task plan".into(),
        ),
        "list_workspace_files" => {
            let sub = args["subpath"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("workspace");
            (
                format!("Listing files in {sub}"),
                format!("Listed files in {sub}"),
            )
        }
        "read_workspace_file" => {
            let p = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("file");
            (format!("Reading {p}"), format!("Read {p}"))
        }
        "write_workspace_file" => {
            let p = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("file");
            (
                format!("Waiting for approval to write {p}"),
                format!("Wrote {p}"),
            )
        }
        "edit_workspace_file" => {
            let p = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("file");
            (
                format!("Waiting for approval to edit {p}"),
                format!("Edited {p}"),
            )
        }
        "create_workspace_folder" => {
            let p = args["path"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("folder");
            (
                format!("Waiting for approval to create folder {p}"),
                format!("Created folder {p}"),
            )
        }
        "web_search" => {
            let q = args["query"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("web");
            let short = if q.chars().count() > 56 {
                let cut: String = q.chars().take(56).collect();
                format!("{cut}...")
            } else {
                q.to_string()
            };
            (
                format!("Searching web for \"{short}\""),
                format!("Searched web for \"{short}\""),
            )
        }
        "fetch_webpage" => {
            let u = args["url"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("webpage");
            let short = if u.chars().count() > 56 {
                let cut: String = u.chars().take(56).collect();
                format!("{cut}...")
            } else {
                u.to_string()
            };
            (
                format!("Reading webpage {short}"),
                format!("Read webpage {short}"),
            )
        }
        other => (format!("Running {other}"), format!("Ran {other}")),
    }
}

pub fn tool_definitions_openai() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "get_session_info",
                "description": "Get current Roblox connection status, game metadata (name, PlaceId, GameId, creator), connected player info, and DataModel snapshot statistics.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_services",
                "description": "List all scanned Roblox DataModel services (Workspace, Players, Lighting, ReplicatedStorage, etc.) with accessibility, child counts, and top-level child names/classes.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_instances",
                "description": "Search the full captured Roblox DataModel snapshot by instance name/path substring, ClassName, and/or Service name. Use this to find Map zones, Models, Folders, Parts, RemoteEvents, Scripts, SpawnLocations, Prompts, etc.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Case-insensitive substring to match against instance name or full path"
                        },
                        "class_name": {
                            "type": "string",
                            "description": "Case-insensitive ClassName filter (e.g. 'Model', 'Folder', 'RemoteEvent', 'SpawnLocation', 'ProximityPrompt', 'ModuleScript', 'Part')"
                        },
                        "service": {
                            "type": "string",
                            "description": "Optional service name to restrict search (e.g. 'Workspace', 'ReplicatedStorage')"
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of results to return (default 40, max 100)"
                        }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "inspect_instance",
                "description": "Inspect a specific Roblox instance by path (e.g. 'game.Workspace.Map' or 'Workspace.Map') to view all captured properties (Position, Size, CFrame, Color, Material, Transparency, Anchored, CanCollide) and its child subtree.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Exact or case-insensitive instance path such as 'game.Workspace.Map' or 'Workspace'"
                        },
                        "depth": {
                            "type": "integer",
                            "description": "How many child levels to include (default 2, max 4)"
                        },
                        "max_children": {
                            "type": "integer",
                            "description": "Maximum total child entries to include (default 60, max 150)"
                        }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_class_stats",
                "description": "Compute a breakdown of all Roblox ClassNames in the snapshot (or inside a specific service), plus sample paths for key gameplay/map classes (Models, Folders, RemoteEvents, Scripts, SpawnLocations, ProximityPrompts, Tools).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "service": {
                            "type": "string",
                            "description": "Optional service name (e.g. 'Workspace', 'ReplicatedStorage')"
                        }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "find_nearby_instances",
                "description": "Find instances in the snapshot closest to a 3D world position (x, y, z) within a given radius. Useful for analyzing map zones, landmarks, and spatial clusters.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "number", "description": "World X coordinate" },
                        "y": { "type": "number", "description": "World Y coordinate" },
                        "z": { "type": "number", "description": "World Z coordinate" },
                        "radius": { "type": "number", "description": "Search radius in studs (default 150)" },
                        "class_name": { "type": "string", "description": "Optional ClassName filter" },
                        "limit": { "type": "integer", "description": "Max results (default 30, max 80)" }
                    },
                    "required": ["x", "y", "z"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "trigger_rescan",
                "description": "Request a fresh live DataModel DEX scan from the connected Roblox session and wait for the updated snapshot to arrive.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "max_depth": { "type": "integer", "description": "Scan depth 1-8 (default 3)" },
                        "max_nodes": { "type": "integer", "description": "Max nodes 50-1200 (default 300)" }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "inspect_live_path",
                "description": "Safely inspect any live path directly in the connected Roblox game (works even for services truncated in the DEX snapshot, like ReplicatedStorage, StarterGui, Workspace.Map, Workspace.Plots). Returns children, classes, positions, sizes, attributes, ValueBase values, ProximityPrompt texts, and TextLabel texts with zero script errors.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Instance path such as 'ReplicatedStorage', 'Workspace.Map', 'Workspace.Plots', 'StarterGui', 'Players'"
                        },
                        "max_depth": {
                            "type": "integer",
                            "description": "Depth to traverse (1-4, default 2)"
                        },
                        "max_items": {
                            "type": "integer",
                            "description": "Max items to return (default 150, max 350)"
                        },
                        "class_filter": {
                            "type": "string",
                            "description": "Optional ClassName substring filter (e.g. 'ProximityPrompt', 'Model', 'RemoteEvent', 'TextLabel')"
                        }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "inspect_live_player",
                "description": "Safely inspect the connected Roblox LocalPlayer (or named player) live: UserId, Attributes, leaderstats, Backpack tools & values, Character position/Humanoid/equipped tools, and PlayerGui ScreenGuis. Always prefer this over writing custom Luau to inspect player state.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "player_name": {
                            "type": "string",
                            "description": "Optional player username (defaults to LocalPlayer)"
                        }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_live_remotes",
                "description": "Safely list all live RemoteEvent, RemoteFunction, UnreliableRemoteEvent, and BindableEvent instances directly from the connected Roblox game. Always prefer this over writing custom Luau to find remotes.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "service": {
                            "type": "string",
                            "description": "Optional service name (e.g. 'ReplicatedStorage', 'Workspace'); omit to scan ReplicatedStorage, Workspace, ReplicatedFirst, and StarterGui"
                        },
                        "filter": {
                            "type": "string",
                            "description": "Optional case-insensitive substring filter on remote name or path"
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Max remotes to return (default 150, max 400)"
                        }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_plan",
                "description": "Show and update a live visual checklist plan for the user on multi-step tasks (3-8 short steps). Call at the start with step 1 marked 'in_progress' and remaining steps 'pending', update as you progress ('done' -> next 'in_progress'), and mark every step 'done' before your final reply. Always send the full ordered list.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "steps": {
                            "type": "array",
                            "description": "Full ordered list of 1-10 steps",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "title": {
                                        "type": "string",
                                        "description": "Short imperative step title (2-8 words, Thai or English matching user)"
                                    },
                                    "status": {
                                        "type": "string",
                                        "enum": ["pending", "in_progress", "done", "skipped", "failed"]
                                    }
                                },
                                "required": ["title", "status"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["steps"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_skills",
                "description": "List all enabled user skills installed in this workspace (name, description, and whether always_active).",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "use_skill",
                "description": "Load the full instructions/workflow of an installed skill by name (or reference path like 'references/instance-source-ui-spec.md'). Automatically includes any linked reference skills by default.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": {
                            "type": "string",
                            "description": "Exact or partial name (or .md reference path) of the skill to load"
                        },
                        "include_linked": {
                            "type": "boolean",
                            "description": "Whether to also bundle linked reference skills in the same response (default true)"
                        }
                    },
                    "required": ["name"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "inspect_live_env",
                "description": "Safely inspect live Roblox client environment with ZERO script errors: CurrentCamera (ViewportSize, CameraType, FieldOfView, CFrame, WorldToViewportPoint vs WorldToScreenPoint), GuiService:GetGuiInset(), UserInputService (MouseBehavior, MouseIconEnabled, TouchEnabled, KeyboardEnabled), Teams & players summary (team, character/humanoid presence, partNames, attributes), UI/Rendering capabilities (Highlight+Adornee, UIStroke, UICorner, BillboardGui, ScreenGui mountable containers gethui/CoreGui/PlayerGui, Drawing.new types Square/Line/Text/Circle/Quad/Triangle), and executor/runtime functions (fireproximityprompt, fireclickdetector, firetouchinterest, cloneref, readfile, writefile, mousemoverel, identifyexecutor). ALWAYS use this instead of writing custom run_luau_probe scripts to test Highlight, Adornee, UIStroke, Drawing, GUI containers, Camera, Input, or Teams.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "run_luau_probe",
                "description": "Run a custom diagnostic Luau snippet in the connected Roblox session ONLY when inspect_live_path / inspect_live_player / list_live_remotes / inspect_live_env cannot answer the question. Do NOT use this to test Highlight, Adornee, UIStroke, BillboardGui, Drawing.new, GUI containers, Camera, or Teams — inspect_live_env ALREADY tests all of those safely. Pre-bound globals: HttpService, Players, Workspace (WS), ReplicatedStorage (RS), ReplicatedFirst (RF), Lighting, StarterGui (SG), StarterPack, StarterPlayer, SoundService, RunService, CollectionService (CS), UserInputService (UIS), GuiService (GS), Teams, TweenService (TS), ContextActionService (CAS), MarketplaceService (MPS), CoreGui (CG), LocalPlayer (LP), Camera, all PascalCase Roblox services (auto-resolved), plus safe helpers: print/warn/add/log/emit, safeGet(obj,key,def), safeSet(obj,key,val), safeCall(obj,method,...), safeNew(className,props), safeDrawing(drawType,props), safeDestroy(obj). ALWAYS check `if obj then` before indexing any return value from Instance.new/Drawing.new/FindFirstChild/pcall.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "code": {
                            "type": "string",
                            "description": "Self-contained Luau code (must not call undefined functions; wrap optional property access in pcall)"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Short explanation of what this probe checks"
                        }
                    },
                    "required": ["code"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_workspace_files",
                "description": "List files and folders inside the local workspace directory linked to this chat (read-only, no approval needed).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "subpath": {
                            "type": "string",
                            "description": "Optional relative subfolder inside the linked workspace"
                        },
                        "max_depth": {
                            "type": "integer",
                            "description": "Max folder depth 1-5 (default 3)"
                        }
                    },
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_workspace_file",
                "description": "Read a text/script file (.lua, .luau, .json, .md, etc.) inside the linked local workspace directory (read-only, no approval needed).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Relative file path inside the linked workspace"
                        },
                        "start_line": {
                            "type": "integer",
                            "description": "Optional 1-based start line"
                        },
                        "end_line": {
                            "type": "integer",
                            "description": "Optional 1-based end line (inclusive)"
                        }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "write_workspace_file",
                "description": "Create or overwrite a script/file on the user's disk outside the chat. Automatically triggers an interactive approval card for the user (allowing them to approve, pick a folder, trust the linked folder, or deny) unless auto-write is enabled for the linked workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Relative filename or path (e.g. 'scripts/auto_farm.luau' or 'hub.lua')"
                        },
                        "content": {
                            "type": "string",
                            "description": "Full text content to write to the file"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Short explanation shown to the user in the approval prompt"
                        },
                        "create_dirs": {
                            "type": "boolean",
                            "description": "Create missing parent subdirectories if needed (default true)"
                        }
                    },
                    "required": ["path", "content"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "edit_workspace_file",
                "description": "Replace an exact text snippet inside an existing file in the linked workspace, showing a unified diff in the user's approval prompt before saving.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Relative path to the existing file"
                        },
                        "target": {
                            "type": "string",
                            "description": "Exact existing snippet to replace"
                        },
                        "replacement": {
                            "type": "string",
                            "description": "Replacement text"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Short explanation shown to the user in the approval prompt"
                        }
                    },
                    "required": ["path", "target", "replacement"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_workspace_folder",
                "description": "Create a new folder inside the workspace (triggers user approval prompt unless auto-write is enabled).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Relative folder path to create (e.g. 'modules/ui')"
                        },
                        "reason": {
                            "type": "string",
                            "description": "Short explanation shown to the user in the approval prompt"
                        }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "Search the public web for Roblox game mechanics, PlaceId info, executor compatibility/UNC quirks, Luau API docs, or unfamiliar scripts/errors when local snapshot/runtime data is not enough.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Search query keywords (English or Thai)"
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Number of results to return, 1-8 (default 5)"
                        },
                        "site": {
                            "type": "string",
                            "description": "Optional domain filter (e.g. 'create.roblox.com', 'devforum.roblox.com', 'github.com')"
                        }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "fetch_webpage",
                "description": "Fetch and read readable text content from a public http/https webpage (e.g. a URL returned by web_search, documentation page, or raw script/wiki page).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {
                            "type": "string",
                            "description": "Public http:// or https:// URL to read"
                        },
                        "max_chars": {
                            "type": "integer",
                            "description": "Maximum characters to return, 500-20000 (default 10000)"
                        }
                    },
                    "required": ["url"],
                    "additionalProperties": false
                }
            }
        }),
    ]
}

pub fn tool_definitions_anthropic() -> Vec<Value> {
    tool_definitions_openai()
        .into_iter()
        .map(|t| {
            let f = &t["function"];
            json!({
                "name": f["name"],
                "description": f["description"],
                "input_schema": f["parameters"],
            })
        })
        .collect()
}

pub async fn execute_tool(
    state: &AppState,
    chat_id: &str,
    req: &ToolCallRequest,
    cancel: CancellationToken,
) -> ToolExecutionRecord {
    let started = Instant::now();
    let args = &req.arguments;

    let (ok, summary, output) = match req.name.as_str() {
        "get_session_info" => tool_get_session_info(state, chat_id),
        "list_services" => tool_list_services(state, chat_id),
        "search_instances" => tool_search_instances(state, chat_id, args),
        "inspect_instance" => tool_inspect_instance(state, chat_id, args),
        "get_class_stats" => tool_get_class_stats(state, chat_id, args),
        "find_nearby_instances" => tool_find_nearby_instances(state, chat_id, args),
        "trigger_rescan" => tool_trigger_rescan(state, chat_id, args, cancel).await,
        "inspect_live_path" => tool_inspect_live_path(state, chat_id, args, cancel).await,
        "inspect_live_player" => tool_inspect_live_player(state, chat_id, args, cancel).await,
        "list_live_remotes" => tool_list_live_remotes(state, chat_id, args, cancel).await,
        "inspect_live_env" => tool_inspect_live_env(state, chat_id, cancel).await,
        "list_skills" => tool_list_skills(state),
        "use_skill" => tool_use_skill(state, args),
        "update_plan" => tool_update_plan(args),
        "run_luau_probe" => tool_run_luau_probe(state, chat_id, args, cancel).await,
        "list_workspace_files" => tool_list_workspace_files(state, chat_id, args),
        "read_workspace_file" => tool_read_workspace_file(state, chat_id, args),
        "write_workspace_file" => {
            let path = args["path"].as_str().unwrap_or("").trim();
            let content = args["content"].as_str().unwrap_or("");
            let reason = args["reason"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("บันทึกสคริปต์ลงไฟล์");
            let create_dirs = args["create_dirs"].as_bool().unwrap_or(true);
            crate::workspace_fs::execute_write_file_tool(
                state,
                chat_id,
                &req.id,
                path,
                content,
                reason,
                create_dirs,
                cancel,
            )
            .await
        }
        "edit_workspace_file" => {
            let path = args["path"].as_str().unwrap_or("").trim();
            let target = args["target"].as_str().unwrap_or("");
            let replacement = args["replacement"].as_str().unwrap_or("");
            let reason = args["reason"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("แก้ไขไฟล์ในโฟลเดอร์งาน");
            crate::workspace_fs::execute_edit_file_tool(
                state,
                chat_id,
                &req.id,
                path,
                target,
                replacement,
                reason,
                cancel,
            )
            .await
        }
        "create_workspace_folder" => {
            let path = args["path"].as_str().unwrap_or("").trim();
            let reason = args["reason"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("สร้างโฟลเดอร์ใหม่");
            crate::workspace_fs::execute_create_folder_tool(
                state, chat_id, &req.id, path, reason, cancel,
            )
            .await
        }
        "web_search" => crate::web_tools::execute_web_search(args).await,
        "fetch_webpage" => crate::web_tools::execute_fetch_webpage(args).await,
        other => (
            false,
            format!("ไม่รู้จัก tool '{other}'"),
            json!({ "ok": false, "error": format!("unknown tool: {other}") }),
        ),
    };

    let (running_label, done_label) = describe_tool_action(&req.name, args);

    ToolExecutionRecord {
        id: req.id.clone(),
        name: req.name.clone(),
        running_label,
        done_label,
        arguments: req.arguments.clone(),
        ok,
        summary,
        output,
        duration_ms: started.elapsed().as_millis() as u64,
    }
}

pub fn parse_plan_steps(args: &Value) -> Vec<PlanStep> {
    let Some(arr) = args["steps"].as_array() else {
        return Vec::new();
    };
    arr.iter()
        .take(12)
        .filter_map(|item| {
            let title = item["title"].as_str()?.trim();
            if title.is_empty() {
                return None;
            }
            let raw_status = item["status"].as_str().unwrap_or("pending").trim();
            let status = match raw_status {
                "pending" | "in_progress" | "done" | "skipped" | "failed" => raw_status,
                _ => "pending",
            };
            Some(PlanStep {
                title: title.to_string(),
                status: status.to_string(),
            })
        })
        .collect()
}

fn tool_update_plan(args: &Value) -> (bool, String, Value) {
    let steps = parse_plan_steps(args);
    if steps.is_empty() {
        return (
            false,
            "ต้องส่งรายการ steps อย่างน้อย 1 ขั้น".into(),
            json!({ "ok": false, "error": "empty_steps" }),
        );
    }
    let done = steps.iter().filter(|s| s.status == "done").count();
    let summary = format!("อัปเดตแผนงาน ({done}/{} ขั้นเสร็จแล้ว)", steps.len());
    (true, summary, json!({ "ok": true, "steps": steps }))
}

fn tool_list_skills(state: &AppState) -> (bool, String, Value) {
    let all = state.store.list_skills().unwrap_or_default();
    let skills: Vec<Value> = all
        .iter()
        .filter(|s| s.enabled)
        .map(|s| {
            let linked_names: Vec<String> =
                crate::store::resolve_linked_skills(&[s.id.clone()], &all)
                    .into_iter()
                    .map(|l| l.name)
                    .collect();
            json!({
                "name": s.name,
                "description": s.description,
                "always_active": s.always_active,
                "linked_skills": linked_names,
            })
        })
        .collect();
    let summary = format!("พบ {} สกิลที่เปิดใช้งาน", skills.len());
    (true, summary, json!({ "count": skills.len(), "skills": skills }))
}

fn tool_use_skill(state: &AppState, args: &Value) -> (bool, String, Value) {
    let name = args["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return (false, "ต้องระบุชื่อสกิล".into(), json!({ "error": "missing_name" }));
    }
    let include_linked = args["include_linked"].as_bool().unwrap_or(true);
    match state.store.find_skill_by_name(name) {
        Ok(Some(skill)) => {
            let all = state.store.list_skills().unwrap_or_default();
            let resolved_links = if include_linked {
                crate::store::resolve_linked_skills(&[skill.id.clone()], &all)
            } else {
                Vec::new()
            };

            let mut budget_chars: usize = 33_000usize.saturating_sub(skill.content.chars().count());
            let mut bundled_links: Vec<Value> = Vec::new();
            let mut deferred_links: Vec<String> = Vec::new();
            let mut loaded_names: Vec<String> = Vec::new();

            for link in &resolved_links {
                let len = link.content.chars().count();
                if len <= budget_chars {
                    budget_chars = budget_chars.saturating_sub(len);
                    loaded_names.push(link.name.clone());
                    bundled_links.push(json!({
                        "name": link.name,
                        "description": link.description,
                        "instructions": link.content,
                    }));
                } else {
                    deferred_links.push(link.name.clone());
                }
            }

            let summary = if loaded_names.is_empty() {
                format!("โหลดสกิล '{}' แล้ว", skill.name)
            } else {
                format!(
                    "โหลดสกิล '{}' (+ เชื่อมต่อ {}) แล้ว",
                    skill.name,
                    loaded_names.join(", ")
                )
            };

            let mut payload = json!({
                "ok": true,
                "name": skill.name,
                "description": skill.description,
                "instructions": skill.content,
            });
            if !bundled_links.is_empty() {
                payload["linked_skills"] = Value::Array(bundled_links);
            }
            if !deferred_links.is_empty() {
                payload["additional_linked_skills_to_load"] = json!(deferred_links);
            }
            (true, summary, payload)
        }
        Ok(None) => (
            false,
            format!("ไม่พบสกิล '{name}' ที่เปิดใช้งาน"),
            json!({ "ok": false, "error": "skill_not_found", "name": name }),
        ),
        Err(e) => (false, format!("อ่านสกิลไม่สำเร็จ: {e}"), json!({ "error": e.to_string() })),
    }
}

fn load_chat_and_snapshot(state: &AppState, chat_id: &str) -> Result<(crate::models::ChatSummary, Option<Value>), String> {
    match state.store.get_chat(chat_id) {
        Ok(Some(pair)) => Ok(pair),
        Ok(None) => Err("chat_not_found".into()),
        Err(e) => Err(e.to_string()),
    }
}

fn heartbeat_age_secs(last_heartbeat_at: Option<&str>) -> Option<i64> {
    let raw = last_heartbeat_at?;
    let parsed = chrono::DateTime::parse_from_rfc3339(raw).ok()?;
    let age = chrono::Utc::now()
        .signed_duration_since(parsed.with_timezone(&chrono::Utc))
        .num_seconds();
    Some(age.max(0))
}

const STALE_BRIDGE_SECS: i64 = 45;

fn tool_get_session_info(state: &AppState, chat_id: &str) -> (bool, String, Value) {
    let Ok((chat, snapshot)) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ไม่พบแชทนี้".into(), json!({ "error": "chat_not_found" }));
    };
    let stats = snapshot.as_ref().and_then(|s| s.get("stats")).cloned();
    let services_count = snapshot
        .as_ref()
        .and_then(|s| s["services"].as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let hb_age = heartbeat_age_secs(chat.last_heartbeat_at.as_deref());
    let bridge_live = chat.connected && hb_age.map(|s| s <= STALE_BRIDGE_SECS).unwrap_or(false);
    let game_name = chat.game.as_ref().map(|g| g.name.as_str()).filter(|s| !s.is_empty()).unwrap_or("Roblox");
    let exec_label = if chat.executor.trim().is_empty() {
        "ไม่ทราบตัวรัน"
    } else {
        chat.executor.trim()
    };
    let game_url = chat
        .game
        .as_ref()
        .and_then(|g| g.place_id.trim().parse::<u64>().ok())
        .filter(|&pid| pid > 0)
        .map(|pid| format!("https://www.roblox.com/games/{pid}"));
    let summary = if bridge_live {
        format!(
            "เชื่อมต่ออยู่: {} · ตัวรัน {} ({} nodes)",
            game_name,
            exec_label,
            chat.instance_count
        )
    } else if chat.connected {
        format!(
            "สัญญาณ Roblox ขาดไป {} วินาทีแล้ว ({} · ตัวรัน {} · ใช้ Snapshot เดิมได้ {} nodes)",
            hb_age.unwrap_or(0),
            game_name,
            exec_label,
            chat.instance_count
        )
    } else {
        "ยังไม่ได้เชื่อมต่อ Roblox".into()
    };
    (
        true,
        summary,
        json!({
            "connected": chat.connected,
            "bridge_live": bridge_live,
            "heartbeat_age_seconds": hb_age,
            "session_code": chat.session_code,
            "executor": chat.executor,
            "game_url": game_url,
            "connected_at": chat.connected_at,
            "last_heartbeat_at": chat.last_heartbeat_at,
            "snapshot_updated_at": chat.snapshot_updated_at,
            "player": chat.player,
            "game": chat.game,
            "has_snapshot": snapshot.is_some(),
            "services_scanned": services_count,
            "snapshot_stats": stats,
        }),
    )
}

fn tool_list_services(state: &AppState, chat_id: &str) -> (bool, String, Value) {
    let Ok((_, Some(snapshot))) = load_chat_and_snapshot(state, chat_id) else {
        return (
            false,
            "ยังไม่มี DEX Snapshot".into(),
            json!({ "error": "no_snapshot", "hint": "Call trigger_rescan if connected, or ask user to connect Roblox first." }),
        );
    };

    let mut services_out = Vec::new();
    if let Some(svcs) = snapshot["services"].as_array() {
        for svc in svcs {
            let kids = svc["children"].as_array();
            let top_children: Vec<Value> = kids
                .map(|arr| {
                    arr.iter()
                        .take(30)
                        .map(|c| {
                            json!({
                                "name": c["name"],
                                "className": c["className"],
                                "path": c["path"],
                                "childCount": c["childCount"],
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            services_out.push(json!({
                "name": svc["name"],
                "path": svc["path"],
                "accessible": svc["accessible"],
                "truncated": svc["truncated"].as_bool().unwrap_or(false),
                "capturedChildrenCount": kids.map(|a| a.len()).unwrap_or(0),
                "topChildren": top_children,
            }));
        }
    }

    let summary = format!(
        "พบ {} services (totalNodes={}, truncated={})",
        services_out.len(),
        snapshot["stats"]["totalNodes"].as_u64().unwrap_or(0),
        snapshot["stats"]["truncated"].as_bool().unwrap_or(false)
    );
    (
        true,
        summary,
        json!({
            "stats": snapshot["stats"],
            "services": services_out,
        }),
    )
}

fn tool_search_instances(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Ok((_, Some(snapshot))) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ยังไม่มี DEX Snapshot".into(), json!({ "error": "no_snapshot" }));
    };

    let query = args["query"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let class_filter = args["class_name"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let service_filter = args["service"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let limit = args["limit"].as_u64().unwrap_or(40).clamp(1, 100) as usize;

    let mut matches = Vec::new();
    let mut total_matched = 0usize;

    if let Some(svcs) = snapshot["services"].as_array() {
        for svc in svcs {
            let svc_name = svc["name"].as_str().unwrap_or("");
            if !service_filter.is_empty() && !svc_name.to_ascii_lowercase().contains(&service_filter) {
                continue;
            }
            if let Some(children) = svc["children"].as_array() {
                for child in children {
                    search_node_recursive(
                        child,
                        &query,
                        &class_filter,
                        limit,
                        &mut total_matched,
                        &mut matches,
                    );
                }
            }
        }
    }

    let summary = format!("พบ {} รายการ (แสดง {})", total_matched, matches.len());
    let snap_truncated = snapshot["stats"]["truncated"].as_bool().unwrap_or(false);
    let snap_nodes = snapshot["stats"]["totalNodes"].as_u64().unwrap_or(0);
    (
        true,
        summary,
        json!({
            "query": args["query"],
            "class_name": args["class_name"],
            "service": args["service"],
            "total_matched": total_matched,
            "returned": matches.len(),
            "snapshot_total_nodes": snap_nodes,
            "snapshot_truncated": snap_truncated,
            "matches": matches,
        }),
    )
}

fn search_node_recursive(
    node: &Value,
    query: &str,
    class_filter: &str,
    limit: usize,
    total_matched: &mut usize,
    out: &mut Vec<Value>,
) {
    let name = node["name"].as_str().unwrap_or("");
    let path = node["path"].as_str().unwrap_or("");
    let cls = node["className"].as_str().unwrap_or("");

    let query_ok = query.is_empty()
        || name.to_ascii_lowercase().contains(query)
        || path.to_ascii_lowercase().contains(query);
    let class_ok =
        class_filter.is_empty() || cls.to_ascii_lowercase().contains(class_filter);

    if query_ok && class_ok {
        *total_matched += 1;
        if out.len() < limit {
            let mut item = json!({
                "name": name,
                "className": cls,
                "path": path,
                "childCount": node["childCount"],
            });
            if let Some(pos) = node["properties"].get("Position") {
                item["position"] = pos.clone();
            }
            if let Some(size) = node["properties"].get("Size") {
                item["size"] = size.clone();
            }
            out.push(item);
        }
    }

    if let Some(children) = node["children"].as_array() {
        for c in children {
            search_node_recursive(c, query, class_filter, limit, total_matched, out);
        }
    }
}

fn tool_inspect_instance(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Ok((_, Some(snapshot))) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ยังไม่มี DEX Snapshot".into(), json!({ "error": "no_snapshot" }));
    };

    let raw_path = args["path"].as_str().unwrap_or("").trim();
    if raw_path.is_empty() {
        return (false, "ต้องระบุ path".into(), json!({ "error": "missing_path" }));
    }
    let norm = normalize_path(raw_path);
    let depth = args["depth"].as_u64().unwrap_or(2).clamp(0, 4) as usize;
    let max_children = args["max_children"].as_u64().unwrap_or(60).clamp(1, 150) as usize;

    if let Some(svcs) = snapshot["services"].as_array() {
        for svc in svcs {
            let svc_path = svc["path"].as_str().unwrap_or("");
            if normalize_path(svc_path) == norm {
                let mut budget = max_children;
                let kids: Vec<Value> = svc["children"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|c| project_subtree(c, depth, &mut budget))
                            .collect()
                    })
                    .unwrap_or_default();
                let summary = format!("ตรวจ {} (service, {} children)", svc_path, kids.len());
                return (
                    true,
                    summary,
                    json!({
                        "type": "service",
                        "name": svc["name"],
                        "path": svc_path,
                        "accessible": svc["accessible"],
                        "truncated": svc["truncated"].as_bool().unwrap_or(false),
                        "children": kids,
                    }),
                );
            }
            if let Some(children) = svc["children"].as_array() {
                for child in children {
                    if let Some(found) = find_node_by_path(child, &norm) {
                        let mut budget = max_children;
                        let kids: Vec<Value> = found["children"]
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|c| project_subtree(c, depth, &mut budget))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let found_path = found["path"].as_str().unwrap_or(raw_path);
                        let cls = found["className"].as_str().unwrap_or("Instance");
                        let summary = format!("ตรวจ {} [{}]", found_path, cls);
                        return (
                            true,
                            summary,
                            json!({
                                "name": found["name"],
                                "className": cls,
                                "path": found_path,
                                "depth": found["depth"],
                                "childCount": found["childCount"],
                                "truncated": found["truncated"].as_bool().unwrap_or(false),
                                "properties": found["properties"],
                                "children": kids,
                            }),
                        );
                    }
                }
            }
        }
    }

    (
        false,
        format!("ไม่พบ path '{raw_path}' ใน snapshot"),
        json!({
            "error": "not_found",
            "path": raw_path,
            "hint": "Use search_instances to find exact paths, or run_luau_probe if truncated."
        }),
    )
}

fn normalize_path(p: &str) -> String {
    let trimmed = p.trim().trim_start_matches('.');
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("game.") {
        lower
    } else {
        format!("game.{lower}")
    }
}

fn find_node_by_path<'a>(node: &'a Value, norm_target: &str) -> Option<&'a Value> {
    if let Some(p) = node["path"].as_str() {
        if normalize_path(p) == norm_target {
            return Some(node);
        }
    }
    if let Some(children) = node["children"].as_array() {
        for c in children {
            if let Some(found) = find_node_by_path(c, norm_target) {
                return Some(found);
            }
        }
    }
    None
}

fn project_subtree(node: &Value, remaining_depth: usize, budget: &mut usize) -> Option<Value> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let mut obj = json!({
        "name": node["name"],
        "className": node["className"],
        "path": node["path"],
        "childCount": node["childCount"],
    });
    if let Some(pos) = node["properties"].get("Position") {
        obj["position"] = pos.clone();
    }
    if let Some(size) = node["properties"].get("Size") {
        obj["size"] = size.clone();
    }
    if remaining_depth > 0 {
        if let Some(children) = node["children"].as_array() {
            let mut sub = Vec::new();
            for c in children {
                if let Some(item) = project_subtree(c, remaining_depth - 1, budget) {
                    sub.push(item);
                } else {
                    break;
                }
            }
            if !sub.is_empty() {
                obj["children"] = Value::Array(sub);
            }
        }
    }
    Some(obj)
}

fn tool_get_class_stats(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Ok((_, Some(snapshot))) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ยังไม่มี DEX Snapshot".into(), json!({ "error": "no_snapshot" }));
    };

    let service_filter = args["service"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut samples: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total = 0usize;

    let interesting = [
        "Model",
        "Folder",
        "RemoteEvent",
        "RemoteFunction",
        "BindableEvent",
        "ModuleScript",
        "LocalScript",
        "Script",
        "SpawnLocation",
        "ProximityPrompt",
        "ClickDetector",
        "Tool",
        "Seat",
        "VehicleSeat",
        "Teleporter",
        "BillboardGui",
        "SurfaceGui",
    ];

    if let Some(svcs) = snapshot["services"].as_array() {
        for svc in svcs {
            let svc_name = svc["name"].as_str().unwrap_or("");
            if !service_filter.is_empty() && !svc_name.to_ascii_lowercase().contains(&service_filter) {
                continue;
            }
            if let Some(children) = svc["children"].as_array() {
                for c in children {
                    collect_class_stats(c, &interesting, &mut total, &mut counts, &mut samples);
                }
            }
        }
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let class_counts: Vec<Value> = ranked
        .iter()
        .take(50)
        .map(|(cls, cnt)| json!({ "className": cls, "count": cnt }))
        .collect();

    let summary = format!("สรุป {} ClassName จาก {} instances", ranked.len(), total);
    (
        true,
        summary,
        json!({
            "service": args["service"],
            "total_instances": total,
            "unique_classes": ranked.len(),
            "class_counts": class_counts,
            "notable_samples": samples,
        }),
    )
}

fn collect_class_stats(
    node: &Value,
    interesting: &[&str],
    total: &mut usize,
    counts: &mut BTreeMap<String, usize>,
    samples: &mut BTreeMap<String, Vec<String>>,
) {
    *total += 1;
    let cls = node["className"].as_str().unwrap_or("Instance");
    *counts.entry(cls.to_string()).or_insert(0) += 1;
    if interesting.contains(&cls) {
        let entry = samples.entry(cls.to_string()).or_default();
        if entry.len() < 12 {
            if let Some(p) = node["path"].as_str() {
                entry.push(p.to_string());
            }
        }
    }
    if let Some(children) = node["children"].as_array() {
        for c in children {
            collect_class_stats(c, interesting, total, counts, samples);
        }
    }
}

fn tool_find_nearby_instances(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Ok((_, Some(snapshot))) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ยังไม่มี DEX Snapshot".into(), json!({ "error": "no_snapshot" }));
    };

    let Some(tx) = args["x"].as_f64() else {
        return (false, "ต้องระบุพิกัด x, y, z".into(), json!({ "error": "missing_coordinates" }));
    };
    let Some(ty) = args["y"].as_f64() else {
        return (false, "ต้องระบุพิกัด x, y, z".into(), json!({ "error": "missing_coordinates" }));
    };
    let Some(tz) = args["z"].as_f64() else {
        return (false, "ต้องระบุพิกัด x, y, z".into(), json!({ "error": "missing_coordinates" }));
    };
    let radius = args["radius"].as_f64().unwrap_or(150.0).max(1.0);
    let class_filter = args["class_name"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let limit = args["limit"].as_u64().unwrap_or(30).clamp(1, 80) as usize;

    let mut found: Vec<(f64, Value)> = Vec::new();
    if let Some(svcs) = snapshot["services"].as_array() {
        for svc in svcs {
            if let Some(children) = svc["children"].as_array() {
                for c in children {
                    collect_nearby_recursive(c, (tx, ty, tz), radius, &class_filter, &mut found);
                }
            }
        }
    }

    found.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = found.len();
    let items: Vec<Value> = found.into_iter().take(limit).map(|(_, v)| v).collect();

    let summary = format!("พบ {} instances ในรัศมี {:.0} studs", total, radius);
    (
        true,
        summary,
        json!({
            "origin": { "x": tx, "y": ty, "z": tz },
            "radius": radius,
            "total_found": total,
            "results": items,
        }),
    )
}

fn collect_nearby_recursive(
    node: &Value,
    origin: (f64, f64, f64),
    radius: f64,
    class_filter: &str,
    out: &mut Vec<(f64, Value)>,
) {
    let cls = node["className"].as_str().unwrap_or("");
    if class_filter.is_empty() || cls.to_ascii_lowercase().contains(class_filter) {
        if let Some(pos) = node["properties"].get("Position").and_then(|p| p.as_object()) {
            if let (Some(x), Some(y), Some(z)) = (
                pos.get("x").and_then(|v| v.as_f64()),
                pos.get("y").and_then(|v| v.as_f64()),
                pos.get("z").and_then(|v| v.as_f64()),
            ) {
                let dx = x - origin.0;
                let dy = y - origin.1;
                let dz = z - origin.2;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if dist <= radius {
                    out.push((
                        dist,
                        json!({
                            "name": node["name"],
                            "className": cls,
                            "path": node["path"],
                            "distance": (dist * 100.0).round() / 100.0,
                            "position": { "x": x, "y": y, "z": z },
                        }),
                    ));
                }
            }
        }
    }

    if let Some(children) = node["children"].as_array() {
        for c in children {
            collect_nearby_recursive(c, origin, radius, class_filter, out);
        }
    }
}

async fn tool_trigger_rescan(
    state: &AppState,
    chat_id: &str,
    args: &Value,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let Ok((chat, _)) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ไม่พบแชทนี้".into(), json!({ "error": "chat_not_found" }));
    };
    if !chat.connected {
        return (
            false,
            "ยังไม่ได้เชื่อมต่อ Roblox".into(),
            json!({ "error": "not_connected" }),
        );
    }
    if let Some(age) = heartbeat_age_secs(chat.last_heartbeat_at.as_deref()) {
        if age > STALE_BRIDGE_SECS {
            return (
                false,
                format!("สัญญาณ Roblox ขาดไป {age}s แล้ว — ต้องรันสคริปต์เชื่อมใหม่ก่อน"),
                json!({
                    "ok": false,
                    "error": "bridge_stale",
                    "heartbeat_age_seconds": age,
                    "hint": "The Roblox client is not polling right now. Do NOT retry trigger_rescan or run_luau_probe; use the existing snapshot tools instead and ask the user to re-run the connector script if live inspection is needed."
                }),
            );
        }
    }

    let settings = state.store.get_settings().unwrap_or_default();
    let max_depth = args["max_depth"]
        .as_u64()
        .map(|v| v as u32)
        .unwrap_or(settings.max_depth)
        .clamp(1, 8);
    let max_nodes = args["max_nodes"]
        .as_u64()
        .map(|v| v as u32)
        .unwrap_or(settings.max_nodes)
        .clamp(50, 1500);

    let cmd = match state.store.enqueue_command(
        chat_id,
        "scan",
        json!({ "maxDepth": max_depth, "maxNodes": max_nodes }),
    ) {
        Ok(c) => c,
        Err(e) => return (false, format!("สั่งสแกนไม่สำเร็จ: {e}"), json!({ "error": e.to_string() })),
    };
    state.emit("command_updated", Some(chat_id), json!(cmd));

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if cancel.is_cancelled() {
            return (false, "ยกเลิกการสแกน".into(), json!({ "error": "cancelled" }));
        }
        if let Ok(Some(cur)) = state.store.get_command(&cmd.id) {
            if cur.status == "done" || cur.status == "error" {
                let updated_chat = state.store.get_chat(chat_id).ok().flatten();
                let stats = updated_chat
                    .as_ref()
                    .and_then(|(_, s)| s.as_ref())
                    .and_then(|s| s.get("stats"))
                    .cloned();
                let nodes = updated_chat
                    .as_ref()
                    .map(|(c, _)| c.instance_count)
                    .unwrap_or(0);
                return (
                    cur.status == "done",
                    format!("สแกนใหม่เสร็จแล้ว ({nodes} nodes)"),
                    json!({
                        "ok": cur.status == "done",
                        "command_id": cur.id,
                        "status": cur.status,
                        "result": cur.result,
                        "stats": stats,
                    }),
                );
            }
        }
        if Instant::now() >= deadline {
            let _ = state.store.complete_command(
                &cmd.id,
                false,
                json!({ "ok": false, "error": "timeout" }),
            );
            return (
                false,
                "รอผลสแกนเกินเวลา 20 วินาที (Roblox อาจหลุดการเชื่อมต่อ)".into(),
                json!({
                    "ok": false,
                    "error": "timeout",
                    "command_id": cmd.id,
                    "hint": "Do not repeatedly retry if Roblox stopped polling; inspect the existing snapshot or inform the user to re-run the connector."
                }),
            );
        }
        tokio::select! {
            _ = cancel.cancelled() => return (false, "ยกเลิกการสแกน".into(), json!({ "error": "cancelled" })),
            _ = tokio::time::sleep(Duration::from_millis(350)) => {}
        }
    }
}

async fn execute_internal_probe(
    state: &AppState,
    chat_id: &str,
    code: String,
    reason: &str,
    preamble_lines: usize,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let Ok((chat, _)) = load_chat_and_snapshot(state, chat_id) else {
        return (false, "ไม่พบแชทนี้".into(), json!({ "error": "chat_not_found" }));
    };
    if !chat.connected {
        return (
            false,
            "ยังไม่ได้เชื่อมต่อ Roblox".into(),
            json!({ "error": "not_connected" }),
        );
    }
    if let Some(age) = heartbeat_age_secs(chat.last_heartbeat_at.as_deref()) {
        if age > STALE_BRIDGE_SECS {
            return (
                false,
                format!("สัญญาณ Roblox ขาดไป {age}s แล้ว — ต้องรันสคริปต์เชื่อมใหม่ก่อน"),
                json!({
                    "ok": false,
                    "error": "bridge_stale",
                    "heartbeat_age_seconds": age,
                    "hint": "The Roblox client is not polling right now. Do NOT retry live tools; use snapshot tools instead."
                }),
            );
        }
    }

    let cmd = match state.store.enqueue_command(
        chat_id,
        "execute",
        json!({ "code": code, "filename": "agent_probe.lua" }),
    ) {
        Ok(c) => c,
        Err(e) => {
            return (
                false,
                format!("ส่งคำสั่งตรวจไม่สำเร็จ: {e}"),
                json!({ "error": e.to_string() }),
            )
        }
    };
    state.emit("command_updated", Some(chat_id), json!(cmd));

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if cancel.is_cancelled() {
            return (false, "ยกเลิกการตรวจ".into(), json!({ "error": "cancelled" }));
        }
        if let Ok(Some(cur)) = state.store.get_command(&cmd.id) {
            if cur.status == "done" || cur.status == "error" {
                let res = cur.result.unwrap_or_else(|| json!({}));
                let ok_flag = res["ok"].as_bool().unwrap_or(cur.status == "done");
                let raw_out = res["output"].as_str().unwrap_or("");
                let err_str = res["error"].as_str().unwrap_or("").to_string();

                if ok_flag {
                    if let Ok(parsed) = serde_json::from_str::<Value>(raw_out) {
                        if parsed["__probe_runtime_error"].as_bool() == Some(true) {
                            let raw_err = parsed["error"].as_str().unwrap_or("runtime_error");
                            let clean_err = format_probe_error(raw_err, preamble_lines);
                            let mut payload = json!({
                                "ok": false,
                                "reason": reason,
                                "error": clean_err,
                                "hint": "Use inspect_live_path / inspect_live_player / list_live_remotes / inspect_live_env for error-free inspection, or guard optional lookups and wrap property access in pcall / safeGet."
                            });
                            if let Some(pl) = parsed.get("partial_logs").and_then(|v| v.as_str()) {
                                if !pl.is_empty() {
                                    payload["partial_logs"] = json!(pl);
                                }
                            }
                            return (false, format!("probe error: {clean_err}"), payload);
                        }
                        return (true, format!("ตรวจสำเร็จ ({reason})"), parsed);
                    }
                    let output_clipped = if raw_out.chars().count() > 8000 {
                        let prefix: String = raw_out.chars().take(8000).collect();
                        format!("{prefix}\n... (truncated)")
                    } else {
                        raw_out.to_string()
                    };
                    return (
                        true,
                        format!("ตรวจสำเร็จ ({reason})"),
                        json!({
                            "ok": true,
                            "reason": reason,
                            "output": output_clipped,
                        }),
                    );
                }

                let clean_err = format_probe_error(&err_str, preamble_lines);
                return (
                    false,
                    format!("probe error: {clean_err}"),
                    json!({
                        "ok": false,
                        "reason": reason,
                        "error": clean_err,
                        "hint": "Use inspect_live_path / inspect_live_player / list_live_remotes / inspect_live_env for error-free inspection, or guard optional lookups and wrap property access in pcall / safeGet."
                    }),
                );
            }
        }
        if Instant::now() >= deadline {
            let _ = state.store.complete_command(
                &cmd.id,
                false,
                json!({ "ok": false, "error": "timeout" }),
            );
            return (
                false,
                "รอผล Luau probe เกิน 20 วินาที (Roblox อาจหลุดการเชื่อมต่อ)".into(),
                json!({
                    "ok": false,
                    "error": "timeout",
                    "command_id": cmd.id,
                    "hint": "Do not repeatedly retry live probes when timed out; use snapshot tools or tell the user to re-run the connector script."
                }),
            );
        }
        tokio::select! {
            _ = cancel.cancelled() => return (false, "ยกเลิกการตรวจ".into(), json!({ "error": "cancelled" })),
            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
        }
    }
}

async fn tool_inspect_live_path(
    state: &AppState,
    chat_id: &str,
    args: &Value,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let raw_path = args["path"].as_str().unwrap_or("Workspace").trim();
    let max_depth = args["max_depth"].as_u64().unwrap_or(2).clamp(1, 4);
    let max_items = args["max_items"].as_u64().unwrap_or(150).clamp(10, 350);
    let class_filter = args["class_filter"].as_str().unwrap_or("").trim();

    let path_lit = serde_json::to_string(raw_path).unwrap_or_else(|_| "\"Workspace\"".into());
    let cls_lit = serde_json::to_string(class_filter).unwrap_or_else(|_| "\"\"".into());

    let code = format!(
        r##"local HttpService = game:GetService("HttpService")
local TARGET_PATH = {path_lit}
local MAX_DEPTH = {max_depth}
local MAX_ITEMS = {max_items}
local CLS_FILTER = string.lower({cls_lit})

local function safeProp(obj, key)
  if obj == nil then return nil end
  local ok, v = pcall(function() return obj[key] end)
  if ok then return v end
  return nil
end

local function safeIsA(obj, cls)
  if obj == nil then return false end
  local ok, v = pcall(function() return obj:IsA(cls) end)
  return ok and v == true
end

local function safeNum(v)
  if type(v) == "number" and v == v and v ~= math.huge and v ~= -math.huge then
    return v
  end
  return nil
end

local function round2(n)
  local sn = safeNum(n)
  if not sn then return 0 end
  return math.floor(sn * 100 + 0.5) / 100
end

local function resolvePath(p)
  local parts = {{}}
  for seg in string.gmatch(p, "[^%.]+") do
    parts[#parts + 1] = seg
  end
  local idx = 1
  if parts[1] == "game" then idx = 2 end
  if not parts[idx] then return game end
  local ok, cur = pcall(function() return game:GetService(parts[idx]) end)
  if not ok or not cur then
    local okF, f = pcall(function() return game:FindFirstChild(parts[idx]) end)
    cur = okF and f or nil
  end
  if not cur then return nil end
  for i = idx + 1, #parts do
    local okN, nxt = pcall(function() return cur:FindFirstChild(parts[i]) end)
    cur = okN and nxt or nil
    if not cur then return nil end
  end
  return cur
end

local function safeAttrs(obj)
  local ok, attrs = pcall(function() return obj:GetAttributes() end)
  if not ok or type(attrs) ~= "table" then return nil end
  local out = {{}}
  local n = 0
  for k, v in pairs(attrs) do
    n = n + 1
    if n > 40 then break end
    if type(v) == "number" or type(v) == "boolean" or type(v) == "string" then
      out[tostring(k)] = v
    else
      out[tostring(k)] = tostring(v)
    end
  end
  if n == 0 then return nil end
  return out
end

local function describe(obj)
  local item = {{
    name = tostring(safeProp(obj, "Name") or "?"),
    className = tostring(safeProp(obj, "ClassName") or "Instance"),
    path = (function()
      local ok, fp = pcall(function() return obj:GetFullName() end)
      return ok and fp or tostring(safeProp(obj, "Name") or "?")
    end)(),
  }}
  local okKids, kids = pcall(function() return obj:GetChildren() end)
  item.childCount = (okKids and type(kids) == "table") and #kids or 0
  local pos = safeProp(obj, "Position")
  if typeof(pos) == "Vector3" then
    item.pos = {{ x = round2(pos.X), y = round2(pos.Y), z = round2(pos.Z) }}
  elseif safeIsA(obj, "Model") then
    local okP, cf = pcall(function() return obj:GetPivot() end)
    if okP and typeof(cf) == "CFrame" then
      local p = cf.Position
      item.pos = {{ x = round2(p.X), y = round2(p.Y), z = round2(p.Z) }}
    end
  end
  local sz = safeProp(obj, "Size")
  if typeof(sz) == "Vector3" then
    item.size = {{ x = round2(sz.X), y = round2(sz.Y), z = round2(sz.Z) }}
  end
  if safeIsA(obj, "ValueBase") then
    local v = safeProp(obj, "Value")
    if type(v) == "number" then
      item.value = safeNum(v) or tostring(v)
    elseif type(v) == "boolean" or type(v) == "string" then
      item.value = v
    elseif v ~= nil then
      item.value = tostring(v)
    end
  elseif safeIsA(obj, "ProximityPrompt") then
    item.actionText = tostring(safeProp(obj, "ActionText") or "")
    item.objectText = tostring(safeProp(obj, "ObjectText") or "")
    item.enabled = safeProp(obj, "Enabled") == true
    item.maxDist = safeNum(safeProp(obj, "MaxActivationDistance"))
  elseif safeIsA(obj, "TextLabel") or safeIsA(obj, "TextButton") then
    local txt = tostring(safeProp(obj, "Text") or "")
    if #txt > 0 then item.text = string.sub(txt, 1, 120) end
  end
  local attrs = safeAttrs(obj)
  if attrs then item.attributes = attrs end
  return item
end

local root = resolvePath(TARGET_PATH)
if not root then
  return HttpService:JSONEncode({{ ok = false, error = "path_not_found", path = TARGET_PATH }})
end

local items = {{}}
local truncated = false
local visited = 0
local waitFn = (task and task.wait) or wait
local function walk(obj, depth)
  if #items >= MAX_ITEMS or visited >= 3000 then truncated = true return end
  local okKids, kids = pcall(function() return obj:GetChildren() end)
  if not okKids or type(kids) ~= "table" then return end
  for _, c in ipairs(kids) do
    visited = visited + 1
    if visited % 350 == 0 then waitFn() end
    if #items >= MAX_ITEMS or visited >= 3000 then truncated = true break end
    local cls = tostring(safeProp(c, "ClassName") or "")
    local match = (#CLS_FILTER == 0) or (string.find(string.lower(cls), CLS_FILTER, 1, true) ~= nil)
    if match then
      items[#items + 1] = describe(c)
    end
    if depth < MAX_DEPTH then
      walk(c, depth + 1)
    end
  end
end

walk(root, 1)
return HttpService:JSONEncode({{
  ok = true,
  root = describe(root),
  count = #items,
  truncated = truncated,
  items = items,
}})"##
    );

    execute_internal_probe(state, chat_id, code, &format!("live path {raw_path}"), 0, cancel).await
}

async fn tool_inspect_live_player(
    state: &AppState,
    chat_id: &str,
    args: &Value,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let target_name = args["player_name"].as_str().unwrap_or("").trim();
    let name_lit = serde_json::to_string(target_name).unwrap_or_else(|_| "\"\"".into());

    let code = format!(
        r##"local HttpService = game:GetService("HttpService")
local Players = game:GetService("Players")
local TARGET = {name_lit}

local function safeProp(obj, key)
  if obj == nil then return nil end
  local ok, v = pcall(function() return obj[key] end)
  if ok then return v end
  return nil
end

local function safeIsA(obj, cls)
  if obj == nil then return false end
  local ok, v = pcall(function() return obj:IsA(cls) end)
  return ok and v == true
end

local function safeNum(v)
  if type(v) == "number" and v == v and v ~= math.huge and v ~= -math.huge then
    return v
  end
  return nil
end

local function round2(n)
  local sn = safeNum(n)
  if not sn then return 0 end
  return math.floor(sn * 100 + 0.5) / 100
end

local function safeAttrs(obj)
  local ok, attrs = pcall(function() return obj:GetAttributes() end)
  if not ok or type(attrs) ~= "table" then return {{}} end
  local out = {{}}
  local n = 0
  for k, v in pairs(attrs) do
    n = n + 1
    if n > 80 then break end
    if type(v) == "number" or type(v) == "boolean" or type(v) == "string" then
      out[tostring(k)] = v
    else
      out[tostring(k)] = tostring(v)
    end
  end
  return out
end

local function readValues(container)
  local out = {{}}
  local okKids, kids = pcall(function() return container:GetChildren() end)
  if not okKids or type(kids) ~= "table" then return out end
  for _, c in ipairs(kids) do
    local entry = {{ name = tostring(safeProp(c, "Name") or "?"), className = tostring(safeProp(c, "ClassName") or "Instance") }}
    if safeIsA(c, "ValueBase") then
      local v = safeProp(c, "Value")
      if type(v) == "number" then
        entry.value = safeNum(v) or tostring(v)
      elseif type(v) == "boolean" or type(v) == "string" then
        entry.value = v
      elseif v ~= nil then
        entry.value = tostring(v)
      end
    end
    out[#out + 1] = entry
  end
  return out
end

local plr = (#TARGET > 0 and Players:FindFirstChild(TARGET)) or Players.LocalPlayer
if not plr then
  return HttpService:JSONEncode({{ ok = false, error = "player_not_found" }})
end

local plrTeam = safeProp(plr, "Team")
local res = {{
  ok = true,
  name = tostring(safeProp(plr, "Name") or "?"),
  displayName = tostring(safeProp(plr, "DisplayName") or "?"),
  userId = safeNum(safeProp(plr, "UserId")) or 0,
  team = plrTeam and tostring(safeProp(plrTeam, "Name") or "") or nil,
  attributes = safeAttrs(plr),
  leaderstats = {{}},
  backpack = {{}},
  character = nil,
  playerGui = {{}},
}}

local ls = plr:FindFirstChild("leaderstats")
if ls then
  res.leaderstats = readValues(ls)
end

local bp = plr:FindFirstChildOfClass("Backpack")
if bp then
  local okBp, bpKids = pcall(function() return bp:GetChildren() end)
  for _, item in ipairs((okBp and type(bpKids) == "table") and bpKids or {{}}) do
    if #res.backpack >= 60 then break end
    local t = {{
      name = tostring(safeProp(item, "Name") or "?"),
      className = tostring(safeProp(item, "ClassName") or "Instance"),
      attributes = safeAttrs(item),
      values = {{}},
    }}
    local okDesc, desc = pcall(function() return item:GetDescendants() end)
    if okDesc and type(desc) == "table" then
      for i, d in ipairs(desc) do
        if i > 400 or #t.values >= 40 then break end
        if safeIsA(d, "ValueBase") then
          local v = safeProp(d, "Value")
          t.values[#t.values + 1] = {{
            name = tostring(safeProp(d, "Name") or "?"),
            className = tostring(safeProp(d, "ClassName") or "Instance"),
            value = (type(v) == "number" and (safeNum(v) or tostring(v))) or ((type(v) == "boolean" or type(v) == "string") and v) or tostring(v),
          }}
        end
      end
    end
    res.backpack[#res.backpack + 1] = t
  end
end

local ch = safeProp(plr, "Character")
if ch then
  local hrp = ch:FindFirstChild("HumanoidRootPart")
  local hum = ch:FindFirstChildOfClass("Humanoid")
  local equipped = {{}}
  local okCh, chKids = pcall(function() return ch:GetChildren() end)
  for _, c in ipairs((okCh and type(chKids) == "table") and chKids or {{}}) do
    if safeIsA(c, "Tool") then
      equipped[#equipped + 1] = {{ name = tostring(safeProp(c, "Name") or "?"), attributes = safeAttrs(c) }}
    end
  end
  local pos = hrp and safeProp(hrp, "Position")
  res.character = {{
    name = tostring(safeProp(ch, "Name") or "?"),
    position = (typeof(pos) == "Vector3") and {{ x = round2(pos.X), y = round2(pos.Y), z = round2(pos.Z) }} or nil,
    health = safeNum(safeProp(hum, "Health")),
    maxHealth = safeNum(safeProp(hum, "MaxHealth")),
    walkSpeed = safeNum(safeProp(hum, "WalkSpeed")),
    attributes = safeAttrs(ch),
    equippedTools = equipped,
  }}
end

local pgui = plr:FindFirstChildOfClass("PlayerGui")
if pgui then
  local okPg, pgKids = pcall(function() return pgui:GetChildren() end)
  for _, g in ipairs((okPg and type(pgKids) == "table") and pgKids or {{}}) do
    if #res.playerGui >= 60 then break end
    local okGc, gKids = pcall(function() return g:GetChildren() end)
    res.playerGui[#res.playerGui + 1] = {{
      name = tostring(safeProp(g, "Name") or "?"),
      className = tostring(safeProp(g, "ClassName") or "Instance"),
      enabled = safeProp(g, "Enabled"),
      childCount = (okGc and type(gKids) == "table") and #gKids or 0,
    }}
  end
end

return HttpService:JSONEncode(res)"##
    );

    execute_internal_probe(state, chat_id, code, "live player state", 0, cancel).await
}

async fn tool_list_live_remotes(
    state: &AppState,
    chat_id: &str,
    args: &Value,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let service = args["service"].as_str().unwrap_or("").trim();
    let filter = args["filter"].as_str().unwrap_or("").trim();
    let limit = args["limit"].as_u64().unwrap_or(150).clamp(10, 400);

    let svc_lit = serde_json::to_string(service).unwrap_or_else(|_| "\"\"".into());
    let flt_lit = serde_json::to_string(filter).unwrap_or_else(|_| "\"\"".into());

    let code = format!(
        r##"local HttpService = game:GetService("HttpService")
local ONLY_SVC = {svc_lit}
local FILTER = string.lower({flt_lit})
local LIMIT = {limit}

local roots = {{}}
if #ONLY_SVC > 0 then
  roots = {{ ONLY_SVC }}
else
  roots = {{ "ReplicatedStorage", "Workspace", "ReplicatedFirst", "StarterGui" }}
end

local found = {{}}
local truncated = false
local visited = 0
local waitFn = (task and task.wait) or wait
for _, svcName in ipairs(roots) do
  local okS, svc = pcall(function() return game:GetService(svcName) end)
  if okS and svc then
    local okD, desc = pcall(function() return svc:GetDescendants() end)
    if okD and type(desc) == "table" then
      for _, d in ipairs(desc) do
        visited = visited + 1
        if visited % 500 == 0 then waitFn() end
        if visited >= 8000 then
          truncated = true
          break
        end
        local okCls, cls = pcall(function() return d.ClassName end)
        cls = okCls and tostring(cls) or ""
        if cls == "RemoteEvent" or cls == "RemoteFunction" or cls == "UnreliableRemoteEvent" or cls == "BindableEvent" or cls == "BindableFunction" then
          local okNm, nm = pcall(function() return d.Name end)
          local nameStr = okNm and tostring(nm) or "?"
          local okF, fp = pcall(function() return d:GetFullName() end)
          local path = okF and fp or nameStr
          if #FILTER == 0 or string.find(string.lower(path), FILTER, 1, true) then
            if #found >= LIMIT then
              truncated = true
              break
            end
            found[#found + 1] = {{
              name = nameStr,
              className = cls,
              path = path,
            }}
          end
        end
      end
    end
  end
  if truncated then break end
end

return HttpService:JSONEncode({{
  ok = true,
  count = #found,
  truncated = truncated,
  remotes = found,
}})"##
    );

    execute_internal_probe(state, chat_id, code, "live remotes", 0, cancel).await
}

async fn tool_inspect_live_env(
    state: &AppState,
    chat_id: &str,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let code = r##"local HttpService = game:GetService("HttpService")
local Players = game:GetService("Players")
local Workspace = game:GetService("Workspace")
local function svc(n)
  local ok, s = pcall(function() return game:GetService(n) end)
  return ok and s or nil
end
local UIS = svc("UserInputService")
local GS = svc("GuiService")
local Teams = svc("Teams")

local function safeProp(obj, key)
  if obj == nil then return nil end
  local ok, v = pcall(function() return obj[key] end)
  if ok then return v end
  return nil
end

local function safeIsA(obj, cls)
  if obj == nil then return false end
  local ok, v = pcall(function() return obj:IsA(cls) end)
  return ok and v == true
end

local function safeNum(v)
  if type(v) == "number" and v == v and v ~= math.huge and v ~= -math.huge then
    return v
  end
  return nil
end

local function round2(n)
  local sn = safeNum(n)
  if not sn then return 0 end
  return math.floor(sn * 100 + 0.5) / 100
end

local function safeAttrs(obj, limit)
  local ok, attrs = pcall(function() return obj:GetAttributes() end)
  if not ok or type(attrs) ~= "table" then return nil end
  local out = {}
  local n = 0
  for k, v in pairs(attrs) do
    n = n + 1
    if n > (limit or 30) then break end
    if type(v) == "number" or type(v) == "boolean" or type(v) == "string" then
      out[tostring(k)] = v
    else
      out[tostring(k)] = tostring(v)
    end
  end
  if n == 0 then return nil end
  return out
end

local cam = Workspace.CurrentCamera
local camInfo = nil
if cam then
  local vp = safeProp(cam, "ViewportSize")
  local cf = safeProp(cam, "CFrame")
  camInfo = {
    cameraType = tostring(safeProp(cam, "CameraType")),
    fieldOfView = safeProp(cam, "FieldOfView"),
    viewportSize = typeof(vp) == "Vector2" and { x = round2(vp.X), y = round2(vp.Y) } or nil,
  }
  if typeof(cf) == "CFrame" then
    local p = cf.Position
    local samplePt = p + cf.LookVector * 20
    camInfo.position = { x = round2(p.X), y = round2(p.Y), z = round2(p.Z) }
    local okV, vpt, onV = pcall(function() return cam:WorldToViewportPoint(samplePt) end)
    if okV and typeof(vpt) == "Vector3" then
      camInfo.worldToViewportCenter = { x = round2(vpt.X), y = round2(vpt.Y), z = round2(vpt.Z), onScreen = onV }
    end
    local okS, spt, onS = pcall(function() return cam:WorldToScreenPoint(samplePt) end)
    if okS and typeof(spt) == "Vector3" then
      camInfo.worldToScreenCenter = { x = round2(spt.X), y = round2(spt.Y), z = round2(spt.Z), onScreen = onS }
    end
  end
end

local guiInset = nil
if GS then
  local okI, tl, br = pcall(function() return GS:GetGuiInset() end)
  if okI and typeof(tl) == "Vector2" then
    guiInset = {
      topLeft = { x = round2(tl.X), y = round2(tl.Y) },
      bottomRight = typeof(br) == "Vector2" and { x = round2(br.X), y = round2(br.Y) } or nil,
    }
  end
end

local inputInfo = nil
if UIS then
  inputInfo = {
    mouseBehavior = tostring(safeProp(UIS, "MouseBehavior")),
    mouseIconEnabled = safeProp(UIS, "MouseIconEnabled"),
    touchEnabled = safeProp(UIS, "TouchEnabled"),
    keyboardEnabled = safeProp(UIS, "KeyboardEnabled"),
    gamepadEnabled = safeProp(UIS, "GamepadEnabled"),
  }
end

local teamsList = {}
if Teams then
  local okT, ts = pcall(function() return Teams:GetTeams() end)
  if okT and type(ts) == "table" then
    for _, t in ipairs(ts) do
      teamsList[#teamsList + 1] = {
        name = tostring(safeProp(t, "Name") or "?"),
        teamColor = tostring(safeProp(t, "TeamColor")),
        autoAssignable = safeProp(t, "AutoAssignable"),
      }
    end
  end
end

local lp = Players.LocalPlayer
local lpPos = nil
if lp and safeProp(lp, "Character") then
  local hrp = lp.Character:FindFirstChild("HumanoidRootPart")
  local pos = safeProp(hrp, "Position")
  if typeof(pos) == "Vector3" then lpPos = pos end
end

local playersList = {}
local okP, plrs = pcall(function() return Players:GetPlayers() end)
if okP and type(plrs) == "table" then
  for _, p in ipairs(plrs) do
    if #playersList >= 40 then break end
    local pTeam = safeProp(p, "Team")
    local entry = {
      name = tostring(safeProp(p, "Name") or "?"),
      displayName = tostring(safeProp(p, "DisplayName") or "?"),
      userId = safeNum(safeProp(p, "UserId")) or 0,
      isLocal = (p == lp),
      team = pTeam and tostring(safeProp(pTeam, "Name") or "") or nil,
      teamColor = tostring(safeProp(p, "TeamColor")),
      attributes = safeAttrs(p, 20),
    }
    local ch = safeProp(p, "Character")
    if ch then
      local hrp = ch:FindFirstChild("HumanoidRootPart")
      local hum = ch:FindFirstChildOfClass("Humanoid")
      local pos = safeProp(hrp, "Position")
      local partNames = nil
      if #playersList < 4 then
        partNames = {}
        local okCk, cKids = pcall(function() return ch:GetChildren() end)
        if okCk and type(cKids) == "table" then
          for _, ck in ipairs(cKids) do
            if #partNames >= 20 then break end
            if safeIsA(ck, "BasePart") then
              partNames[#partNames + 1] = tostring(safeProp(ck, "Name") or "?")
            end
          end
        end
      end
      entry.character = {
        hasCharacter = true,
        rigType = hum and tostring(safeProp(hum, "RigType")) or nil,
        health = safeNum(safeProp(hum, "Health")),
        maxHealth = safeNum(safeProp(hum, "MaxHealth")),
        position = typeof(pos) == "Vector3" and { x = round2(pos.X), y = round2(pos.Y), z = round2(pos.Z) } or nil,
        distance = (lpPos and typeof(pos) == "Vector3") and round2((pos - lpPos).Magnitude) or nil,
        partNames = partNames,
        attributes = safeAttrs(ch, 20),
      }
    end
    playersList[#playersList + 1] = entry
  end
end

-- Safe UI / Highlight / Container / Drawing capability tests (100% pcall-guarded, instant cleanup)
local uiCaps = {
  Highlight = false,
  HighlightAdornee = false,
  UIStroke = false,
  UICorner = false,
  BillboardGui = false,
  ScreenGui = false,
}
do
  local okH, hl = pcall(function() return Instance.new("Highlight") end)
  if okH and hl ~= nil then
    uiCaps.Highlight = true
    local sampleTarget = (lp and safeProp(lp, "Character")) or nil
    local okAd = pcall(function()
      if sampleTarget then hl.Adornee = sampleTarget end
      hl.FillTransparency = 1
      hl.OutlineTransparency = 1
    end)
    uiCaps.HighlightAdornee = okAd
    pcall(function() hl:Destroy() end)
  end
  for _, clsName in ipairs({ "UIStroke", "UICorner", "BillboardGui", "ScreenGui" }) do
    local okC, inst = pcall(function() return Instance.new(clsName) end)
    if okC and inst ~= nil then
      uiCaps[clsName] = true
      pcall(function() inst:Destroy() end)
    end
  end
end

local guiContainers = {
  gethui = false,
  CoreGui = false,
  PlayerGui = false,
}
do
  local function testContainer(target)
    if target == nil then return false end
    local ok = pcall(function()
      local sg = Instance.new("ScreenGui")
      sg.Name = "__DexProbeContainerCheck"
      sg.Enabled = false
      sg.Parent = target
      sg:Destroy()
    end)
    return ok
  end
  if type(gethui) == "function" then
    local okG, hui = pcall(gethui)
    if okG and hui ~= nil then
      guiContainers.gethui = testContainer(hui)
    end
  end
  guiContainers.CoreGui = testContainer(svc("CoreGui"))
  guiContainers.PlayerGui = testContainer(lp and lp:FindFirstChildOfClass("PlayerGui") or nil)
end

local drawingTypes = {}
if Drawing ~= nil and type(Drawing) == "table" and type(Drawing.new) == "function" then
  for _, dt in ipairs({ "Square", "Line", "Text", "Circle", "Quad", "Triangle" }) do
    local okD, dObj = pcall(Drawing.new, dt)
    if okD and dObj ~= nil then
      local okProps = pcall(function()
        dObj.Visible = false
      end)
      pcall(function()
        if type(dObj.Remove) == "function" then
          dObj:Remove()
        elseif type(dObj.Destroy) == "function" then
          dObj:Destroy()
        end
      end)
      drawingTypes[dt] = okProps
    else
      drawingTypes[dt] = false
    end
  end
end

local execName = nil
local execVersion = nil
if type(identifyexecutor) == "function" then
  local okEx, nm, ver = pcall(identifyexecutor)
  if okEx and nm ~= nil then
    execName = tostring(nm)
    if ver ~= nil and tostring(ver) ~= "" and tostring(ver) ~= execName then
      execVersion = tostring(ver)
    end
  end
elseif type(getexecutorname) == "function" then
  local okEx, nm = pcall(getexecutorname)
  if okEx and nm ~= nil then execName = tostring(nm) end
elseif type(get_executor_name) == "function" then
  local okEx, nm = pcall(get_executor_name)
  if okEx and nm ~= nil then execName = tostring(nm) end
else
  local rsSvc = svc("RunService")
  if rsSvc then
    local okSt, isSt = pcall(function() return rsSvc:IsStudio() end)
    if okSt and isSt then execName = "Roblox Studio" end
  end
end

local liveGameInfo = {
  name = safeGet(game, "Name", ""),
  placeId = tostring(safeGet(game, "PlaceId", 0)),
  gameId = tostring(safeGet(game, "GameId", 0)),
  jobId = tostring(safeGet(game, "JobId", "")),
  placeVersion = tonumber(safeGet(game, "PlaceVersion", 0)) or 0,
  creator = "",
}
do
  local mps = svc("MarketplaceService")
  if mps and tonumber(liveGameInfo.placeId) and tonumber(liveGameInfo.placeId) > 0 then
    local okP, prod = pcall(function() return mps:GetProductInfo(tonumber(liveGameInfo.placeId)) end)
    if okP and type(prod) == "table" then
      if prod.Name and tostring(prod.Name) ~= "" then
        liveGameInfo.name = tostring(prod.Name)
      end
      if prod.Creator and prod.Creator.Name then
        liveGameInfo.creator = tostring(prod.Creator.Name)
      end
    end
  end
end

local caps = {
  Drawing = type(Drawing),
  gethui = type(gethui),
  readfile = type(readfile),
  writefile = type(writefile),
  isfolder = type(isfolder),
  request = type(request or http_request or (syn and syn.request) or (http and http.request)),
  getgc = type(getgc),
  getloadedmodules = type(getloadedmodules),
  getgenv = type(getgenv),
  getrenv = type(getrenv),
  mousemoverel = type(mousemoverel),
  fireproximityprompt = type(fireproximityprompt),
  fireclickdetector = type(fireclickdetector),
  firetouchinterest = type(firetouchinterest),
  firesignal = type(firesignal),
  replicatesignal = type(replicatesignal),
  cloneref = type(cloneref),
  setclipboard = type(setclipboard),
  hookmetamethod = type(hookmetamethod),
  hookfunction = type(hookfunction),
  getnamecallmethod = type(getnamecallmethod),
  newcclosure = type(newcclosure),
  checkcaller = type(checkcaller),
  getrawmetatable = type(getrawmetatable),
  setreadonly = type(setreadonly),
  decompile = type(decompile),
  syn = type(syn),
  identifyexecutor = execName,
  executorVersion = execVersion,
}

local supportedFunctions = {}
local missingFunctions = {}
for k, v in pairs(caps) do
  if k ~= "identifyexecutor" and k ~= "executorVersion" and k ~= "syn" then
    if v == "function" or v == "table" then
      table.insert(supportedFunctions, k)
    else
      table.insert(missingFunctions, k)
    end
  end
end
table.sort(supportedFunctions)
table.sort(missingFunctions)

return HttpService:JSONEncode({
  ok = true,
  game = liveGameInfo,
  executorName = execName,
  executorVersion = execVersion,
  camera = camInfo,
  guiInset = guiInset,
  input = inputInfo,
  teams = teamsList,
  playerCount = #playersList,
  players = playersList,
  uiCapabilities = uiCaps,
  guiContainers = guiContainers,
  drawingTypes = drawingTypes,
  capabilities = caps,
  supportedFunctions = supportedFunctions,
  missingFunctions = missingFunctions,
})"##
    .to_string();

    execute_internal_probe(state, chat_id, code, "live environment", 0, cancel).await
}

async fn tool_run_luau_probe(
    state: &AppState,
    chat_id: &str,
    args: &Value,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let raw_code = args["code"].as_str().unwrap_or("").trim();
    if raw_code.is_empty() {
        return (false, "โค้ด Luau ว่าง".into(), json!({ "error": "empty_code" }));
    }
    let (wrapped_code, preamble_lines) = wrap_luau_probe_with_offset(raw_code);
    let reason = args["reason"].as_str().unwrap_or("live runtime probe").trim();
    execute_internal_probe(state, chat_id, wrapped_code, reason, preamble_lines, cancel).await
}

pub fn format_probe_error(raw: &str, preamble_lines: usize) -> String {
    let trimmed = raw.trim();
    // Match `...@agent_probe.lua:102: message` or `[string "@agent_probe.lua"]:102: message`
    if let Some(marker) = trimmed.find("@agent_probe.lua") {
        let after_marker = &trimmed[marker + "@agent_probe.lua".len()..];
        let after_colon = after_marker
            .strip_prefix("\"]:")
            .or_else(|| after_marker.strip_prefix(':'));
        if let Some(rest) = after_colon {
            if let Some(colon_pos) = rest.find(':') {
                let line_str = rest[..colon_pos].trim();
                let msg = rest[colon_pos + 1..].trim();
                if let Ok(line_no) = line_str.parse::<usize>() {
                    if preamble_lines > 0 && line_no > preamble_lines {
                        return format!("line {}: {}", line_no - preamble_lines, msg);
                    }
                    return format!("line {line_no}: {msg}");
                }
            }
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
pub fn wrap_luau_probe_code(raw: &str) -> String {
    wrap_luau_probe_with_offset(raw).0
}

fn wrap_luau_probe_with_offset(raw: &str) -> (String, usize) {
    let trimmed = raw.trim();
    let clean = if trimmed.starts_with("```") {
        let after_first = trimmed
            .find('\n')
            .map(|i| &trimmed[i + 1..])
            .unwrap_or(trimmed);
        after_first
            .trim_end()
            .strip_suffix("```")
            .unwrap_or(after_first)
            .trim()
    } else {
        trimmed
    };

    let preamble = r##"local HttpService = game:GetService("HttpService")
local function __svc(n)
  local ok, s = pcall(function() return game:GetService(n) end)
  return ok and s or nil
end
local Players = __svc("Players")
local Workspace = __svc("Workspace")
local ReplicatedStorage = __svc("ReplicatedStorage")
local ReplicatedFirst = __svc("ReplicatedFirst")
local Lighting = __svc("Lighting")
local StarterGui = __svc("StarterGui")
local StarterPack = __svc("StarterPack")
local StarterPlayer = __svc("StarterPlayer")
local SoundService = __svc("SoundService")
local RunService = __svc("RunService")
local CollectionService = __svc("CollectionService")
local UserInputService = __svc("UserInputService")
local GuiService = __svc("GuiService")
local Teams = __svc("Teams")
local TweenService = __svc("TweenService")
local CoreGui = __svc("CoreGui")
local LocalPlayer = Players and Players.LocalPlayer or nil
local UIS = UserInputService
local GS = GuiService
local RS = ReplicatedStorage
local RF = ReplicatedFirst
local WS = Workspace
local LP = LocalPlayer
local CS = CollectionService
local TS = TweenService
local CG = CoreGui
local SG = StarterGui
local Camera = Workspace and Workspace.CurrentCamera or nil
local __aliases = {
  ContextActionService = __svc("ContextActionService"),
  CAS = __svc("ContextActionService"),
  MarketplaceService = __svc("MarketplaceService"),
  MPS = __svc("MarketplaceService"),
  ProximityPromptService = __svc("ProximityPromptService"),
  PathfindingService = __svc("PathfindingService"),
  PhysicsService = __svc("PhysicsService"),
  TextChatService = __svc("TextChatService"),
  TeleportService = __svc("TeleportService"),
  Stats = __svc("Stats"),
  Debris = __svc("Debris"),
  VirtualInputManager = __svc("VirtualInputManager"),
  VirtualUser = __svc("VirtualUser"),
  CurrentCamera = Camera,
}
local __logs = {}
local function __appendLog(...)
  local parts = {}
  for i = 1, select("#", ...) do
    parts[i] = tostring(select(i, ...))
  end
  __logs[#__logs + 1] = table.concat(parts, "\t")
end
local print = __appendLog
local warn = __appendLog
local add = __appendLog
local log = __appendLog
local emit = __appendLog
local function safeGet(obj, key, default)
  if obj == nil then return default end
  local ok, v = pcall(function() return obj[key] end)
  if ok and v ~= nil then return v end
  return default
end
local function safeSet(obj, key, val)
  if obj == nil then return false, "nil_target" end
  local ok, err = pcall(function() obj[key] = val end)
  return ok, ok and nil or tostring(err)
end
local function safeCall(obj, method, ...)
  if obj == nil then return false, "nil_target" end
  local args = { ... }
  local n = select("#", ...)
  local unpackFn = (table and table.unpack) or unpack
  return pcall(function()
    local fn = obj[method]
    if type(fn) ~= "function" then error("missing_method:" .. tostring(method)) end
    return fn(obj, unpackFn(args, 1, n))
  end)
end
local function safeDestroy(obj)
  if obj == nil then return false end
  local ok = pcall(function()
    if type(obj.Destroy) == "function" then obj:Destroy()
    elseif type(obj.Remove) == "function" then obj:Remove() end
  end)
  return ok
end
local function safeNew(className, props)
  local ok, inst = pcall(Instance.new, className)
  if not ok or inst == nil then return nil, tostring(inst or "create_failed") end
  if type(props) == "table" then
    for k, v in pairs(props) do
      pcall(function() inst[k] = v end)
    end
  end
  return inst, nil
end
local function safeDrawing(drawType, props)
  if Drawing == nil or type(Drawing.new) ~= "function" then return nil, "drawing_unavailable" end
  local ok, obj = pcall(Drawing.new, drawType)
  if not ok or obj == nil then return nil, tostring(obj or "drawing_failed") end
  if type(props) == "table" then
    for k, v in pairs(props) do
      pcall(function() obj[k] = v end)
    end
  end
  return obj, nil
end
local function __sanitize(v, depth, seen)
  depth = depth or 0
  seen = seen or {}
  local t = type(v)
  if t == "nil" or t == "boolean" or t == "string" then
    return v
  elseif t == "number" then
    if v ~= v or v == math.huge or v == -math.huge then return tostring(v) end
    return v
  elseif t == "table" then
    if depth >= 5 or seen[v] then return "<table:depth_or_cycle>" end
    seen[v] = true
    local isArr = true
    local maxIdx = 0
    local count = 0
    for k, _ in pairs(v) do
      count = count + 1
      if type(k) ~= "number" or k < 1 or math.floor(k) ~= k then
        isArr = false
      elseif k > maxIdx then
        maxIdx = k
      end
    end
    if count == 0 then
      seen[v] = nil
      return {}
    end
    if isArr and maxIdx == count then
      local arr = {}
      for i = 1, math.min(count, 200) do
        arr[i] = __sanitize(v[i], depth + 1, seen)
      end
      seen[v] = nil
      return arr
    else
      local map = {}
      local n = 0
      for k, val in pairs(v) do
        n = n + 1
        if n > 200 then break end
        map[tostring(k)] = __sanitize(val, depth + 1, seen)
      end
      seen[v] = nil
      return map
    end
  else
    local tf = typeof and typeof(v) or t
    if tf == "Instance" then
      local ok, fp = pcall(function() return v:GetFullName() end)
      return ok and fp or tostring(v)
    elseif tf == "Vector3" then
      return { x = math.floor(v.X * 100 + 0.5) / 100, y = math.floor(v.Y * 100 + 0.5) / 100, z = math.floor(v.Z * 100 + 0.5) / 100 }
    elseif tf == "CFrame" then
      local p = v.Position
      return { x = math.floor(p.X * 100 + 0.5) / 100, y = math.floor(p.Y * 100 + 0.5) / 100, z = math.floor(p.Z * 100 + 0.5) / 100 }
    elseif tf == "Color3" then
      return { r = math.floor(v.R * 255 + 0.5), g = math.floor(v.G * 255 + 0.5), b = math.floor(v.B * 255 + 0.5) }
    end
    return tostring(v)
  end
end
local function __pack(...)
  return { n = select("#", ...), ... }
end
local function __probe_run()
"##;

    let epilogue = r##"
end
if type(setfenv) == "function" and type(getfenv) == "function" then
  pcall(function()
    local __orig = getfenv(__probe_run)
    local __genv = nil
    if type(getgenv) == "function" then
      local okG, g = pcall(getgenv)
      if okG and type(g) == "table" then __genv = g end
    end
    local __svcCache = {}
    local __env = setmetatable({}, {
      __index = function(_, k)
        local v = __orig[k]
        if v ~= nil then return v end
        if __genv ~= nil then
          local gv = __genv[k]
          if gv ~= nil then return gv end
        end
        local al = __aliases[k]
        if al ~= nil then return al end
        if k == "Character" then
          return LocalPlayer and LocalPlayer.Character or nil
        elseif k == "PlayerGui" then
          return LocalPlayer and LocalPlayer:FindFirstChildOfClass("PlayerGui") or nil
        elseif k == "Backpack" then
          return LocalPlayer and LocalPlayer:FindFirstChildOfClass("Backpack") or nil
        elseif k == "Mouse" then
          if not LocalPlayer then return nil end
          local okM, m = pcall(function() return LocalPlayer:GetMouse() end)
          return okM and m or nil
        end
        if type(k) == "string" and string.match(k, "^[A-Z][A-Za-z0-9]+$") then
          if __svcCache[k] ~= nil then
            return __svcCache[k] or nil
          end
          local okS, s = pcall(function() return game:GetService(k) end)
          if okS and s ~= nil then
            __svcCache[k] = s
            return s
          end
          __svcCache[k] = false
        end
        return nil
      end,
    })
    setfenv(__probe_run, __env)
  end)
end
local __raw = __pack(pcall(__probe_run))
if not __raw[1] then
  local __errStr = tostring(__raw[2] or "runtime_error")
  local __payload = {
    __probe_runtime_error = true,
    error = __errStr,
    partial_logs = #__logs > 0 and table.concat(__logs, "\n") or nil,
  }
  local __okE, __enc = pcall(function() return HttpService:JSONEncode(__sanitize(__payload)) end)
  if __okE then return __enc end
  error(__errStr, 0)
end
local __rn = __raw.n - 1
if (__rn == 0 or (__rn == 1 and __raw[2] == nil)) and #__logs > 0 then
  return table.concat(__logs, "\n")
end
if __rn == 1 and type(__raw[2]) == "table" then
  local __ok, __enc = pcall(function() return HttpService:JSONEncode(__sanitize(__raw[2])) end)
  if __ok then return __enc end
end
local __unpack = (table and table.unpack) or unpack
return __unpack(__raw, 2, __raw.n)"##;

    let preamble_lines = preamble.lines().count();
    let mut out = String::with_capacity(preamble.len() + clean.len() + epilogue.len());
    out.push_str(preamble);
    out.push_str(clean);
    out.push_str(epilogue);
    (out, preamble_lines)
}

fn tool_list_workspace_files(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Some((chat, _)) = state.store.get_chat(chat_id).ok().flatten() else {
        return (
            false,
            "ไม่พบแชท".into(),
            json!({ "ok": false, "error": "chat not found" }),
        );
    };
    let Some(dir_str) = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            false,
            "ยังไม่ได้เชื่อมโฟลเดอร์กับแชทนี้".into(),
            json!({ "ok": false, "error": "no workspace directory linked" }),
        );
    };
    let subpath = args["subpath"].as_str();
    let max_depth = args["max_depth"].as_u64().unwrap_or(3) as usize;
    match crate::workspace_fs::list_workspace_tree(
        std::path::Path::new(dir_str),
        subpath,
        max_depth,
        200,
    ) {
        Ok(val) => {
            let count = val["count"].as_u64().unwrap_or(0);
            (true, format!("พบ {count} รายการในโฟลเดอร์งาน"), val)
        }
        Err(e) => (
            false,
            format!("อ่านรายการไฟล์ไม่สำเร็จ: {e}"),
            json!({ "ok": false, "error": e.to_string() }),
        ),
    }
}

fn tool_read_workspace_file(state: &AppState, chat_id: &str, args: &Value) -> (bool, String, Value) {
    let Some((chat, _)) = state.store.get_chat(chat_id).ok().flatten() else {
        return (
            false,
            "ไม่พบแชท".into(),
            json!({ "ok": false, "error": "chat not found" }),
        );
    };
    let Some(dir_str) = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            false,
            "ยังไม่ได้เชื่อมโฟลเดอร์กับแชทนี้".into(),
            json!({ "ok": false, "error": "no workspace directory linked" }),
        );
    };
    let path = args["path"].as_str().unwrap_or("").trim();
    if path.is_empty() {
        return (
            false,
            "ต้องระบุ path ของไฟล์".into(),
            json!({ "ok": false, "error": "missing path" }),
        );
    }
    let start_line = args["start_line"].as_u64().map(|n| n as usize);
    let end_line = args["end_line"].as_u64().map(|n| n as usize);
    match crate::workspace_fs::read_workspace_text(
        std::path::Path::new(dir_str),
        path,
        start_line,
        end_line,
    ) {
        Ok(val) => {
            let lines = val["total_lines"].as_u64().unwrap_or(0);
            (true, format!("อ่าน {path} ({lines} บรรทัด)"), val)
        }
        Err(e) => (
            false,
            format!("อ่านไฟล์ไม่สำเร็จ: {e}"),
            json!({ "ok": false, "error": e.to_string() }),
        ),
    }
}
