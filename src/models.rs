use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobloxPlayerInfo {
    #[serde(default, alias = "userId")]
    pub user_id: i64,
    #[serde(default)]
    pub username: String,
    #[serde(default, alias = "displayName")]
    pub display_name: String,
    #[serde(default, alias = "avatarUrl")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobloxGameInfo {
    #[serde(default, alias = "gameId")]
    pub game_id: String,
    #[serde(default, alias = "placeId")]
    pub place_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub creator: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentItem {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: usize,
    pub kind: String, // "code" | "image"
    #[serde(default)]
    pub content_text: Option<String>,
    #[serde(default)]
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub session_code: String,
    pub roblox_token: String,
    pub provider_id: String,
    pub model: String,
    pub opencode_session_id: Option<String>,
    pub connected: bool,
    pub player: Option<RobloxPlayerInfo>,
    pub game: Option<RobloxGameInfo>,
    pub executor: String,
    pub connected_at: Option<String>,
    pub last_heartbeat_at: Option<String>,
    pub snapshot_updated_at: Option<String>,
    pub instance_count: usize,
    pub accessible_services: usize,
    pub total_services: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: String,
    pub chat_id: String,
    pub role: String, // "user" | "assistant" | "system"
    pub content: String,
    #[serde(default)]
    pub attachments: Vec<AttachmentItem>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub usage: Option<Value>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobloxCommand {
    pub id: String,
    pub chat_id: String,
    #[serde(rename = "type")]
    pub cmd_type: String, // "scan" | "execute" | "ping"
    pub payload: Value,
    pub status: String, // "queued" | "dispatched" | "done" | "error"
    pub result: Option<Value>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatDetail {
    pub chat: ChatSummary,
    pub snapshot: Option<Value>,
    pub messages: Vec<MessageRecord>,
    pub commands: Vec<RobloxCommand>,
    pub loader_url: String,
    pub loader_snippet: String,
    pub studio_plugin_url: String,
    pub is_generating: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: String, // "openai_compat" | "anthropic" | "ollama"
    pub base_url: String,
    pub api_key: String,
    pub default_model: String,
    pub models: Vec<String>,
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub content: String,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
    #[serde(default)]
    pub always_active: bool,
    #[serde(default)]
    pub linked_skill_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub bridge_port: u16,
    pub public_base_url: String,
    pub max_depth: u32,
    pub max_nodes: u32,
    pub theme: String,    // "dark" | "light"
    pub ui_scale: String, // "sm" | "md" | "lg"
    pub opencode_bin: String,
    pub opencode_mode: String, // "cli" | "server"
    pub opencode_server_url: String,
    pub opencode_server_port: u16,
    pub opencode_workspace: String,
    pub auto_scan_on_connect: bool,
    pub include_snapshot_in_prompt: bool,
    #[serde(default)]
    pub custom_system_prompt: String,
    #[serde(default = "default_prompt_mode")]
    pub custom_system_prompt_mode: String, // "prepend" | "replace"
}

fn default_prompt_mode() -> String {
    "prepend".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            bridge_port: 18840,
            public_base_url: String::new(),
            max_depth: 3,
            max_nodes: 300,
            theme: "dark".into(),
            ui_scale: "md".into(),
            opencode_bin: String::new(),
            opencode_mode: "cli".into(),
            opencode_server_url: "http://127.0.0.1:4096".into(),
            opencode_server_port: 4096,
            opencode_workspace: String::new(),
            auto_scan_on_connect: true,
            include_snapshot_in_prompt: true,
            custom_system_prompt: String::new(),
            custom_system_prompt_mode: "prepend".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCodeStatus {
    pub available: bool,
    pub binary_path: String,
    pub version: String,
    pub mode: String,
    pub server_running: bool,
    pub server_url: String,
    pub models: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SseEvent {
    pub event: String,
    pub chat_id: Option<String>,
    pub data: Value,
}
