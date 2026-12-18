export interface RobloxPlayerInfo {
  user_id: number;
  username: string;
  display_name: string;
  avatar_url: string;
}

export interface RobloxGameInfo {
  game_id: string;
  place_id: string;
  name: string;
  creator: string;
}

export interface AttachmentItem {
  id: string;
  name: string;
  mime_type: string;
  size: number;
  kind: 'code' | 'image';
  content_text?: string;
  data_url?: string;
}

export interface ChatSummary {
  id: string;
  title: string;
  session_code: string;
  roblox_token: string;
  provider_id: string;
  model: string;
  opencode_session_id?: string | null;
  connected: boolean;
  player?: RobloxPlayerInfo | null;
  game?: RobloxGameInfo | null;
  executor: string;
  connected_at?: string | null;
  last_heartbeat_at?: string | null;
  snapshot_updated_at?: string | null;
  instance_count: number;
  accessible_services: number;
  total_services: number;
  workspace_dir?: string | null;
  workspace_write_policy?: 'ask' | 'auto_workspace' | 'deny';
  created_at: string;
  updated_at: string;
}

export interface FileApprovalPayload {
  approval_id: string;
  chat_id: string;
  tool_call_id: string;
  action: 'write_file' | 'edit_file' | 'create_folder' | string;
  requested_path: string;
  resolved_path: string;
  workspace_dir?: string | null;
  exists: boolean;
  is_new_folder: boolean;
  reason: string;
  content_preview: string;
  diff_preview?: string | null;
  bytes: number;
  created_at: string;
}

export interface PlanStep {
  title: string;
  status: 'pending' | 'in_progress' | 'done' | 'skipped' | 'failed';
}

export interface ToolCallActivity {
  id: string;
  name: string;
  running_label?: string;
  done_label?: string;
  arguments?: Record<string, unknown>;
  status?: 'running' | 'done' | 'error';
  ok?: boolean;
  summary?: string;
  output_preview?: string;
  started_at_ms?: number;
  duration_ms?: number;
}

export interface MessageRecord {
  id: string;
  chat_id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  attachments: AttachmentItem[];
  provider_id?: string | null;
  model?: string | null;
  usage?: Record<string, unknown> | null;
  created_at: string;
}

export interface RobloxCommand {
  id: string;
  chat_id: string;
  type: 'scan' | 'execute' | 'ping';
  payload: Record<string, unknown>;
  status: 'queued' | 'dispatched' | 'done' | 'error';
  result?: { ok?: boolean; output?: string; error?: string; totalNodes?: number } | null;
  created_at: string;
  updated_at: string;
}

export interface DexNode {
  name: string;
  className: string;
  path: string;
  depth?: number;
  accessible?: boolean;
  childCount?: number;
  truncated?: boolean;
  error?: string;
  properties?: Record<string, unknown>;
  children?: DexNode[];
}

export interface DexServiceNode {
  name: string;
  path: string;
  accessible: boolean;
  truncated?: boolean;
  error?: string;
  children?: DexNode[];
}

export interface SnapshotData {
  capturedAt?: number;
  services?: DexServiceNode[];
  stats?: {
    totalNodes?: number;
    accessibleServices?: number;
    inaccessibleServices?: number;
    truncated?: boolean;
  };
}

export interface ChatDetail {
  chat: ChatSummary;
  snapshot?: SnapshotData | null;
  messages: MessageRecord[];
  commands: RobloxCommand[];
  loader_url: string;
  loader_snippet: string;
  studio_plugin_url: string;
  is_generating?: boolean;
}

export interface SkillRecord {
  id: string;
  name: string;
  description: string;
  content: string;
  enabled: boolean;
  always_active: boolean;
  linked_skill_ids?: string[];
  created_at: string;
  updated_at: string;
}

export interface ProviderConfig {
  id: string;
  name: string;
  kind: 'openai_compat' | 'anthropic' | 'ollama';
  base_url: string;
  api_key: string;
  default_model: string;
  models: string[];
  enabled: boolean;
  created_at: string;
}

export interface AppSettings {
  bridge_port: number;
  public_base_url: string;
  max_depth: number;
  max_nodes: number;
  theme: 'dark' | 'light';
  ui_scale: 'sm' | 'md' | 'lg';
  opencode_bin: string;
  opencode_mode: 'cli' | 'server';
  opencode_server_url: string;
  opencode_server_port: number;
  opencode_workspace: string;
  auto_scan_on_connect: boolean;
  include_snapshot_in_prompt: boolean;
  custom_system_prompt: string;
  custom_system_prompt_mode: 'prepend' | 'replace';
  account_rotation_strategy?: 'priority' | 'round_robin';
  auto_start_router9?: boolean;
  auto_connect_router9?: boolean;
  gateway_port?: number;
  gateway_auto_start?: boolean;
  rtk_enabled?: boolean;
  gateway_require_auth?: boolean;
}

export interface ComboEntry {
  provider_id: string;
  model: string;
  weight?: number;
  enabled: boolean;
}

export interface ComboRecord {
  id: string;
  name: string;
  strategy: 'fallback' | 'round_robin' | string;
  entries: ComboEntry[];
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface GatewayApiKeyPublic {
  id: string;
  name: string;
  key_prefix: string;
  encrypted: boolean;
  rtk_enabled: boolean;
  enabled: boolean;
  total_requests: number;
  total_tokens: number;
  saved_tokens: number;
  created_at: string;
  last_used_at?: string | null;
}

export interface RequestLogRecord {
  id: string;
  source: string;
  api_format: string;
  combo_name?: string | null;
  provider_id: string;
  account_id?: string | null;
  model: string;
  status_code: number;
  stream: boolean;
  input_tokens: number;
  output_tokens: number;
  saved_tokens: number;
  latency_ms: number;
  error_text: string;
  created_at: string;
}

export interface GatewayStatsSummary {
  total_requests: number;
  success_requests: number;
  error_requests: number;
  total_input_tokens: number;
  total_output_tokens: number;
  total_saved_tokens: number;
  avg_latency_ms: number;
  by_provider: Array<{
    provider_id: string;
    requests: number;
    errors: number;
    tokens: number;
    saved_tokens: number;
  }>;
}

export interface ConnectedToolView {
  tool: string;
  label: string;
  config_path: string;
  configured: boolean;
  base_url: string;
  masked_key: string;
  model: string;
  has_backup: boolean;
}

export interface CatalogData {
  provider_presets: Array<{
    id: string;
    name: string;
    kind: 'openai_compat' | 'anthropic' | 'ollama';
    base_url: string;
    default_model: string;
    subtitle: string;
  }>;
  skill_templates: Array<{
    id: string;
    name: string;
    description: string;
    always_active: boolean;
    content: string;
  }>;
  cli_account_targets?: Array<{ id: string; label: string }>;
}

export interface AiAccountPublic {
  id: string;
  provider_id: string;
  label: string;
  auth_kind: 'cli_profile' | 'oauth_key' | 'api_key' | string;
  has_secret: boolean;
  encrypted: boolean;
  profile_dir: string;
  profile_logged_in: boolean;
  account_hint: string;
  priority: number;
  enabled: boolean;
  status: 'active' | 'cooldown' | 'error' | 'disabled' | string;
  rate_limited_until?: string | null;
  cooldown_remaining_secs: number;
  backoff_level: number;
  model_locks: Record<string, string>;
  success_count: number;
  error_count: number;
  last_used_at?: string | null;
  last_error: string;
  created_at: string;
  updated_at: string;
}

export interface OpenCodeStatus {
  available: boolean;
  binary_path: string;
  version: string;
  mode: string;
  server_running: boolean;
  server_url: string;
  models: string[];
  error?: string | null;
}

export interface CliAgentStatus {
  id: string;
  name: string;
  vendor: string;
  binary_name: string;
  available: boolean;
  logged_in_hint: boolean;
  binary_path: string;
  version: string;
  login_command: string;
  install_command: string;
  models: string[];
  default_model: string;
  mcp_supported: boolean;
}

export interface Router9Status {
  installed: boolean;
  running: boolean;
  managed: boolean;
  synced?: boolean;
  synced_count?: number;
  binary_path: string;
  base_url: string;
  dashboard_url: string;
  models: string[];
  matched_models: string[];
  combos?: string[];
  error?: string | null;
}

export interface BootstrapPayload {
  chats: ChatSummary[];
  providers: ProviderConfig[];
  accounts?: AiAccountPublic[];
  skills?: SkillRecord[];
  combos?: ComboRecord[];
  gateway_keys?: GatewayApiKeyPublic[];
  gateway_stats?: GatewayStatsSummary;
  connected_tools?: ConnectedToolView[];
  catalog?: CatalogData;
  settings: AppSettings;
  opencode: OpenCodeStatus;
  cli_agents?: CliAgentStatus[];
  router9?: Router9Status;
  server: {
    port: number;
    base_url: string;
  };
}

export interface SseEnvelope {
  event: string;
  chat_id?: string | null;
  data: Record<string, unknown>;
}
