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
    #[serde(default)]
    pub workspace_dir: Option<String>,
    #[serde(default = "default_write_policy")]
    pub workspace_write_policy: String, // "ask" | "auto_workspace" | "deny"
    pub created_at: String,
    pub updated_at: String,
}

fn default_write_policy() -> String {
    "ask".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileApprovalPayload {
    pub approval_id: String,
    pub chat_id: String,
    pub tool_call_id: String,
    pub action: String, // "write_file" | "edit_file" | "create_folder"
    pub requested_path: String,
    pub resolved_path: String,
    pub workspace_dir: Option<String>,
    pub exists: bool,
    pub is_new_folder: bool,
    pub reason: String,
    pub content_preview: String,
    pub diff_preview: Option<String>,
    pub bytes: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileApprovalDecision {
    pub decision: String, // "approve_once" | "approve_and_trust" | "deny"
    #[serde(default)]
    pub override_dir: Option<String>,
    #[serde(default)]
    pub override_filename: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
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
    #[serde(default = "default_rotation_strategy")]
    pub account_rotation_strategy: String, // "priority" | "round_robin"
    #[serde(default)]
    pub auto_start_router9: bool,
    #[serde(default = "default_true_flag")]
    pub auto_connect_router9: bool,
    #[serde(default = "default_gateway_port")]
    pub gateway_port: u16,
    #[serde(default)]
    pub gateway_auto_start: bool,
    #[serde(default = "default_true_flag")]
    pub rtk_enabled: bool,
    #[serde(default)]
    pub gateway_require_auth: bool,
}

fn default_prompt_mode() -> String {
    "prepend".into()
}

fn default_rotation_strategy() -> String {
    "priority".into()
}

fn default_gateway_port() -> u16 {
    20130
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
            account_rotation_strategy: "priority".into(),
            auto_start_router9: false,
            auto_connect_router9: true,
            gateway_port: 20130,
            gateway_auto_start: false,
            rtk_enabled: true,
            gateway_require_auth: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiAccountRecord {
    pub id: String,
    pub provider_id: String,
    pub label: String,
    pub auth_kind: String, // "cli_profile" | "oauth_key" | "api_key"
    pub secret_enc: String,
    pub profile_dir: String,
    pub account_hint: String,
    pub priority: i32,
    pub enabled: bool,
    pub status: String, // "active" | "cooldown" | "error" | "disabled"
    pub rate_limited_until: Option<String>,
    pub backoff_level: u32,
    pub model_locks: std::collections::HashMap<String, String>,
    pub success_count: u64,
    pub error_count: u64,
    pub last_used_at: Option<String>,
    pub last_error: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Safe public view of an AI account sent to the UI (never includes decrypted secret).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiAccountPublic {
    pub id: String,
    pub provider_id: String,
    pub label: String,
    pub auth_kind: String,
    pub has_secret: bool,
    pub encrypted: bool,
    pub profile_dir: String,
    pub profile_logged_in: bool,
    pub account_hint: String,
    pub priority: i32,
    pub enabled: bool,
    pub status: String,
    pub rate_limited_until: Option<String>,
    pub cooldown_remaining_secs: i64,
    pub backoff_level: u32,
    pub model_locks: std::collections::HashMap<String, String>,
    pub success_count: u64,
    pub error_count: u64,
    pub last_used_at: Option<String>,
    pub last_error: String,
    pub created_at: String,
    pub updated_at: String,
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
pub struct ComboEntry {
    pub provider_id: String,
    pub model: String,
    #[serde(default = "default_combo_weight")]
    pub weight: u32,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
}

fn default_combo_weight() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComboRecord {
    pub id: String,
    pub name: String,
    #[serde(default = "default_combo_strategy")]
    pub strategy: String, // "fallback" | "round_robin"
    #[serde(default)]
    pub entries: Vec<ComboEntry>,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

fn default_combo_strategy() -> String {
    "fallback".into()
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct GatewayApiKeyRecord {
    pub id: String,
    pub name: String,
    pub key_hash: String,
    pub key_prefix: String,
    pub secret_enc: String,
    pub rtk_enabled: bool,
    pub enabled: bool,
    pub total_requests: u64,
    pub total_tokens: u64,
    pub saved_tokens: u64,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayApiKeyPublic {
    pub id: String,
    pub name: String,
    pub key_prefix: String,
    pub encrypted: bool,
    pub rtk_enabled: bool,
    pub enabled: bool,
    pub total_requests: u64,
    pub total_tokens: u64,
    pub saved_tokens: u64,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogRecord {
    pub id: String,
    pub source: String,
    pub api_format: String,
    pub api_key_id: Option<String>,
    pub combo_name: Option<String>,
    pub provider_id: String,
    pub account_id: Option<String>,
    pub model: String,
    pub status_code: u16,
    pub stream: bool,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub saved_tokens: u64,
    pub latency_ms: u64,
    pub error_text: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayStatsSummary {
    pub total_requests: u64,
    pub success_requests: u64,
    pub error_requests: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_saved_tokens: u64,
    pub avg_latency_ms: u64,
    pub by_provider: Vec<ProviderUsageStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderUsageStat {
    pub provider_id: String,
    pub requests: u64,
    pub errors: u64,
    pub tokens: u64,
    pub saved_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SseEvent {
    pub event: String,
    pub chat_id: Option<String>,
    pub data: Value,
}
