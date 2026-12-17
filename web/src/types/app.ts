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
  created_at: string;
  updated_at: string;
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

export interface BootstrapPayload {
  chats: ChatSummary[];
  providers: ProviderConfig[];
  skills?: SkillRecord[];
  settings: AppSettings;
  opencode: OpenCodeStatus;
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
