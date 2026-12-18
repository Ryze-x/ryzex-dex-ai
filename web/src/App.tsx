import * as React from 'react';
import {
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  FileCode2,
  FileText,
  Image as ImageIcon,
  Layers,
  Loader2,
  Paperclip,
  Pencil,
  RotateCcw,
  Slash,
  Sparkles,
  Square,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import { ResizeHandle, cn } from './framework/primitives';
import { apiFetch, subscribeEvents } from './lib/api';
import type {
  AppSettings,
  AttachmentItem,
  BootstrapPayload,
  CatalogData,
  ChatDetail,
  ChatSummary,
  CliAgentStatus,
  ComboRecord,
  ConnectedToolView,
  DexNode,
  FileApprovalPayload,
  GatewayApiKeyPublic,
  GatewayStatsSummary,
  MessageRecord,
  OpenCodeStatus,
  PlanStep,
  ProviderConfig,
  RobloxCommand,
  Router9Status,
  SkillRecord,
  SnapshotData,
  ToolCallActivity,
} from './types/app';
import { AgentActivityTimeline } from './components/AgentActivityTimeline';
import { ChatSidebar } from './components/ChatSidebar';
import { ConnectionCard } from './components/ConnectionCard';
import { DeleteChatModal } from './components/DeleteChatModal';
import { DexExplorerPanel } from './components/DexExplorerPanel';
import { FileApprovalCard } from './components/FileApprovalCard';
import { MacTitlebar } from './components/MacTitlebar';
import { WorkspacePicker } from './components/WorkspacePicker';
import { MarkdownMessage } from './components/MarkdownMessage';
import { ModelPicker } from './components/ModelPicker';
import { SkillPicker } from './components/SkillPicker';
import {
  SlashCommandMenu,
  buildSlashItems,
  extractSlashToken,
  type SlashItem,
} from './components/SlashCommandMenu';
import { SettingsModal, type SettingsTab } from './components/SettingsModal';

const QUICK_PROMPTS = [
  'เช็คชื่อเกม, Place ID, ชื่อตัวรัน (Executor) และฟังก์ชันที่รองรับทั้งหมดตอนนี้',
  'สแกนโครงสร้างเกม (Map / Workspace / Remotes) และค้นหาข้อมูลระบบเกมนี้จากเว็บ',
  'ตรวจสอบ Services, Folders และจุดสำคัญใน Workspace',
  'เช็คความสามารถตัวรัน แล้วสร้างสคริปต์ UI แสดงสถานะและพิกัดผู้เล่นแบบเรียลไทม์',
];

const DEFAULT_SETTINGS: AppSettings = {
  bridge_port: 18840,
  public_base_url: '',
  max_depth: 4,
  max_nodes: 1200,
  theme: 'dark',
  ui_scale: 'md',
  opencode_bin: '',
  opencode_mode: 'cli',
  opencode_server_url: 'http://127.0.0.1:4096',
  opencode_server_port: 4096,
  opencode_workspace: '',
  auto_scan_on_connect: true,
  include_snapshot_in_prompt: true,
  custom_system_prompt: '',
  custom_system_prompt_mode: 'prepend',
  auto_connect_router9: true,
  gateway_port: 20130,
};

const DEFAULT_OPENCODE: OpenCodeStatus = {
  available: false,
  binary_path: '',
  version: '',
  mode: 'cli',
  server_running: false,
  server_url: 'http://127.0.0.1:4096',
  models: [],
};

interface QueuedMessage {
  id: string;
  content: string;
  attachments: AttachmentItem[];
  created_at: number;
}

const QUEUE_STORAGE_KEY = 'rbx_msg_queue_v1';

function loadSavedQueues(): Record<string, QueuedMessage[]> {
  try {
    const raw = window.localStorage.getItem(QUEUE_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? parsed : {};
  } catch {
    return {};
  }
}

export function App() {
  const [chats, setChats] = React.useState<ChatSummary[]>([]);
  const [activeChatId, setActiveChatId] = React.useState<string | null>(null);
  const [detail, setDetail] = React.useState<ChatDetail | null>(null);
  const [providers, setProviders] = React.useState<ProviderConfig[]>([]);
  const [skills, setSkills] = React.useState<SkillRecord[]>([]);
  const [combos, setCombos] = React.useState<ComboRecord[]>([]);
  const [gatewayKeys, setGatewayKeys] = React.useState<GatewayApiKeyPublic[]>([]);
  const [gatewayStats, setGatewayStats] = React.useState<GatewayStatsSummary | null>(null);
  const [connectedTools, setConnectedTools] = React.useState<ConnectedToolView[]>([]);
  const [catalog, setCatalog] = React.useState<CatalogData | null>(null);
  const [settings, setSettings] = React.useState<AppSettings>(DEFAULT_SETTINGS);
  const [opencode, setOpencode] = React.useState<OpenCodeStatus>(DEFAULT_OPENCODE);
  const [cliAgents, setCliAgents] = React.useState<CliAgentStatus[]>([]);
  const [router9, setRouter9] = React.useState<Router9Status | null>(null);
  const [serverPort, setServerPort] = React.useState<number>(18840);

  const [leftWidth, setLeftWidth] = React.useState(268);
  const [rightWidth, setRightWidth] = React.useState(332);
  const [nowMs, setNowMs] = React.useState(() => Date.now());
  const [scanning, setScanning] = React.useState(false);

  // Chat composer & streaming state
  const [input, setInput] = React.useState('');
  const [attachments, setAttachments] = React.useState<AttachmentItem[]>([]);
  const [streamingByChat, setStreamingByChat] = React.useState<Record<string, string>>({});
  const [toolCallsByChat, setToolCallsByChat] = React.useState<Record<string, ToolCallActivity[]>>({});
  const [planByChat, setPlanByChat] = React.useState<Record<string, PlanStep[]>>({});
  const [approvalsByChat, setApprovalsByChat] = React.useState<Record<string, FileApprovalPayload[]>>({});
  const [startedAtByChat, setStartedAtByChat] = React.useState<Record<string, number>>({});
  const [statusLabelByChat, setStatusLabelByChat] = React.useState<Record<string, string>>({});
  const [generatingByChat, setGeneratingByChat] = React.useState<Record<string, boolean>>({});
  const [compactingByChat, setCompactingByChat] = React.useState<Record<string, boolean>>({});
  const [expandedCompactIds, setExpandedCompactIds] = React.useState<Record<string, boolean>>({});
  const [resumingMsgIdByChat, setResumingMsgIdByChat] = React.useState<Record<string, string>>({});
  const [pinnedSkillIds, setPinnedSkillIds] = React.useState<string[]>([]);
  const [slashDismissed, setSlashDismissed] = React.useState(false);
  const [slashIndex, setSlashIndex] = React.useState(0);
  const [queueByChat, setQueueByChat] = React.useState<Record<string, QueuedMessage[]>>(() =>
    loadSavedQueues()
  );
  const [editingQueueId, setEditingQueueId] = React.useState<string | null>(null);
  const [editingQueueText, setEditingQueueText] = React.useState('');
  const [banner, setBanner] = React.useState<{
    kind: string;
    message: string;
    undoBackupId?: string;
  } | null>(null);
  const [workspaceFilesVersion, setWorkspaceFilesVersion] = React.useState(0);

  // Settings modal & delete confirmation modal
  const [settingsOpen, setSettingsOpen] = React.useState(false);
  const [settingsTab, setSettingsTab] = React.useState<SettingsTab>('providers');
  const [pendingDeleteChat, setPendingDeleteChat] = React.useState<ChatSummary | null>(null);
  const [deletingChat, setDeletingChat] = React.useState(false);

  const fileInputRef = React.useRef<HTMLInputElement>(null);
  const composerRef = React.useRef<HTMLTextAreaElement>(null);
  const chatScrollRef = React.useRef<HTMLDivElement>(null);
  const activeChatIdRef = React.useRef<string | null>(null);
  activeChatIdRef.current = activeChatId;
  const chatsRef = React.useRef<ChatSummary[]>([]);
  chatsRef.current = chats;
  const detailRef = React.useRef<ChatDetail | null>(null);
  detailRef.current = detail;
  const opencodeRef = React.useRef<OpenCodeStatus>(opencode);
  opencodeRef.current = opencode;
  const queueByChatRef = React.useRef<Record<string, QueuedMessage[]>>(queueByChat);
  queueByChatRef.current = queueByChat;
  const editingQueueIdRef = React.useRef<string | null>(editingQueueId);
  editingQueueIdRef.current = editingQueueId;
  const pinnedSkillIdsRef = React.useRef<string[]>(pinnedSkillIds);
  pinnedSkillIdsRef.current = pinnedSkillIds;
  const dispatchingChatsRef = React.useRef<Set<string>>(new Set());

  const persistQueues = React.useCallback((next: Record<string, QueuedMessage[]>) => {
    try {
      window.localStorage.setItem(QUEUE_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore quota errors
    }
  }, []);

  const setQueues = React.useCallback(
    (updater: (prev: Record<string, QueuedMessage[]>) => Record<string, QueuedMessage[]>) => {
      setQueueByChat((prev) => {
        const next = updater(prev);
        queueByChatRef.current = next;
        persistQueues(next);
        return next;
      });
    },
    [persistQueues]
  );

  const dispatchMessageToChat = React.useCallback(
    async (chatId: string, content: string, atts: AttachmentItem[]): Promise<boolean> => {
      if (dispatchingChatsRef.current.has(chatId)) return false;
      dispatchingChatsRef.current.add(chatId);

      const chatObj =
        (detailRef.current?.chat.id === chatId ? detailRef.current.chat : null) ||
        chatsRef.current.find((c) => c.id === chatId);
      const providerId = chatObj?.provider_id || 'opencode';
      const model =
        chatObj?.model ||
        (providerId === 'opencode' ? opencodeRef.current.models[0] || '' : '');

      setGeneratingByChat((prev) => ({ ...prev, [chatId]: true }));
      try {
        const res = await apiFetch<Record<string, unknown>>(`/api/chats/${chatId}/messages`, {
          method: 'POST',
          body: JSON.stringify({
            content,
            attachments: atts,
            provider_id: providerId,
            model,
            skill_ids: pinnedSkillIdsRef.current,
          }),
        });
        // Synchronous slash commands (e.g. queued /compact) finish immediately without an AI stream
        if ('skipped' in res || 'compacted_count' in res) {
          setGeneratingByChat((prev) => ({ ...prev, [chatId]: false }));
          if (res.skipped && typeof res.reason === 'string') {
            setBanner({ kind: 'info', message: res.reason });
          }
        }
        return true;
      } catch (e) {
        setGeneratingByChat((prev) => ({ ...prev, [chatId]: false }));
        setBanner({ kind: 'error', message: `ส่งข้อความไม่สำเร็จ: ${String(e)}` });
        return false;
      } finally {
        dispatchingChatsRef.current.delete(chatId);
      }
    },
    []
  );

  // Apply theme & scale to <html>
  React.useEffect(() => {
    const html = document.documentElement;
    html.classList.toggle('dark', settings.theme === 'dark');
    html.setAttribute('data-theme', settings.theme);
    html.setAttribute('data-ui-scale', settings.ui_scale || 'md');
  }, [settings.theme, settings.ui_scale]);

  // Restore / persist composer draft per chat so typed text never vanishes on restart
  React.useEffect(() => {
    if (!activeChatId) return;
    try {
      const saved = window.localStorage.getItem(`rbx_draft_${activeChatId}`);
      setInput(saved || '');
    } catch {
      // ignore storage errors
    }
  }, [activeChatId]);

  const updateInput = React.useCallback(
    (next: string | ((prev: string) => string)) => {
      setInput((prev) => {
        const resolved = typeof next === 'function' ? next(prev) : next;
        if (activeChatIdRef.current) {
          try {
            const key = `rbx_draft_${activeChatIdRef.current}`;
            if (resolved) window.localStorage.setItem(key, resolved);
            else window.localStorage.removeItem(key);
          } catch {
            // ignore
          }
        }
        return resolved;
      });
    },
    []
  );

  // Tick every 15s only when visible & connected so idle background uses 0% CPU
  React.useEffect(() => {
    const syncTick = () => {
      if (!document.hidden && detailRef.current?.chat.connected) {
        setNowMs(Date.now());
      }
    };
    const timer = window.setInterval(syncTick, 15000);
    const onVisible = () => {
      if (!document.hidden) setNowMs(Date.now());
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, []);

  const loadChatDetail = React.useCallback(async (id: string) => {
    try {
      const d = await apiFetch<ChatDetail>(`/api/chats/${id}`);
      if (activeChatIdRef.current === id) {
        setDetail(d);
      }
      apiFetch<{ approvals: FileApprovalPayload[] }>(`/api/chats/${id}/approvals`)
        .then((res) => {
          setApprovalsByChat((prev) => ({ ...prev, [id]: res.approvals || [] }));
        })
        .catch(() => {});
      if (d.is_generating === false && !dispatchingChatsRef.current.has(id)) {
        setGeneratingByChat((prev) => (prev[id] ? { ...prev, [id]: false } : prev));
        setResumingMsgIdByChat((prev) => {
          if (!(id in prev)) return prev;
          const next = { ...prev };
          delete next[id];
          return next;
        });
      } else if (d.is_generating === true) {
        setGeneratingByChat((prev) => (prev[id] ? prev : { ...prev, [id]: true }));
      }
    } catch (e) {
      if (activeChatIdRef.current === id) {
        setBanner({ kind: 'error', message: `โหลดแชทไม่สำเร็จ: ${String(e)}` });
      }
    }
  }, []);

  // Initial bootstrap
  React.useEffect(() => {
    apiFetch<BootstrapPayload>('/api/bootstrap')
      .then((boot) => {
        setChats(boot.chats);
        setProviders(boot.providers);
        setSkills(boot.skills || []);
        setCombos(boot.combos || []);
        setGatewayKeys(boot.gateway_keys || []);
        setGatewayStats(boot.gateway_stats || null);
        setConnectedTools(boot.connected_tools || []);
        setCatalog(boot.catalog || null);
        setSettings(boot.settings);
        setOpencode(boot.opencode);
        setCliAgents(boot.cli_agents || []);
        setRouter9(boot.router9 || null);
        setServerPort(boot.server.port);
        if (boot.chats.length > 0) {
          const first = boot.chats[0];
          setActiveChatId(first.id);
          loadChatDetail(first.id);
          // Auto-select first OpenCode model if chat has none
          if (!first.model && boot.opencode.models.length > 0) {
            apiFetch(`/api/chats/${first.id}`, {
              method: 'PATCH',
              body: JSON.stringify({
                provider_id: 'opencode',
                model: boot.opencode.models[0],
              }),
            }).catch(() => {});
          }
        }
      })
      .catch((e) => {
        setBanner({ kind: 'error', message: `เชื่อมต่อ Backend ไม่สำเร็จ: ${String(e)}` });
      });
  }, [loadChatDetail]);

  // Real-time SSE listener
  React.useEffect(() => {
    return subscribeEvents(
      (ev) => {
        const cid = ev.chat_id || null;
        const curId = activeChatIdRef.current;

        if (ev.event === 'resync') {
          if (curId) {
            void loadChatDetail(curId);
          }
          return;
        }

        if (ev.event === 'chat_created') {
        const created = ev.data as unknown as ChatSummary;
        setChats((prev) => [created, ...prev.filter((c) => c.id !== created.id)]);
      } else if (ev.event === 'chat_updated') {
        const updated = ev.data as unknown as ChatSummary;
        setChats((prev) => prev.map((c) => (c.id === updated.id ? updated : c)));
        if (curId && updated.id === curId) {
          setDetail((prev) => (prev ? { ...prev, chat: updated } : prev));
        }
      } else if (ev.event === 'chat_deleted') {
        const delId = String(ev.data.id || '');
        setChats((prev) => prev.filter((c) => c.id !== delId));
      } else if (ev.event === 'heartbeat' && cid) {
        const ts = String(ev.data.last_heartbeat_at || '');
        setChats((prev) =>
          prev.map((c) => (c.id === cid ? { ...c, connected: true, last_heartbeat_at: ts } : c))
        );
        if (curId === cid) {
          setDetail((prev) =>
            prev ? { ...prev, chat: { ...prev.chat, connected: true, last_heartbeat_at: ts } } : prev
          );
        }
      } else if (ev.event === 'snapshot_updated' && cid) {
        const snap = ev.data.snapshot as SnapshotData;
        const updated = ev.data.chat as ChatSummary;
        setScanning(false);
        setChats((prev) => prev.map((c) => (c.id === cid ? updated : c)));
        if (curId === cid) {
          setDetail((prev) => (prev ? { ...prev, chat: updated, snapshot: snap } : prev));
        }
      } else if (ev.event === 'command_updated' && cid) {
        const cmd = ev.data as unknown as RobloxCommand;
        if (curId === cid) {
          setDetail((prev) => {
            if (!prev) return prev;
            const filtered = prev.commands.filter((c) => c.id !== cmd.id);
            return { ...prev, commands: [cmd, ...filtered].slice(0, 30) };
          });
        }
      } else if (ev.event === 'message_created' && cid) {
        const msg = ev.data as unknown as MessageRecord;
        if (curId === cid) {
          setDetail((prev) => {
            if (!prev) return prev;
            const exists = prev.messages.some((m) => m.id === msg.id);
            return {
              ...prev,
              messages: exists
                ? prev.messages.map((m) => (m.id === msg.id ? msg : m))
                : [...prev.messages, msg],
            };
          });
        }
      } else if (ev.event === 'ai_start' && cid) {
        const started = Number(ev.data.started_at_ms || Date.now());
        const resumingId =
          typeof ev.data.resuming_message_id === 'string' && ev.data.resuming_message_id
            ? ev.data.resuming_message_id
            : '';
        const seedCalls = Array.isArray(ev.data.seed_tool_calls)
          ? (ev.data.seed_tool_calls as ToolCallActivity[])
          : [];
        const seedPlan = Array.isArray(ev.data.seed_plan_steps)
          ? (ev.data.seed_plan_steps as PlanStep[])
          : [];
        setGeneratingByChat((prev) => ({ ...prev, [cid]: true }));
        setResumingMsgIdByChat((prev) => {
          const next = { ...prev };
          if (resumingId) next[cid] = resumingId;
          else delete next[cid];
          return next;
        });
        setStreamingByChat((prev) => ({ ...prev, [cid]: '' }));
        setToolCallsByChat((prev) => ({ ...prev, [cid]: seedCalls }));
        setPlanByChat((prev) => ({ ...prev, [cid]: seedPlan }));
        setStartedAtByChat((prev) => ({ ...prev, [cid]: started }));
        setStatusLabelByChat((prev) => ({
          ...prev,
          [cid]: resumingId ? 'Resuming from saved checkpoint...' : 'Thinking and planning...',
        }));
      } else if (ev.event === 'ai_status' && cid) {
        const label = String(ev.data.label || '');
        if (label) {
          setStatusLabelByChat((prev) => ({ ...prev, [cid]: label }));
        }
      } else if (ev.event === 'ai_plan' && cid) {
        if (Array.isArray(ev.data.steps)) {
          setPlanByChat((prev) => ({ ...prev, [cid]: ev.data.steps as PlanStep[] }));
        }
      } else if (ev.event === 'ai_reset_stream' && cid) {
        setStreamingByChat((prev) => ({ ...prev, [cid]: '' }));
      } else if (ev.event === 'ai_delta' && cid) {
        const delta = String(ev.data.delta || '');
        setStreamingByChat((prev) => ({ ...prev, [cid]: (prev[cid] || '') + delta }));
      } else if (ev.event === 'ai_tool_call' && cid) {
        const item: ToolCallActivity = {
          id: String(ev.data.id || `tc_${Date.now()}`),
          name: String(ev.data.name || 'tool'),
          running_label: typeof ev.data.running_label === 'string' ? ev.data.running_label : undefined,
          arguments: (ev.data.arguments as Record<string, unknown>) || {},
          status: 'running',
          started_at_ms: Number(ev.data.started_at_ms || Date.now()),
        };
        setToolCallsByChat((prev) => ({
          ...prev,
          [cid]: [...(prev[cid] || []).filter((t) => t.id !== item.id), item],
        }));
      } else if (ev.event === 'ai_tool_result' && cid) {
        const id = String(ev.data.id || '');
        const ok = Boolean(ev.data.ok);
        const updatedItem: ToolCallActivity = {
          id,
          name: String(ev.data.name || 'tool'),
          running_label: typeof ev.data.running_label === 'string' ? ev.data.running_label : undefined,
          done_label: typeof ev.data.done_label === 'string' ? ev.data.done_label : undefined,
          arguments: (ev.data.arguments as Record<string, unknown>) || {},
          status: ok ? 'done' : 'error',
          ok,
          summary: String(ev.data.summary || ''),
          output_preview: typeof ev.data.output_preview === 'string' ? ev.data.output_preview : undefined,
          duration_ms: Number(ev.data.duration_ms || 0),
        };
        setToolCallsByChat((prev) => {
          const cur = prev[cid] || [];
          const exists = cur.some((t) => t.id === id);
          return {
            ...prev,
            [cid]: exists ? cur.map((t) => (t.id === id ? updatedItem : t)) : [...cur, updatedItem],
          };
        });
      } else if ((ev.event === 'ai_done' || ev.event === 'ai_error') && cid) {
        const msg = ev.data.message as MessageRecord | undefined;
        setGeneratingByChat((prev) => ({ ...prev, [cid]: false }));
        setResumingMsgIdByChat((prev) => {
          if (!(cid in prev)) return prev;
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        setStreamingByChat((prev) => {
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        setToolCallsByChat((prev) => {
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        setPlanByChat((prev) => {
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        setStartedAtByChat((prev) => {
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        setStatusLabelByChat((prev) => {
          const next = { ...prev };
          delete next[cid];
          return next;
        });
        if (msg && curId === cid) {
          setDetail((prev) => {
            if (!prev) return prev;
            const exists = prev.messages.some((m) => m.id === msg.id);
            return {
              ...prev,
              messages: exists
                ? prev.messages.map((m) => (m.id === msg.id ? msg : m))
                : [...prev.messages, msg],
            };
          });
        }

        // Auto-dispatch next queued message when a turn finishes cleanly
        if (ev.event === 'ai_done') {
          window.setTimeout(() => {
            const list = queueByChatRef.current[cid] || [];
            if (list.length === 0) return;
            const head = list[0];
            if (editingQueueIdRef.current === head.id) return;
            setQueues((prev) => {
              const cur = prev[cid] || [];
              if (cur.length === 0 || cur[0].id !== head.id) return prev;
              const rest = cur.slice(1);
              const next = { ...prev };
              if (rest.length > 0) next[cid] = rest;
              else delete next[cid];
              return next;
            });
            void dispatchMessageToChat(cid, head.content, head.attachments);
          }, 120);
        }
      } else if (ev.event === 'file_approval_requested' && cid) {
        const apr = ev.data as unknown as FileApprovalPayload;
        if (apr?.approval_id) {
          setApprovalsByChat((prev) => ({
            ...prev,
            [cid]: [...(prev[cid] || []).filter((a) => a.approval_id !== apr.approval_id), apr],
          }));
        }
      } else if (ev.event === 'file_approval_resolved' && cid) {
        const aprId = String(ev.data.approval_id || '');
        if (aprId) {
          setApprovalsByChat((prev) => ({
            ...prev,
            [cid]: (prev[cid] || []).filter((a) => a.approval_id !== aprId),
          }));
        }
      } else if (ev.event === 'oauth_completed') {
        const list = ev.data.providers as ProviderConfig[] | undefined;
        if (Array.isArray(list)) {
          setProviders(list);
        }
        setBanner({
          kind: 'info',
          message: `ล็อกอิน ${String(ev.data.provider || 'OAuth')} และพร้อมใช้งานแล้ว`,
        });
      } else if (ev.event === 'router9_updated') {
        const list = ev.data.providers as ProviderConfig[] | undefined;
        if (Array.isArray(list)) {
          setProviders(list);
        }
        const r9 = ev.data.router9 as Router9Status | undefined;
        if (r9) {
          setRouter9(r9);
        }
      } else if (ev.event === 'workspace_files_changed') {
        setWorkspaceFilesVersion((v) => v + 1);
        const bakId = typeof ev.data.backup_id === 'string' ? ev.data.backup_id : undefined;
        const fpath = typeof ev.data.path === 'string' ? ev.data.path : undefined;
        if (bakId && fpath && (!cid || cid === curId)) {
          setBanner({
            kind: 'info',
            message: `บันทึกทับไฟล์ ${fpath} แล้ว (มีสำรองเดิมให้ย้อนกลับได้)`,
            undoBackupId: bakId,
          });
        }
      } else if (ev.event === 'oauth_failed') {
        setBanner({
          kind: 'error',
          message: `ล็อกอิน ${String(ev.data.provider || 'OAuth')} ไม่สำเร็จ: ${String(ev.data.error || '')}`,
        });
      } else if (ev.event === 'banner') {
        if (!cid || cid === curId) {
          const raw = String(ev.data.message || '').replace(/\s+/g, ' ').trim();
          const clipped = raw.length > 160 ? `${raw.slice(0, 160)}...` : raw;
          setBanner({
            kind: String(ev.data.kind || 'info'),
            message: clipped,
          });
        }
      }
      },
      () => {
        const curId = activeChatIdRef.current;
        if (curId) {
          void loadChatDetail(curId);
        }
      }
    );
  }, [loadChatDetail]);

  // Auto-dismiss non-error banners after 6s so they never linger
  React.useEffect(() => {
    if (!banner || banner.kind === 'error') return;
    const t = window.setTimeout(() => setBanner(null), 6000);
    return () => window.clearTimeout(t);
  }, [banner]);

  // Auto-scroll chat on new messages / streaming (respect manual scroll-up)
  const activeStreaming = activeChatId ? streamingByChat[activeChatId] || '' : '';
  const activeToolCalls = activeChatId ? toolCallsByChat[activeChatId] || [] : [];
  const activePlanSteps = activeChatId ? planByChat[activeChatId] || [] : [];
  const activeApprovals = activeChatId ? approvalsByChat[activeChatId] || [] : [];
  const activeStartedAt = activeChatId ? startedAtByChat[activeChatId] : undefined;
  const activeStatusLabel = activeChatId ? statusLabelByChat[activeChatId] : undefined;
  const activeGenerating = activeChatId ? Boolean(generatingByChat[activeChatId]) : false;

  React.useEffect(() => {
    const el = chatScrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [detail?.messages.length]);

  React.useEffect(() => {
    const el = chatScrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    if (distanceFromBottom < 180) {
      el.scrollTop = el.scrollHeight;
    }
  }, [activeStreaming, activeToolCalls.length]);

  const handleSelectChat = (id: string) => {
    setActiveChatId(id);
    setBanner(null);
    loadChatDetail(id);
  };

  const handleCreateChat = async () => {
    const cur = detailRef.current?.chat || chats.find((c) => c.id === activeChatId);
    const enabledProv = providers.find((p) => p.enabled !== false);
    const defaultProv =
      (cur?.provider_id && cur.provider_id.trim()) ||
      enabledProv?.id ||
      (opencode.models.length > 0 ? 'opencode' : 'opencode');
    const defaultModel =
      (cur?.model && cur.model.trim()) ||
      (defaultProv === 'opencode'
        ? opencode.models[0] || ''
        : enabledProv?.default_model || enabledProv?.models[0] || '');
    try {
      const res = await apiFetch<{ chat: ChatSummary }>('/api/chats', {
        method: 'POST',
        body: JSON.stringify({
          title: 'Roblox Chat',
          provider_id: defaultProv,
          model: defaultModel,
        }),
      });
      setChats((prev) => [res.chat, ...prev.filter((c) => c.id !== res.chat.id)]);
      setActiveChatId(res.chat.id);
      loadChatDetail(res.chat.id);
    } catch (e) {
      setBanner({ kind: 'error', message: `สร้างแชทใหม่ไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleRenameChat = async (id: string, title: string) => {
    try {
      await apiFetch(`/api/chats/${id}`, {
        method: 'PATCH',
        body: JSON.stringify({ title }),
      });
    } catch {
      // ignore
    }
  };

  const handleDeleteChat = async (id: string) => {
    setDeletingChat(true);
    try {
      await apiFetch(`/api/chats/${id}`, { method: 'DELETE' });
      try {
        window.localStorage.removeItem(`rbx_draft_${id}`);
      } catch {
        // ignore
      }
      setQueues((prev) => {
        if (!(id in prev)) return prev;
        const next = { ...prev };
        delete next[id];
        return next;
      });
      const remaining = chats.filter((c) => c.id !== id);
      setChats(remaining);
      setPendingDeleteChat(null);
      if (activeChatId === id) {
        if (remaining.length > 0) {
          setActiveChatId(remaining[0].id);
          loadChatDetail(remaining[0].id);
        } else {
          handleCreateChat();
        }
      }
    } catch (e) {
      setBanner({ kind: 'error', message: `ลบแชทไม่สำเร็จ: ${String(e)}` });
    } finally {
      setDeletingChat(false);
    }
  };

  const handleSelectModel = async (providerId: string, model: string) => {
    if (!activeChatId) return;
    try {
      const res = await apiFetch<{ chat: ChatSummary }>(`/api/chats/${activeChatId}`, {
        method: 'PATCH',
        body: JSON.stringify({ provider_id: providerId, model }),
      });
      setChats((prev) => prev.map((c) => (c.id === activeChatId ? res.chat : c)));
      setDetail((prev) => (prev ? { ...prev, chat: res.chat } : prev));
    } catch {
      // ignore
    }
  };

  const handleScan = async () => {
    if (!activeChatId) return;
    setScanning(true);
    try {
      await apiFetch(`/api/chats/${activeChatId}/scan`, {
        method: 'POST',
        body: JSON.stringify({}),
      });
      window.setTimeout(() => setScanning(false), 12000);
    } catch (e) {
      setScanning(false);
      setBanner({ kind: 'error', message: `ส่งคำสั่งสแกนไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleDisconnect = async () => {
    if (!activeChatId) return;
    try {
      await apiFetch(`/api/chats/${activeChatId}/disconnect`, { method: 'POST' });
      await loadChatDetail(activeChatId);
    } catch (e) {
      setBanner({ kind: 'error', message: `ยกเลิกการเชื่อมต่อไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleRunLua = async (code: string, filename: string) => {
    if (!activeChatId) return;
    try {
      await apiFetch(`/api/chats/${activeChatId}/execute`, {
        method: 'POST',
        body: JSON.stringify({ code, filename }),
      });
    } catch (e) {
      setBanner({ kind: 'error', message: `ส่งสคริปต์ไม่สำเร็จ: ${String(e)}` });
    }
  };

async function fileToOptimizedImageDataUrl(file: File): Promise<{ dataUrl: string; mimeType: string; size: number }> {
  const rawDataUrl = await new Promise<string>((resolve) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.readAsDataURL(file);
  });
  // Keep animated GIFs or small images (<= 1.2 MB) untouched
  if (file.type === 'image/gif' || file.size <= 1.2 * 1024 * 1024) {
    return { dataUrl: rawDataUrl, mimeType: file.type || 'image/png', size: file.size };
  }
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = reject;
      el.src = rawDataUrl;
    });
    const maxDim = 1920;
    const scale = Math.min(1, maxDim / Math.max(img.width || 1, img.height || 1));
    const w = Math.max(1, Math.round(img.width * scale));
    const h = Math.max(1, Math.round(img.height * scale));
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    if (!ctx) return { dataUrl: rawDataUrl, mimeType: file.type, size: file.size };
    ctx.drawImage(img, 0, 0, w, h);
    const compressed = canvas.toDataURL('image/jpeg', 0.86);
    if (compressed.length < rawDataUrl.length) {
      const estBytes = Math.round((compressed.length * 3) / 4);
      return { dataUrl: compressed, mimeType: 'image/jpeg', size: estBytes };
    }
  } catch {
    // fall back to original image if canvas fails
  }
  return { dataUrl: rawDataUrl, mimeType: file.type || 'image/png', size: file.size };
}

  const handleUndoWorkspaceBackup = async (backupId: string) => {
    try {
      const res = await apiFetch<{ ok: boolean; restored_path?: string }>('/api/workspace/undo', {
        method: 'POST',
        body: JSON.stringify({ backup_id: backupId, chat_id: activeChatId }),
      });
      if (res.ok) {
        setBanner({
          kind: 'info',
          message: `ย้อนกลับไฟล์เดิมแล้ว: ${res.restored_path || ''}`,
        });
      }
    } catch (e) {
      setBanner({ kind: 'error', message: `ย้อนกลับไฟล์ไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleSaveCodeToFile = async (
    code: string,
    filename: string,
    mode: 'workspace' | 'save_as'
  ) => {
    try {
      const res = await apiFetch<{
        ok: boolean;
        path?: string;
        backup_id?: string;
        cancelled?: boolean;
      }>('/api/workspace/write-direct', {
        method: 'POST',
        body: JSON.stringify({
          chat_id: activeChatId,
          mode,
          filename,
          content: code,
        }),
      });
      if (res.cancelled) return;
      if (res.ok && res.path) {
        setBanner({
          kind: 'info',
          message: `บันทึกไฟล์แล้ว: ${res.path}`,
          undoBackupId: res.backup_id,
        });
      }
    } catch (e) {
      setBanner({ kind: 'error', message: `บันทึกไฟล์ไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleAttachFiles = async (files: FileList | File[] | null) => {
    if (!files) return;
    const next: AttachmentItem[] = [...attachments];
    for (const file of Array.from(files)) {
      if (next.length >= 5) {
        setBanner({ kind: 'error', message: 'แนบไฟล์ได้สูงสุด 5 ไฟล์ต่อข้อความ' });
        break;
      }
      const isImage = file.type.startsWith('image/');
      const maxSize = isImage ? 15 * 1024 * 1024 : 5 * 1024 * 1024;
      if (file.size > maxSize) {
        setBanner({
          kind: 'error',
          message: `ไฟล์ ${file.name} ใหญ่เกิน ${isImage ? '15 MB' : '5 MB'}`,
        });
        continue;
      }
      if (isImage) {
        const opt = await fileToOptimizedImageDataUrl(file);
        next.push({
          id: `att_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
          name: file.name || `image_${Date.now()}.png`,
          mime_type: opt.mimeType,
          size: opt.size,
          kind: 'image',
          data_url: opt.dataUrl,
        });
      } else {
        const text = await file.text();
        next.push({
          id: `att_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
          name: file.name,
          mime_type: file.type || 'text/plain',
          size: file.size,
          kind: 'code',
          content_text: text,
        });
      }
    }
    setAttachments(next);
  };

  const handleCompact = async (focus = '') => {
    if (!activeChatId) return;
    if (generatingByChat[activeChatId] || compactingByChat[activeChatId]) return;
    const chatObj =
      (detailRef.current?.chat.id === activeChatId ? detailRef.current.chat : null) ||
      chatsRef.current.find((c) => c.id === activeChatId);
    const providerId = chatObj?.provider_id || 'opencode';
    const model =
      chatObj?.model ||
      (providerId === 'opencode' ? opencodeRef.current.models[0] || '' : '');

    setBanner(null);
    setCompactingByChat((prev) => ({ ...prev, [activeChatId]: true }));
    try {
      const res = await apiFetch<{
        ok: boolean;
        skipped?: boolean;
        reason?: string;
        compacted_count?: number;
      }>(`/api/chats/${activeChatId}/compact`, {
        method: 'POST',
        body: JSON.stringify({
          provider_id: providerId,
          model,
          focus: focus.trim(),
        }),
      });
      if (res.skipped) {
        setBanner({ kind: 'info', message: res.reason || 'ยังไม่มีข้อความให้บีบอัด' });
      }
      await loadChatDetail(activeChatId);
    } catch (e) {
      setBanner({ kind: 'error', message: `บีบอัดบริบทไม่สำเร็จ: ${String(e)}` });
    } finally {
      setCompactingByChat((prev) => ({ ...prev, [activeChatId]: false }));
    }
  };

  const handleSend = async (overrideText?: string) => {
    if (!activeChatId) return;
    const content = (overrideText ?? input).trim();
    if (!content && attachments.length === 0) return;

    const toSend = overrideText !== undefined ? [] : attachments;
    if (overrideText === undefined) {
      updateInput('');
      setAttachments([]);
      setSlashDismissed(false);
    }
    setBanner(null);

    // Handle built-in slash commands directly when idle
    if (toSend.length === 0 && !activeGenerating && !dispatchingChatsRef.current.has(activeChatId)) {
      const lower = content.toLowerCase();
      if (lower === '/compact' || lower.startsWith('/compact ') || lower.startsWith('/compact\n')) {
        const focus = content.slice(8).trim();
        await handleCompact(focus);
        return;
      }
      if (lower === '/rescan') {
        if (detailRef.current?.chat.connected) {
          await handleScan();
        } else {
          setBanner({ kind: 'error', message: 'ยังไม่ได้เชื่อมต่อ Roblox — รันสคริปต์ Connector ก่อน' });
        }
        return;
      }
    }

    if (activeGenerating || dispatchingChatsRef.current.has(activeChatId)) {
      const queued: QueuedMessage = {
        id: `q_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
        content,
        attachments: toSend,
        created_at: Date.now(),
      };
      setQueues((prev) => ({
        ...prev,
        [activeChatId]: [...(prev[activeChatId] || []), queued],
      }));
      return;
    }

    const ok = await dispatchMessageToChat(activeChatId, content, toSend);
    if (!ok && overrideText === undefined) {
      updateInput(content);
      setAttachments(toSend);
    }
  };

  const handleEditQueueStart = (item: QueuedMessage) => {
    setEditingQueueId(item.id);
    setEditingQueueText(item.content);
  };

  const handleEditQueueSave = (chatId: string, itemId: string) => {
    const trimmed = editingQueueText.trim();
    if (!trimmed) {
      handleRemoveQueued(chatId, itemId);
    } else {
      setQueues((prev) => ({
        ...prev,
        [chatId]: (prev[chatId] || []).map((q) =>
          q.id === itemId ? { ...q, content: trimmed } : q
        ),
      }));
    }
    setEditingQueueId(null);
    setEditingQueueText('');
  };

  const handleRemoveQueued = (chatId: string, itemId: string) => {
    if (editingQueueId === itemId) {
      setEditingQueueId(null);
      setEditingQueueText('');
    }
    setQueues((prev) => {
      const rest = (prev[chatId] || []).filter((q) => q.id !== itemId);
      const next = { ...prev };
      if (rest.length > 0) next[chatId] = rest;
      else delete next[chatId];
      return next;
    });
  };

  const handleSendQueuedNow = async (chatId: string, item: QueuedMessage) => {
    if (generatingByChat[chatId] || dispatchingChatsRef.current.has(chatId)) return;
    handleRemoveQueued(chatId, item.id);
    const ok = await dispatchMessageToChat(chatId, item.content, item.attachments);
    if (!ok) {
      setQueues((prev) => ({
        ...prev,
        [chatId]: [item, ...(prev[chatId] || [])],
      }));
    }
  };

  const handleCancel = async () => {
    if (!activeChatId) return;
    await apiFetch(`/api/chats/${activeChatId}/cancel`, { method: 'POST' }).catch(() => {});
  };

  const handleResume = async (messageId?: string) => {
    if (!activeChatId) return;
    if (generatingByChat[activeChatId] || dispatchingChatsRef.current.has(activeChatId)) return;
    dispatchingChatsRef.current.add(activeChatId);

    const chatObj =
      (detailRef.current?.chat.id === activeChatId ? detailRef.current.chat : null) ||
      chatsRef.current.find((c) => c.id === activeChatId);
    const providerId = chatObj?.provider_id || 'opencode';
    const model =
      chatObj?.model ||
      (providerId === 'opencode' ? opencodeRef.current.models[0] || '' : '');

    setBanner(null);
    if (messageId) {
      setResumingMsgIdByChat((prev) => ({ ...prev, [activeChatId]: messageId }));
    }
    setGeneratingByChat((prev) => ({ ...prev, [activeChatId]: true }));
    try {
      await apiFetch(`/api/chats/${activeChatId}/resume`, {
        method: 'POST',
        body: JSON.stringify({
          provider_id: providerId,
          model,
          skill_ids: pinnedSkillIdsRef.current,
          ...(messageId ? { message_id: messageId } : {}),
        }),
      });
    } catch (e) {
      setGeneratingByChat((prev) => ({ ...prev, [activeChatId]: false }));
      setResumingMsgIdByChat((prev) => {
        const next = { ...prev };
        delete next[activeChatId];
        return next;
      });
      setBanner({ kind: 'error', message: `รันงานต่อไม่สำเร็จ: ${String(e)}` });
    } finally {
      dispatchingChatsRef.current.delete(activeChatId);
    }
  };

  const handleTogglePinnedSkill = (skillId: string) => {
    setPinnedSkillIds((prev) =>
      prev.includes(skillId) ? prev.filter((id) => id !== skillId) : [...prev, skillId]
    );
  };

  const handleQuickUpdateSkill = async (
    sk: SkillRecord,
    patch: Partial<Pick<SkillRecord, 'enabled' | 'always_active'>>
  ) => {
    try {
      const res = await apiFetch<{ skill: SkillRecord }>(`/api/skills/${sk.id}`, {
        method: 'PATCH',
        body: JSON.stringify({
          name: sk.name,
          description: sk.description,
          content: sk.content,
          enabled: patch.enabled ?? sk.enabled,
          always_active: patch.always_active ?? sk.always_active,
          linked_skill_ids: sk.linked_skill_ids || [],
        }),
      });
      setSkills((prev) => prev.map((item) => (item.id === sk.id ? res.skill : item)));
    } catch (e) {
      setBanner({ kind: 'error', message: `อัปเดตสกิลไม่สำเร็จ: ${String(e)}` });
    }
  };

  const handleToggleTheme = async () => {
    const nextTheme = settings.theme === 'dark' ? 'light' : 'dark';
    setSettings((s) => ({ ...s, theme: nextTheme }));
    await apiFetch('/api/shell/theme', {
      method: 'POST',
      body: JSON.stringify({ theme: nextTheme }),
    }).catch(() => {});
  };

  const handleOpenExternalUrl = (url: string) => {
    apiFetch('/api/shell/open-url', {
      method: 'POST',
      body: JSON.stringify({ url }),
    }).catch(() => window.open(url, '_blank'));
  };

  const handleAskAiAboutNode = (node: DexNode) => {
    const snippet = `ช่วยวิเคราะห์ Instance \`${node.path}\` (${node.className}) และแนะนำวิธีเขียนสคริปต์ Luau ที่เกี่ยวข้องหน่อย`;
    updateInput((prev) => (prev ? `${prev}\n${snippet}` : snippet));
  };

  const openSettings = (tab: SettingsTab = 'providers') => {
    setSettingsTab(tab);
    setSettingsOpen(true);
  };

  const activeChat = detail?.chat || chats.find((c) => c.id === activeChatId) || null;
  const activeQueue = activeChatId ? queueByChat[activeChatId] || [] : [];
  const activeCompacting = activeChatId ? Boolean(compactingByChat[activeChatId]) : false;

  const slashToken = React.useMemo(() => extractSlashToken(input), [input]);
  const slashItems = React.useMemo(
    () =>
      slashToken
        ? buildSlashItems(skills, pinnedSkillIds, slashToken.query, Boolean(activeChat?.connected))
        : [],
    [slashToken, skills, pinnedSkillIds, activeChat?.connected]
  );
  const slashOpen = Boolean(slashToken) && !slashDismissed;

  React.useEffect(() => {
    setSlashIndex(0);
    if (!slashToken) {
      setSlashDismissed(false);
    }
  }, [slashToken?.query, Boolean(slashToken)]);

  const handleSelectSlashItem = (item: SlashItem, viaTab = false) => {
    if (!slashToken) return;
    const prefix = input.slice(0, slashToken.startIndex);
    if (item.kind === 'command') {
      if (item.id === 'compact') {
        if (!viaTab && prefix.trim() === '' && !activeGenerating) {
          updateInput('');
          setSlashDismissed(false);
          void handleCompact('');
          return;
        }
        updateInput(`${prefix}/compact `);
        setSlashDismissed(false);
        composerRef.current?.focus();
        return;
      }
      if (item.id === 'rescan') {
        updateInput('');
        setSlashDismissed(false);
        if (activeChat?.connected) {
          void handleScan();
        }
        return;
      }
    } else {
      // Pin the chosen skill and insert /<slug> so the user can keep typing or hit Enter immediately
      setPinnedSkillIds((prev) => (prev.includes(item.id) ? prev : [...prev, item.id]));
      updateInput(`${prefix}/${item.slug} `);
      setSlashDismissed(false);
      composerRef.current?.focus();
    }
  };

  const handleOpenSlashPalette = () => {
    setSlashDismissed(false);
    updateInput((prev) => {
      if (!prev) return '/';
      if (/(?:^|\s)\/[^\s]*$/.test(prev)) return prev;
      return /\s$/.test(prev) ? `${prev}/` : `${prev} /`;
    });
    window.requestAnimationFrame(() => composerRef.current?.focus());
  };

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg)] text-[var(--text)]">
      <MacTitlebar
        title={activeChat ? `${activeChat.title} — Ryzex DEX AI` : 'Ryzex DEX AI'}
        connected={Boolean(activeChat?.connected)}
        serverPort={serverPort}
        opencodeVersion={opencode.available ? opencode.version : undefined}
      />

      <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* LEFT COLUMN: แชท Roblox */}
      <ChatSidebar
        chats={chats}
        activeChatId={activeChatId}
        theme={settings.theme}
        width={leftWidth}
        onSelect={handleSelectChat}
        onCreate={handleCreateChat}
        onRename={handleRenameChat}
        onRequestDelete={setPendingDeleteChat}
        onOpenSettings={(tab) => openSettings(tab ?? 'providers')}
        onToggleTheme={handleToggleTheme}
      />

      <ResizeHandle
        side="left"
        label="Resize chat sidebar"
        onResize={(dx) => setLeftWidth((w) => Math.max(220, Math.min(380, w + dx)))}
      />

      {/* CENTER + RIGHT SHELL */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* TOP HEADER BAR */}
        <header className="relative z-30 flex h-14 shrink-0 items-center justify-between gap-3 border-b border-[var(--line)] bg-[var(--side-solid)] px-4">
          <div className="min-w-0">
            <h1 className="truncate text-sm font-semibold text-[var(--text)]">
              {activeChat?.title || 'Roblox Chat'}
            </h1>
            <p className="truncate text-[11px] text-[var(--faint)]">
              {activeChat?.connected
                ? `เชื่อมต่อแล้ว: ${activeChat.game?.name || 'Roblox'} · ตัวรัน: ${activeChat.executor || 'Roblox'}`
                : 'รอการเชื่อมต่อ — รันสคริปต์ Connector เพื่อเชื่อม DataModel เข้ากับแชทนี้'}
            </p>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {activeChat && (
              <WorkspacePicker
                chat={activeChat}
                onUpdated={(updated) => {
                  setChats((prev) => prev.map((c) => (c.id === updated.id ? updated : c)));
                  setDetail((prev) => (prev && prev.chat.id === updated.id ? { ...prev, chat: updated } : prev));
                }}
                onNotify={(kind, message) => setBanner({ kind, message })}
              />
            )}

            <SkillPicker
              skills={skills}
              pinnedSkillIds={pinnedSkillIds}
              onTogglePinned={handleTogglePinnedSkill}
              onUpdateSkill={handleQuickUpdateSkill}
              onOpenManage={() => openSettings('skills')}
            />

            <button
              type="button"
              onClick={() => openSettings('prompt')}
              title="ตั้งค่า System Prompt เริ่มต้นของ AI"
              className={cn(
                'inline-flex h-9 items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition-colors',
                settings.custom_system_prompt?.trim()
                  ? 'border-emerald-500/35 bg-emerald-500/12 text-emerald-300 hover:bg-emerald-500/20'
                  : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]'
              )}
            >
              <FileText className="size-3.5" />
              <span className="hidden md:inline">
                {settings.custom_system_prompt?.trim() ? 'Prompt: Custom' : 'Prompt'}
              </span>
            </button>

            {activeChat && (
              <ModelPicker
                providerId={activeChat.provider_id}
                model={activeChat.model}
                providers={providers}
                opencode={opencode}
                cliAgents={cliAgents}
                combos={combos}
                onSelect={handleSelectModel}
                onOpenSettings={(t) => openSettings(t)}
              />
            )}

            <button
              type="button"
              onClick={() => openSettings('roblox')}
              title="Local Rust Bridge Port"
              className="inline-flex h-9 items-center gap-1.5 rounded-full border border-[var(--line-strong)] bg-[var(--panel)] px-3 font-mono text-xs tabular-nums text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
            >
              <span className="size-2 rounded-full bg-emerald-400" />
              <span>:{serverPort}</span>
            </button>
          </div>
        </header>

        {/* BODY: CENTER WORKSPACE + RIGHT DEX EXPLORER */}
        <div className="flex min-h-0 flex-1 overflow-hidden">
          {/* CENTER COLUMN */}
          <main className="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg)]">
            {/* Scrollable Area: Connection Card + Chat Messages */}
            <div ref={chatScrollRef} className="flex-1 overflow-y-auto px-5 py-4 space-y-5">
              {detail && (
                <ConnectionCard
                  detail={detail}
                  nowMs={nowMs}
                  scanning={scanning}
                  onScan={handleScan}
                  onCheckRuntime={() =>
                    handleSend(
                      'เช็คชื่อเกม, Place ID, ชื่อตัวรัน (Executor) และความสามารถฟังก์ชันที่รองรับทั้งหมดตอนนี้ แล้วสรุปปุ่มให้กดทำต่อได้เลย'
                    )
                  }
                  onDisconnect={handleDisconnect}
                  onOpenExternalUrl={handleOpenExternalUrl}
                />
              )}

              {/* Empty state (1:1 from screenshot) */}
              {detail && detail.messages.length === 0 && !activeGenerating && (
                <div className="mx-auto flex max-w-2xl flex-col items-center py-8 text-center">
                  <div className="mb-3.5 grid size-12 place-items-center rounded-2xl border border-emerald-500/25 bg-emerald-500/10 text-emerald-400">
                    <Sparkles className="size-5" strokeWidth={1.75} />
                  </div>
                  <h2 className="text-lg font-semibold text-[var(--text)]">เริ่มสั่งงาน AI</h2>
                  <p className="mt-1.5 max-w-md text-xs leading-relaxed text-[var(--muted)]">
                    รันสคริปต์ Connector ด้านบนใน Roblox แล้วรอสักครู่ ระบบจะสแกนโครงสร้างเกมให้อัตโนมัติ
                    จากนั้นลองสั่งงานด้านล่าง (รองรับทั้ง OpenCode และผู้ให้บริการ AI ที่เพิ่มเอง)
                  </p>

                  <div className="mt-5 grid w-full grid-cols-1 gap-2 sm:grid-cols-2">
                    {QUICK_PROMPTS.map((prompt) => (
                      <button
                        key={prompt}
                        type="button"
                        onClick={() => handleSend(prompt)}
                        className="rounded-xl border border-[var(--line-strong)] bg-[var(--card)] px-3.5 py-2.5 text-left text-xs text-[var(--text)]/90 transition-colors hover:border-[var(--accent)]/60 hover:bg-[var(--panel-subtle)]"
                      >
                        {prompt}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {/* Messages */}
              {detail && (detail.messages.length > 0 || activeGenerating) && (() => {
                const activeResumingId = activeChatId ? resumingMsgIdByChat[activeChatId] : undefined;
                const visibleMessages = detail.messages.filter(
                  (msg) =>
                    !(
                      activeGenerating &&
                      ((activeResumingId && msg.id === activeResumingId) ||
                        (msg.role === 'assistant' && msg.usage?.streaming === true))
                    )
                );
                const lastVisible = visibleMessages[visibleMessages.length - 1];
                const getResumeInfo = (msg: MessageRecord) => {
                  const u = msg.usage;
                  const isInterrupted =
                    u?.streaming === true ||
                    u?.partial === true ||
                    u?.interrupted === true ||
                    msg.content.startsWith('เกิดข้อผิดพลาด:') ||
                    msg.content === 'ยกเลิกการสร้างคำตอบแล้ว' ||
                    msg.content === '(ไม่มีข้อความตอบกลับจากโมเดล)';
                  if (isInterrupted) {
                    return {
                      show: true,
                      urgent: true,
                      label: 'รันงานต่อจากที่ค้าง',
                      hint: 'ใช้ผลตรวจและแผนงานที่บันทึกไว้ต่อได้ทันที ไม่ต้องเริ่มใหม่',
                    };
                  }
                  const steps = Array.isArray(u?.plan_steps) ? (u.plan_steps as PlanStep[]) : [];
                  const hasUnfinishedPlan = steps.some(
                    (s) => s.status === 'pending' || s.status === 'in_progress' || s.status === 'failed'
                  );
                  if (hasUnfinishedPlan) {
                    return {
                      show: true,
                      urgent: false,
                      label: 'ทำต่อจากแผนที่ค้าง',
                      hint: 'ยังมีขั้นตอนในแผนงานที่ยังทำไม่ครบ',
                    };
                  }
                  return { show: false, urgent: false, label: '', hint: '' };
                };

                return (
                <div className="mx-auto max-w-3xl space-y-4 pb-2">
                  {visibleMessages.map((msg, idx) => {
                    const isLatest = idx === visibleMessages.length - 1;
                    const resumeInfo =
                      isLatest && !activeGenerating && msg.role === 'assistant'
                        ? getResumeInfo(msg)
                        : { show: false, urgent: false, label: '', hint: '' };
                    return (
                    <div
                      key={msg.id}
                      className={cn(
                        'flex flex-col',
                        msg.role === 'user' ? 'items-end' : 'items-start'
                      )}
                    >
                      {msg.role === 'system' ? (
                        (() => {
                          const isCompacted = msg.usage?.compacted === true;
                          const compactedCount =
                            typeof msg.usage?.compacted_count === 'number'
                              ? msg.usage.compacted_count
                              : 0;
                          const beforeChars =
                            typeof msg.usage?.before_chars === 'number'
                              ? msg.usage.before_chars
                              : 0;
                          const afterChars =
                            typeof msg.usage?.after_chars === 'number'
                              ? msg.usage.after_chars
                              : msg.content.length;
                          const savedPct =
                            beforeChars > 0 && beforeChars > afterChars
                              ? Math.round(((beforeChars - afterChars) / beforeChars) * 100)
                              : 0;
                          const usedLlm = msg.usage?.used_llm === true;
                          const expanded = Boolean(expandedCompactIds[msg.id]);
                          return (
                            <div className="w-full rounded-2xl border border-violet-500/30 bg-violet-500/8 px-3.5 py-2.5">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <div className="flex items-center gap-2 text-xs text-violet-200">
                                  <Layers className="size-3.5 shrink-0 text-violet-300" />
                                  <span className="font-medium">
                                    {isCompacted ? 'บีบอัดบริบทแชทแล้ว (/compact)' : 'ข้อความระบบ'}
                                  </span>
                                  {isCompacted && (
                                    <span className="text-[11px] text-violet-300/80">
                                      {compactedCount > 0 ? `${compactedCount} ข้อความ` : ''}
                                      {savedPct > 0 ? ` · ลดลง ~${savedPct}%` : ''}
                                      {usedLlm ? ' · สรุปด้วย AI' : ' · สรุปอัตโนมัติ'}
                                    </span>
                                  )}
                                </div>
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedCompactIds((prev) => ({
                                      ...prev,
                                      [msg.id]: !prev[msg.id],
                                    }))
                                  }
                                  className="inline-flex items-center gap-1 rounded-lg border border-violet-400/25 bg-violet-500/12 px-2 py-1 text-[11px] text-violet-200 transition-colors hover:bg-violet-500/22"
                                >
                                  {expanded ? (
                                    <ChevronDown className="size-3" />
                                  ) : (
                                    <ChevronRight className="size-3" />
                                  )}
                                  <span>{expanded ? 'ซ่อนสรุป' : 'ดูสรุปบริบท'}</span>
                                </button>
                              </div>
                              {expanded && (
                                <div className="mt-2.5 border-t border-violet-500/20 pt-2.5 text-xs">
                                  <MarkdownMessage
                                    content={msg.content}
                                    canRunLua={Boolean(detail.chat.connected)}
                                    onRunLua={handleRunLua}
                                  />
                                </div>
                              )}
                            </div>
                          );
                        })()
                      ) : msg.role === 'user' ? (
                        <div className="max-w-[85%] rounded-2xl border border-[var(--line-strong)] bg-[var(--panel-subtle)] px-4 py-2.5 text-sm text-[var(--text)]">
                          {msg.attachments.length > 0 && (
                            <div className="mb-2 space-y-2">
                              {msg.attachments.some((a) => a.kind === 'image' && a.data_url) && (
                                <div className="flex flex-wrap gap-2">
                                  {msg.attachments
                                    .filter((a) => a.kind === 'image' && a.data_url)
                                    .map((att) => (
                                      <img
                                        key={att.id}
                                        src={att.data_url}
                                        alt={att.name}
                                        className="max-h-48 max-w-[260px] rounded-xl border border-[var(--line-strong)] object-cover"
                                      />
                                    ))}
                                </div>
                              )}
                              <div className="flex flex-wrap gap-1.5">
                                {msg.attachments
                                  .filter((a) => !(a.kind === 'image' && a.data_url))
                                  .map((att) => (
                                    <span
                                      key={att.id}
                                      className="inline-flex items-center gap-1 rounded-md border border-[var(--line-strong)] bg-[var(--bg)] px-2 py-0.5 text-[11px] text-[var(--muted)]"
                                    >
                                      {att.kind === 'image' ? (
                                        <ImageIcon className="size-3 text-sky-400" />
                                      ) : (
                                        <FileCode2 className="size-3 text-emerald-400" />
                                      )}
                                      <span>{att.name}</span>
                                    </span>
                                  ))}
                              </div>
                            </div>
                          )}
                          {msg.content && <div className="whitespace-pre-wrap">{msg.content}</div>}
                        </div>
                      ) : (
                        <div className="w-full rounded-2xl border border-[var(--line)] bg-[var(--card)] px-4 py-3.5">
                          <div className="mb-2 flex items-center gap-2 text-[11px] text-[var(--faint)]">
                            {msg.provider_id === 'opencode' ? (
                              <Terminal className="size-3.5 text-emerald-400" />
                            ) : (
                              <Sparkles className="size-3.5 text-sky-400" />
                            )}
                            <span className="font-mono font-medium text-[var(--muted)]">
                              {msg.model || msg.provider_id || 'AI'}
                            </span>
                            {msg.usage?.streaming === true && (
                              <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-300">
                                บันทึกค้างไว้ก่อนแอปปิด
                              </span>
                            )}
                            {msg.usage?.partial === true && msg.usage?.streaming !== true && (
                              <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-300">
                                หยุดระหว่างทาง
                              </span>
                            )}
                          </div>
                          {(Array.isArray(msg.usage?.tool_calls) ||
                            Array.isArray(msg.usage?.plan_steps) ||
                            typeof msg.usage?.duration_ms === 'number') && (
                            <AgentActivityTimeline
                              calls={
                                Array.isArray(msg.usage?.tool_calls)
                                  ? (msg.usage.tool_calls as ToolCallActivity[])
                                  : []
                              }
                              planSteps={
                                Array.isArray(msg.usage?.plan_steps)
                                  ? (msg.usage.plan_steps as PlanStep[])
                                  : []
                              }
                              isLive={false}
                              totalDurationMs={
                                typeof msg.usage?.duration_ms === 'number'
                                  ? msg.usage.duration_ms
                                  : undefined
                              }
                            />
                          )}
                          <MarkdownMessage
                            content={msg.content}
                            canRunLua={Boolean(detail.chat.connected)}
                            onRunLua={handleRunLua}
                            hasWorkspace={Boolean(detail.chat.workspace_dir)}
                            onSaveFile={handleSaveCodeToFile}
                            onActionClick={(nextPrompt) => handleSend(nextPrompt)}
                          />
                          {resumeInfo.show && (
                            <div
                              className={cn(
                                'mt-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border px-3 py-2',
                                resumeInfo.urgent
                                  ? 'border-amber-500/30 bg-amber-500/8'
                                  : 'border-sky-500/25 bg-sky-500/6'
                              )}
                            >
                              <span className="text-[11.5px] text-[var(--muted)]">
                                {resumeInfo.hint}
                              </span>
                              <button
                                type="button"
                                onClick={() => handleResume(msg.id)}
                                className={cn(
                                  'inline-flex h-7.5 items-center gap-1.5 rounded-lg border px-3 text-xs font-medium transition-colors',
                                  resumeInfo.urgent
                                    ? 'border-amber-400/40 bg-amber-500/20 text-amber-200 hover:bg-amber-500/30'
                                    : 'border-sky-400/35 bg-sky-500/15 text-sky-300 hover:bg-sky-500/25'
                                )}
                              >
                                <RotateCcw className="size-3.5" />
                                <span>{resumeInfo.label}</span>
                              </button>
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  );
                  })}

                  {/* Resume bar when last message is user's prompt (app closed before AI replied) */}
                  {!activeGenerating && lastVisible?.role === 'user' && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-amber-500/30 bg-amber-500/8 px-4 py-2.5">
                      <span className="text-xs text-amber-200/90">
                        งานนี้ถูกตัดก่อนที่ AI จะตอบ — กดเพื่อรันต่อจากข้อความล่าสุดได้ทันที
                      </span>
                      <button
                        type="button"
                        onClick={() => handleResume()}
                        className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-amber-400/40 bg-amber-500/20 px-3 text-xs font-medium text-amber-200 transition-colors hover:bg-amber-500/30"
                      >
                        <RotateCcw className="size-3.5" />
                        <span>รันงานต่อ</span>
                      </button>
                    </div>
                  )}

                  {/* Live compacting indicator */}
                  {activeCompacting && (
                    <div className="flex items-center gap-2.5 rounded-2xl border border-violet-500/35 bg-violet-500/10 px-4 py-3 text-xs text-violet-200">
                      <Loader2 className="size-4 animate-spin text-violet-300" />
                      <span>กำลังบีบอัดบริบทแชท (/compact) เพื่อลด Token และคงข้อมูลสำคัญไว้...</span>
                    </div>
                  )}

                  {/* Standalone approval cards (e.g. triggered from CLI / MCP) */}
                  {!activeGenerating && activeApprovals.length > 0 && (
                    <div className="space-y-2">
                      {activeApprovals.map((apr) => (
                        <FileApprovalCard
                          key={apr.approval_id}
                          approval={apr}
                          onResolved={(aprId) => {
                            if (!activeChatId) return;
                            setApprovalsByChat((prev) => ({
                              ...prev,
                              [activeChatId]: (prev[activeChatId] || []).filter(
                                (a) => a.approval_id !== aprId
                              ),
                            }));
                          }}
                        />
                      ))}
                    </div>
                  )}

                  {/* Live streaming assistant bubble */}
                  {activeGenerating && (
                    <div className="w-full rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] px-4 py-3.5">
                      <div className="mb-2 flex items-center gap-2 text-[11px] text-[var(--faint)]">
                        {activeChat?.provider_id === 'opencode' ? (
                          <Terminal className="size-3.5 text-emerald-400" />
                        ) : (
                          <Sparkles className="size-3.5 animate-pulse text-sky-400" />
                        )}
                        <span className="font-mono font-medium text-[var(--muted)]">
                          {activeChat?.model || activeChat?.provider_id || 'AI'}
                        </span>
                      </div>
                      <AgentActivityTimeline
                        calls={activeToolCalls}
                        planSteps={activePlanSteps}
                        isLive={true}
                        startedAtMs={activeStartedAt}
                        statusLabel={
                          activeChat?.provider_id === 'opencode'
                            ? 'OpenCode is analyzing runtime...'
                            : activeStatusLabel
                        }
                      />
                      {activeApprovals.map((apr) => (
                        <FileApprovalCard
                          key={apr.approval_id}
                          approval={apr}
                          onResolved={(aprId) => {
                            if (!activeChatId) return;
                            setApprovalsByChat((prev) => ({
                              ...prev,
                              [activeChatId]: (prev[activeChatId] || []).filter(
                                (a) => a.approval_id !== aprId
                              ),
                            }));
                          }}
                        />
                      ))}
                      {activeStreaming && (
                        <MarkdownMessage
                          content={activeStreaming}
                          canRunLua={Boolean(detail.chat.connected)}
                          onRunLua={handleRunLua}
                          hasWorkspace={Boolean(detail.chat.workspace_dir)}
                          onSaveFile={handleSaveCodeToFile}
                        />
                      )}
                    </div>
                  )}
                </div>
                );
              })()}
            </div>

            {/* Bottom Notification Banner + Composer (exact 1:1 from screenshot) */}
            <div className="shrink-0 px-5 pb-3.5 pt-2 space-y-2.5">
              {banner && (
                <div
                  className={cn(
                    'flex h-9 items-center justify-between gap-2 overflow-hidden rounded-xl border px-3.5 text-xs',
                    banner.kind === 'error'
                      ? 'border-rose-500/30 bg-rose-500/10 text-rose-300'
                      : 'border-emerald-500/25 bg-emerald-500/10 text-emerald-300'
                  )}
                >
                  <span title={banner.message} className="min-w-0 flex-1 truncate">
                    {banner.message}
                  </span>
                  {banner.undoBackupId && (
                    <button
                      type="button"
                      onClick={() => void handleUndoWorkspaceBackup(banner.undoBackupId!)}
                      className="inline-flex h-6 shrink-0 items-center gap-1 rounded-md border border-amber-400/40 bg-amber-500/20 px-2 text-[11px] font-medium text-amber-200 hover:bg-amber-500/30"
                    >
                      <RotateCcw className="size-3" />
                      <span>ย้อนกลับไฟล์เดิม (Undo)</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setBanner(null)}
                    className="shrink-0 opacity-70 hover:opacity-100"
                  >
                    <X className="size-3.5" />
                  </button>
                </div>
              )}

              {/* Queued messages waiting for current turn to finish */}
              {activeChatId && activeQueue.length > 0 && (
                <div className="rounded-2xl border border-sky-500/25 bg-[var(--panel)]/95 p-2.5 space-y-2">
                  <div className="flex items-center justify-between px-1 text-[11px] font-medium text-sky-300">
                    <span className="inline-flex items-center gap-1.5">
                      <Clock className="size-3.5" />
                      <span>
                        คิวข้อความรอส่ง ({activeQueue.length}) — ส่งอัตโนมัติเมื่อ AI ตอบเสร็จ
                      </span>
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        setQueues((prev) => {
                          const next = { ...prev };
                          delete next[activeChatId];
                          return next;
                        })
                      }
                      className="text-[10.5px] text-[var(--faint)] hover:text-rose-400"
                    >
                      ล้างคิวทั้งหมด
                    </button>
                  </div>

                  <div className="max-h-44 space-y-1.5 overflow-y-auto pr-0.5">
                    {activeQueue.map((item, idx) => {
                      const isEditing = editingQueueId === item.id;
                      return (
                        <div
                          key={item.id}
                          className="rounded-xl border border-[var(--line-strong)] bg-[var(--bg)]/80 px-3 py-2 text-xs"
                        >
                          {isEditing ? (
                            <div className="space-y-2">
                              <textarea
                                autoFocus
                                rows={2}
                                value={editingQueueText}
                                onChange={(e) => setEditingQueueText(e.target.value)}
                                onKeyDown={(e) => {
                                  if (e.key === 'Enter' && !e.shiftKey) {
                                    e.preventDefault();
                                    handleEditQueueSave(activeChatId, item.id);
                                  } else if (e.key === 'Escape') {
                                    setEditingQueueId(null);
                                    setEditingQueueText('');
                                  }
                                }}
                                className="w-full resize-none rounded-lg border border-sky-500/50 bg-[var(--panel)] px-2.5 py-1.5 text-xs text-[var(--text)] focus:outline-none"
                              />
                              <div className="flex items-center justify-end gap-1.5">
                                <button
                                  type="button"
                                  onClick={() => {
                                    setEditingQueueId(null);
                                    setEditingQueueText('');
                                  }}
                                  className="rounded-md px-2 py-1 text-[11px] text-[var(--muted)] hover:bg-[var(--panel-subtle)]"
                                >
                                  ยกเลิก
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleEditQueueSave(activeChatId, item.id)}
                                  className="inline-flex items-center gap-1 rounded-md bg-sky-500/20 px-2.5 py-1 text-[11px] font-medium text-sky-300 hover:bg-sky-500/30"
                                >
                                  <Check className="size-3" />
                                  <span>บันทึก</span>
                                </button>
                              </div>
                            </div>
                          ) : (
                            <div className="flex items-start justify-between gap-2">
                              <div className="min-w-0 flex-1">
                                <div className="flex items-start gap-2">
                                  <span className="mt-0.5 shrink-0 rounded bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-sky-300">
                                    #{idx + 1}
                                  </span>
                                  <div className="min-w-0 flex-1 whitespace-pre-wrap break-words text-[var(--text)]/90 line-clamp-3">
                                    {item.content || '(ไฟล์แนบอย่างเดียว)'}
                                  </div>
                                </div>
                                {item.attachments.length > 0 && (
                                  <div className="mt-1.5 flex flex-wrap gap-1 pl-7">
                                    {item.attachments.map((att) => (
                                      <span
                                        key={att.id}
                                        className="rounded border border-[var(--line)] bg-[var(--panel)] px-1.5 py-0.5 text-[10px] text-[var(--muted)]"
                                      >
                                        {att.name}
                                      </span>
                                    ))}
                                  </div>
                                )}
                              </div>

                              <div className="flex shrink-0 items-center gap-1">
                                {!activeGenerating && (
                                  <button
                                    type="button"
                                    onClick={() => handleSendQueuedNow(activeChatId, item)}
                                    title="ส่งข้อความนี้เลย"
                                    className="grid size-7 place-items-center rounded-lg text-emerald-400 hover:bg-emerald-500/15"
                                  >
                                    <ArrowUp className="size-3.5" />
                                  </button>
                                )}
                                <button
                                  type="button"
                                  onClick={() => handleEditQueueStart(item)}
                                  title="แก้ไขข้อความในคิว"
                                  className="grid size-7 place-items-center rounded-lg text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
                                >
                                  <Pencil className="size-3.5" />
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleRemoveQueued(activeChatId, item.id)}
                                  title="ลบออกจากคิว"
                                  className="grid size-7 place-items-center rounded-lg text-[var(--muted)] hover:bg-rose-500/15 hover:text-rose-400"
                                >
                                  <Trash2 className="size-3.5" />
                                </button>
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              <div className="relative rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-3 focus-within:border-[var(--accent)]/70">
                {slashOpen && (
                  <SlashCommandMenu
                    items={slashItems}
                    selectedIndex={Math.min(slashIndex, Math.max(0, slashItems.length - 1))}
                    query={slashToken?.query || ''}
                    onSelect={handleSelectSlashItem}
                    onHoverIndex={setSlashIndex}
                  />
                )}
                {/* Attachment previews */}
                {attachments.length > 0 && (
                  <div className="mb-2 flex flex-wrap gap-1.5">
                    {attachments.map((att) => (
                      <div
                        key={att.id}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-2 py-1 text-[11px] text-[var(--text)]"
                      >
                        {att.kind === 'image' && att.data_url ? (
                          <img
                            src={att.data_url}
                            alt={att.name}
                            className="size-6 shrink-0 rounded object-cover"
                          />
                        ) : att.kind === 'image' ? (
                          <ImageIcon className="size-3 text-sky-400" />
                        ) : (
                          <FileCode2 className="size-3 text-emerald-400" />
                        )}
                        <span className="max-w-[160px] truncate">{att.name}</span>
                        <button
                          type="button"
                          onClick={() =>
                            setAttachments((prev) => prev.filter((a) => a.id !== att.id))
                          }
                          className="text-[var(--faint)] hover:text-rose-400"
                        >
                          <X className="size-3" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                <div className="flex items-end gap-2.5">
                  <input
                    ref={fileInputRef}
                    type="file"
                    multiple
                    accept=".lua,.luau,.txt,.json,image/png,image/jpeg,image/webp,image/gif"
                    className="hidden"
                    onChange={(e) => {
                      handleAttachFiles(e.target.files);
                      e.target.value = '';
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    title="แนบไฟล์ .lua/.luau หรือรูปภาพ"
                    className="grid size-9 shrink-0 place-items-center rounded-xl text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
                  >
                    <Paperclip className="size-4" strokeWidth={1.75} />
                  </button>

                  <textarea
                    ref={composerRef}
                    rows={2}
                    value={input}
                    onChange={(e) => {
                      setSlashDismissed(false);
                      updateInput(e.target.value);
                    }}
                    onPaste={(e) => {
                      const items = e.clipboardData?.items;
                      if (!items) return;
                      const pastedImages: File[] = [];
                      for (const it of Array.from(items)) {
                        if (it.kind === 'file' && it.type.startsWith('image/')) {
                          const f = it.getAsFile();
                          if (f) pastedImages.push(f);
                        }
                      }
                      if (pastedImages.length > 0) {
                        e.preventDefault();
                        void handleAttachFiles(pastedImages);
                      }
                    }}
                    onKeyDown={(e) => {
                      if (slashOpen && slashItems.length > 0) {
                        if (e.key === 'ArrowDown') {
                          e.preventDefault();
                          setSlashIndex((i) => (i + 1) % slashItems.length);
                          return;
                        }
                        if (e.key === 'ArrowUp') {
                          e.preventDefault();
                          setSlashIndex((i) => (i - 1 + slashItems.length) % slashItems.length);
                          return;
                        }
                        if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
                          const chosen =
                            slashItems[Math.min(slashIndex, slashItems.length - 1)];
                          if (chosen && !(chosen.kind === 'command' && chosen.disabled)) {
                            e.preventDefault();
                            handleSelectSlashItem(chosen, e.key === 'Tab');
                            return;
                          }
                        }
                        if (e.key === 'Escape') {
                          e.preventDefault();
                          setSlashDismissed(true);
                          return;
                        }
                      } else if (slashOpen && e.key === 'Escape') {
                        e.preventDefault();
                        setSlashDismissed(true);
                        return;
                      }
                      if (e.key === 'Enter' && !e.shiftKey) {
                        e.preventDefault();
                        handleSend();
                      }
                    }}
                    placeholder={
                      activeGenerating
                        ? 'AI กำลังทำงาน — พิมพ์แล้วกด Enter เพื่อต่อคิวส่งอัตโนมัติ (พิมพ์ / เลือกสกิลได้)...'
                        : 'สั่ง AI หรือพิมพ์ / เพื่อเลือกสกิล (/grill-me, /compact, /ponytail...) — แนบ .lua หรือแปะรูปได้'
                    }
                    className="max-h-36 min-h-[44px] flex-1 resize-none bg-transparent py-1.5 text-sm text-[var(--text)] placeholder:text-[var(--faint)] focus:outline-none"
                  />

                  <div className="flex shrink-0 items-center gap-1.5">
                    {activeGenerating && (
                      <button
                        type="button"
                        onClick={handleCancel}
                        title="หยุดการสร้างคำตอบปัจจุบัน"
                        className="grid size-9 place-items-center rounded-full bg-rose-500/20 text-rose-300 transition-colors hover:bg-rose-500/30"
                      >
                        <Square className="size-3.5 fill-current" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => handleSend()}
                      disabled={!input.trim() && attachments.length === 0}
                      title={
                        activeGenerating
                          ? 'เพิ่มเข้าคิว (ส่งอัตโนมัติเมื่อ AI ตอบเสร็จ)'
                          : 'ส่งคำสั่ง (Enter)'
                      }
                      className={cn(
                        'grid size-9 place-items-center rounded-full transition-colors disabled:opacity-40',
                        activeGenerating
                          ? 'bg-sky-500/25 text-sky-300 hover:bg-sky-500/35'
                          : 'bg-zinc-700 text-white hover:bg-zinc-600 dark:bg-zinc-200 dark:text-zinc-950 dark:hover:bg-white'
                      )}
                    >
                      {activeGenerating ? (
                        <Clock className="size-4" strokeWidth={2} />
                      ) : (
                        <ArrowUp className="size-4" strokeWidth={2.25} />
                      )}
                    </button>
                  </div>
                </div>

                <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--line)] pt-2 text-[10.5px] text-[var(--faint)]">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      onClick={handleOpenSlashPalette}
                      title="เปิดเมนูคำสั่งลัด / และเลือกสกิล (/grill-me, /compact ฯลฯ)"
                      className="inline-flex h-7 items-center gap-1 rounded-full border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 font-mono text-[11px] font-medium text-[var(--muted)] transition-colors hover:border-sky-500/40 hover:bg-sky-500/10 hover:text-sky-300"
                    >
                      <Slash className="size-3" />
                      <span>คำสั่ง</span>
                    </button>
                    <SkillPicker
                      skills={skills}
                      pinnedSkillIds={pinnedSkillIds}
                      onTogglePinned={handleTogglePinnedSkill}
                      onUpdateSkill={handleQuickUpdateSkill}
                      onOpenManage={() => openSettings('skills')}
                      align="left"
                      direction="up"
                      compact
                    />
                    {pinnedSkillIds.map((sid) => {
                      const sk = skills.find((s) => s.id === sid);
                      if (!sk) return null;
                      return (
                        <span
                          key={sid}
                          className="inline-flex h-6 items-center gap-1 rounded-full border border-amber-400/35 bg-amber-500/12 px-2 font-mono text-[10.5px] text-amber-200"
                        >
                          <span>@{sk.name}</span>
                          <button
                            type="button"
                            onClick={() => handleTogglePinnedSkill(sid)}
                            title="เอาสกิลนี้ออกจากข้อความถัดไป"
                            className="hover:text-rose-300"
                          >
                            <X className="size-3" />
                          </button>
                        </span>
                      );
                    })}
                  </div>
                  <span className="truncate">
                    แนบ .lua หรือแปะรูป (Ctrl+V) ได้สูงสุด 5 ไฟล์ — AI เห็น Runtime Snapshot ของแชทนี้
                  </span>
                </div>
              </div>

              <div className="text-center text-[10.5px] text-[var(--faint)]">
                AI อาจสร้างโค้ดผิดพลาดได้ โปรดตรวจสอบก่อนกดรัน — รันโลคอลด้วย Rust + SQLite
              </div>
            </div>
          </main>

          <ResizeHandle
            side="right"
            label="Resize DEX Explorer"
            onResize={(dx) => setRightWidth((w) => Math.max(260, Math.min(520, w + dx)))}
          />

          {/* RIGHT COLUMN: DEX Explorer */}
          {activeChat && (
            <DexExplorerPanel
              chat={activeChat}
              snapshot={detail?.snapshot}
              width={rightWidth}
              scanning={scanning}
              workspaceFilesVersion={workspaceFilesVersion}
              onScan={handleScan}
              onAskAiAboutNode={handleAskAiAboutNode}
              onAskAiAboutFile={(relPath) => {
                updateInput(`ช่วยอ่านไฟล์ \`${relPath}\` ในโฟลเดอร์งานแล้วช่วยตรวจสอบ/แก้ไขให้หน่อย: `);
                composerRef.current?.focus();
              }}
            />
          )}
        </div>
      </div>

      {/* Settings Modal (Providers + OpenCode + Roblox/Theme) */}
      <SettingsModal
        open={settingsOpen}
        initialTab={settingsTab}
        providers={providers}
        skills={skills}
        combos={combos}
        gatewayKeys={gatewayKeys}
        gatewayStats={gatewayStats}
        connectedTools={connectedTools}
        catalog={catalog}
        settings={settings}
        opencode={opencode}
        cliAgents={cliAgents}
        router9={router9}
        serverPort={serverPort}
        onClose={() => setSettingsOpen(false)}
        onProvidersChanged={setProviders}
        onSkillsChanged={setSkills}
        onCombosChanged={setCombos}
        onGatewayKeysChanged={setGatewayKeys}
        onGatewayStatsChanged={setGatewayStats}
        onConnectedToolsChanged={setConnectedTools}
        onSettingsSaved={setSettings}
        onOpenCodeChanged={setOpencode}
        onCliAgentsChanged={setCliAgents}
        onRouter9Changed={setRouter9}
      />

      {/* Centered Delete Chat Confirmation Modal (3s countdown) */}
      <DeleteChatModal
        chat={pendingDeleteChat}
        deleting={deletingChat}
        onCancel={() => setPendingDeleteChat(null)}
        onConfirm={(id) => void handleDeleteChat(id)}
      />
      </div>
    </div>
  );
}
