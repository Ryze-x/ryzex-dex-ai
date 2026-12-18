import * as React from 'react';
import {
  Activity,
  Check,
  Copy,
  Cpu,
  ExternalLink,
  FileText,
  FolderOpen,
  KeyRound,
  Link2,
  Loader2,
  LogIn,
  Moon,
  Play,
  PlugZap,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Server,
  Sliders,
  Sparkles,
  Square,
  Sun,
  Terminal,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { Button, SegmentedControl, cn, copyText } from '../framework/primitives';
import { apiFetch } from '../lib/api';
import { GatewayPanel } from './GatewayPanel';
import type {
  AppSettings,
  CatalogData,
  CliAgentStatus,
  ComboRecord,
  ConnectedToolView,
  GatewayApiKeyPublic,
  GatewayStatsSummary,
  OpenCodeStatus,
  ProviderConfig,
  Router9Status,
  SkillRecord,
} from '../types/app';

export type SettingsTab = 'login' | 'gateway' | 'providers' | 'prompt' | 'skills' | 'opencode' | 'roblox';

type ProviderPreset = CatalogData['provider_presets'][number];
type SkillTemplate = CatalogData['skill_templates'][number];

interface SettingsModalProps {
  open: boolean;
  initialTab: SettingsTab;
  providers: ProviderConfig[];
  skills: SkillRecord[];
  combos: ComboRecord[];
  gatewayKeys: GatewayApiKeyPublic[];
  gatewayStats: GatewayStatsSummary | null;
  connectedTools: ConnectedToolView[];
  catalog: CatalogData | null;
  settings: AppSettings;
  opencode: OpenCodeStatus;
  cliAgents: CliAgentStatus[];
  router9: Router9Status | null;
  serverPort: number;
  onClose: () => void;
  onProvidersChanged: (providers: ProviderConfig[]) => void;
  onSkillsChanged: (skills: SkillRecord[]) => void;
  onCombosChanged: (combos: ComboRecord[]) => void;
  onGatewayKeysChanged: (keys: GatewayApiKeyPublic[]) => void;
  onGatewayStatsChanged: (stats: GatewayStatsSummary) => void;
  onConnectedToolsChanged: (tools: ConnectedToolView[]) => void;
  onSettingsSaved: (settings: AppSettings) => void;
  onOpenCodeChanged: (oc: OpenCodeStatus) => void;
  onCliAgentsChanged: (agents: CliAgentStatus[]) => void;
  onRouter9Changed: (r9: Router9Status) => void;
}

export function SettingsModal({
  open,
  initialTab,
  providers,
  skills,
  combos,
  gatewayKeys,
  gatewayStats,
  connectedTools,
  catalog,
  settings,
  opencode,
  cliAgents,
  router9,
  serverPort,
  onClose,
  onProvidersChanged,
  onSkillsChanged,
  onCombosChanged,
  onGatewayKeysChanged,
  onGatewayStatsChanged,
  onConnectedToolsChanged,
  onSettingsSaved,
  onOpenCodeChanged,
  onCliAgentsChanged,
  onRouter9Changed,
}: SettingsModalProps) {
  const [tab, setTab] = React.useState<SettingsTab>(initialTab);
  const [draftSettings, setDraftSettings] = React.useState<AppSettings>(settings);
  const [savingSettings, setSavingSettings] = React.useState(false);
  const [statusNotice, setStatusNotice] = React.useState<string | null>(null);

  // Provider form state
  const [editingId, setEditingId] = React.useState<string | null>(null);
  const [pName, setPName] = React.useState('');
  const [pKind, setPKind] = React.useState<'openai_compat' | 'anthropic' | 'ollama'>('openai_compat');
  const [pBaseUrl, setPBaseUrl] = React.useState('');
  const [pApiKey, setPApiKey] = React.useState('');
  const [pDefaultModel, setPDefaultModel] = React.useState('');
  const [pModelsText, setPModelsText] = React.useState('');
  const [savingProv, setSavingProv] = React.useState(false);
  const [testingId, setTestingId] = React.useState<string | null>(null);
  const [testResults, setTestResults] = React.useState<Record<string, { ok: boolean; msg: string }>>({});

  // Skills form state
  const [editingSkillId, setEditingSkillId] = React.useState<string | null>(null);
  const [sName, setSName] = React.useState('');
  const [sDesc, setSDesc] = React.useState('');
  const [sContent, setSContent] = React.useState('');
  const [sAlwaysActive, setSAlwaysActive] = React.useState(false);
  const [sEnabled, setSEnabled] = React.useState(true);
  const [sLinkedIds, setSLinkedIds] = React.useState<string[]>([]);
  const [savingSkill, setSavingSkill] = React.useState(false);
  const skillFileRef = React.useRef<HTMLInputElement>(null);

  const resetSkillForm = () => {
    setEditingSkillId(null);
    setSName('');
    setSDesc('');
    setSContent('');
    setSAlwaysActive(false);
    setSEnabled(true);
    setSLinkedIds([]);
  };

  const applySkillTemplate = (tpl: SkillTemplate) => {
    setEditingSkillId(null);
    setSName(tpl.name);
    setSDesc(tpl.description);
    setSContent(tpl.content);
    setSAlwaysActive(tpl.always_active);
    setSEnabled(true);
    setSLinkedIds([]);
  };

  const editSkill = (sk: SkillRecord) => {
    setEditingSkillId(sk.id);
    setSName(sk.name);
    setSDesc(sk.description);
    setSContent(sk.content);
    setSAlwaysActive(sk.always_active);
    setSEnabled(sk.enabled);
    setSLinkedIds(sk.linked_skill_ids || []);
  };

  const toggleLinkedSkillId = (targetId: string) => {
    setSLinkedIds((prev) =>
      prev.includes(targetId) ? prev.filter((id) => id !== targetId) : [...prev, targetId]
    );
  };

  const linkableSkills = React.useMemo(
    () => skills.filter((s) => s.id !== editingSkillId),
    [skills, editingSkillId]
  );

  const detectedUnlinkedRefs = React.useMemo(() => {
    if (!sContent.trim()) return [];
    const lower = sContent.toLowerCase();
    return linkableSkills.filter((cand) => {
      if (sLinkedIds.includes(cand.id)) return false;
      const cname = cand.name.trim().toLowerCase();
      const stem = cname.endsWith('.md') ? cname.slice(0, -3) : cname;
      return (
        (cname.endsWith('.md') && lower.includes(cname)) ||
        (stem.length >= 6 && lower.includes(`${stem}.md`))
      );
    });
  }, [sContent, linkableSkills, sLinkedIds]);

  const handleImportSkillFile = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    if (file.size > 512 * 1024) {
      setStatusNotice('ไฟล์สกิลใหญ่เกิน 512 KB');
      return;
    }
    try {
      const raw = await file.text();
      const parsed = await apiFetch<{ name: string; description: string; content: string }>(
        '/api/skills/parse',
        { method: 'POST', body: JSON.stringify({ raw, filename: file.name }) }
      );
      setEditingSkillId(null);
      setSName(parsed.name);
      setSDesc(parsed.description);
      setSContent(parsed.content);
      setSEnabled(true);
      setStatusNotice(`นำเข้าไฟล์ ${file.name} แล้ว — ตรวจสอบแล้วกด "บันทึกสกิล"`);
    } catch (e) {
      setStatusNotice(`อ่านไฟล์สกิลไม่สำเร็จ: ${String(e)}`);
    }
  };

  const handleSaveSkill = async () => {
    if (!sName.trim() || !sContent.trim()) {
      setStatusNotice('กรุณากรอกชื่อสกิลและเนื้อหาคำสั่งสกิล');
      return;
    }
    setSavingSkill(true);
    setStatusNotice(null);
    try {
      const body = {
        name: sName.trim(),
        description: sDesc.trim(),
        content: sContent.trim(),
        enabled: sEnabled,
        always_active: sAlwaysActive,
        linked_skill_ids: sLinkedIds.filter((id) => id !== editingSkillId),
      };
      if (editingSkillId) {
        await apiFetch(`/api/skills/${editingSkillId}`, {
          method: 'PATCH',
          body: JSON.stringify(body),
        });
      } else {
        await apiFetch('/api/skills', {
          method: 'POST',
          body: JSON.stringify(body),
        });
      }
      const list = await apiFetch<{ skills: SkillRecord[] }>('/api/skills');
      onSkillsChanged(list.skills);
      resetSkillForm();
      setStatusNotice('บันทึกสกิลเรียบร้อยแล้ว');
    } catch (e) {
      setStatusNotice(`บันทึกสกิลไม่สำเร็จ: ${String(e)}`);
    } finally {
      setSavingSkill(false);
    }
  };

  const handleToggleSkill = async (sk: SkillRecord) => {
    try {
      await apiFetch(`/api/skills/${sk.id}`, {
        method: 'PATCH',
        body: JSON.stringify({
          name: sk.name,
          description: sk.description,
          content: sk.content,
          enabled: !sk.enabled,
          always_active: sk.always_active,
          linked_skill_ids: sk.linked_skill_ids || [],
        }),
      });
      const list = await apiFetch<{ skills: SkillRecord[] }>('/api/skills');
      onSkillsChanged(list.skills);
    } catch (e) {
      setStatusNotice(`อัปเดตสถานะสกิลไม่สำเร็จ: ${String(e)}`);
    }
  };

  const handleDeleteSkill = async (id: string) => {
    try {
      await apiFetch(`/api/skills/${id}`, { method: 'DELETE' });
      const list = await apiFetch<{ skills: SkillRecord[] }>('/api/skills');
      onSkillsChanged(list.skills);
      if (editingSkillId === id) resetSkillForm();
    } catch (e) {
      setStatusNotice(`ลบสกิลไม่สำเร็จ: ${String(e)}`);
    }
  };

  // OpenCode loading state
  const [ocBusy, setOcBusy] = React.useState(false);
  const promptFileRef = React.useRef<HTMLInputElement>(null);

  const handleImportPromptFile = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    if (file.size > 512 * 1024) {
      setStatusNotice('ไฟล์ Prompt ใหญ่เกิน 512 KB');
      return;
    }
    try {
      const txt = await file.text();
      setDraftSettings((s) => ({ ...s, custom_system_prompt: txt }));
      setStatusNotice(`โหลด Prompt จากไฟล์ ${file.name} แล้ว — กด "บันทึก System Prompt" เพื่อใช้งาน`);
    } catch (e) {
      setStatusNotice(`อ่านไฟล์ไม่สำเร็จ: ${String(e)}`);
    }
  };

  // Login Hub state (must stay above early return to satisfy React Rules of Hooks)
  const [loginBusy, setLoginBusy] = React.useState<string | null>(null);
  const [r9FilterMode, setR9FilterMode] = React.useState<'all' | 'ryzex_matched'>('all');

  React.useEffect(() => {
    setTab(initialTab);
  }, [initialTab, open]);

  React.useEffect(() => {
    setDraftSettings(settings);
  }, [settings]);

  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const applyPreset = (preset: ProviderPreset) => {
    setEditingId(null);
    setPName(preset.name);
    setPKind(preset.kind);
    setPBaseUrl(preset.base_url);
    setPApiKey('');
    setPDefaultModel(preset.default_model);
    setPModelsText(preset.default_model);
  };

  const editProvider = (prov: ProviderConfig) => {
    setEditingId(prov.id);
    setPName(prov.name);
    setPKind(prov.kind);
    setPBaseUrl(prov.base_url);
    setPApiKey(prov.api_key);
    setPDefaultModel(prov.default_model);
    setPModelsText(prov.models.join(', '));
  };

  const resetProviderForm = () => {
    setEditingId(null);
    setPName('');
    setPKind('openai_compat');
    setPBaseUrl('');
    setPApiKey('');
    setPDefaultModel('');
    setPModelsText('');
  };

  const handleSaveProvider = async () => {
    if (!pName.trim() || !pBaseUrl.trim()) {
      setStatusNotice('กรุณากรอกชื่อผู้ให้บริการและ Base URL');
      return;
    }
    setSavingProv(true);
    setStatusNotice(null);
    try {
      const models = pModelsText
        .split(/[\n,]/)
        .map((s) => s.trim())
        .filter(Boolean);
      const body = {
        name: pName.trim(),
        kind: pKind,
        base_url: pBaseUrl.trim(),
        api_key: pApiKey.trim(),
        default_model: pDefaultModel.trim() || models[0] || '',
        models,
        enabled: true,
      };
      if (editingId) {
        await apiFetch(`/api/providers/${editingId}`, {
          method: 'PATCH',
          body: JSON.stringify(body),
        });
      } else {
        await apiFetch('/api/providers', {
          method: 'POST',
          body: JSON.stringify(body),
        });
      }
      const list = await apiFetch<{ providers: ProviderConfig[] }>('/api/providers');
      onProvidersChanged(list.providers);
      resetProviderForm();
      setStatusNotice('บันทึกผู้ให้บริการ AI เรียบร้อยแล้ว');
    } catch (e) {
      setStatusNotice(`บันทึกไม่สำเร็จ: ${String(e)}`);
    } finally {
      setSavingProv(false);
    }
  };

  const handleDeleteProvider = async (id: string) => {
    try {
      await apiFetch(`/api/providers/${id}`, { method: 'DELETE' });
      const list = await apiFetch<{ providers: ProviderConfig[] }>('/api/providers');
      onProvidersChanged(list.providers);
    } catch (e) {
      setStatusNotice(`ลบไม่สำเร็จ: ${String(e)}`);
    }
  };

  const handleTestProvider = async (id: string) => {
    setTestingId(id);
    try {
      const res = await apiFetch<{
        ok: boolean;
        message: string;
        provider?: ProviderConfig;
      }>(`/api/providers/${id}/test`, { method: 'POST' });
      setTestResults((prev) => ({ ...prev, [id]: { ok: res.ok, msg: res.message } }));
      if (res.ok) {
        const list = await apiFetch<{ providers: ProviderConfig[] }>('/api/providers');
        onProvidersChanged(list.providers);
      }
    } catch (e) {
      setTestResults((prev) => ({ ...prev, [id]: { ok: false, msg: String(e) } }));
    } finally {
      setTestingId(null);
    }
  };

  const handleSaveSettings = async () => {
    setSavingSettings(true);
    setStatusNotice(null);
    try {
      const res = await apiFetch<{ settings: AppSettings }>('/api/settings', {
        method: 'PATCH',
        body: JSON.stringify(draftSettings),
      });
      onSettingsSaved(res.settings);
      setStatusNotice('บันทึกการตั้งค่าเรียบร้อยแล้ว');
    } catch (e) {
      setStatusNotice(`บันทึกไม่สำเร็จ: ${String(e)}`);
    } finally {
      setSavingSettings(false);
    }
  };

  const handleRefreshOpenCode = async () => {
    setOcBusy(true);
    try {
      await apiFetch('/api/opencode/models').catch(() => {});
      const st = await apiFetch<OpenCodeStatus>('/api/opencode/status');
      onOpenCodeChanged(st);
      setStatusNotice(`โหลดโมเดล OpenCode แล้ว (${st.models.length} โมเดล)`);
    } catch (e) {
      setStatusNotice(`โหลด OpenCode ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setOcBusy(false);
    }
  };

  const handleToggleOpenCodeServer = async () => {
    setOcBusy(true);
    try {
      if (opencode.server_running) {
        const res = await apiFetch<{ status: OpenCodeStatus }>('/api/opencode/server/stop', {
          method: 'POST',
        });
        onOpenCodeChanged(res.status);
        setStatusNotice('หยุด OpenCode Server แล้ว');
      } else {
        const res = await apiFetch<{ status: OpenCodeStatus; url: string }>(
          '/api/opencode/server/start',
          {
            method: 'POST',
            body: JSON.stringify({ port: draftSettings.opencode_server_port }),
          }
        );
        onOpenCodeChanged(res.status);
        setStatusNotice(`เปิด OpenCode Server ที่ ${res.url} แล้ว`);
      }
    } catch (e) {
      setStatusNotice(`จัดการ OpenCode Server ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setOcBusy(false);
    }
  };

  // Login Hub handlers (9Router Auto-Connect + OpenRouter 1-Click PKCE)

  const handleRefreshLoginHub = async () => {
    setLoginBusy('refresh');
    setStatusNotice(null);
    try {
      const [cliRes, r9Res, provRes] = await Promise.all([
        apiFetch<{ cli_agents: CliAgentStatus[] }>('/api/cli-agents/status'),
        apiFetch<{ router9: Router9Status }>('/api/router9/status'),
        apiFetch<{ providers: ProviderConfig[] }>('/api/providers'),
      ]);
      onCliAgentsChanged(cliRes.cli_agents || []);
      onRouter9Changed(r9Res.router9);
      onProvidersChanged(provRes.providers || []);
      setStatusNotice('อัปเดตสถานะการเชื่อมต่อแล้ว');
    } catch (e) {
      setStatusNotice(`รีเฟรชสถานะไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handleOpenRouterOAuth = async () => {
    setLoginBusy('openrouter_oauth');
    setStatusNotice(null);
    try {
      const res = await apiFetch<{ message?: string }>('/api/oauth/openrouter/start', {
        method: 'POST',
      });
      setStatusNotice(res.message || 'เปิดเบราว์เซอร์สำหรับล็อกอิน OpenRouter แล้ว — รอรับสิทธิ์อัตโนมัติ');
    } catch (e) {
      setStatusNotice(`เริ่มล็อกอิน OpenRouter ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handleConnectRouter9Auto = async () => {
    setLoginBusy('router9_connect');
    setStatusNotice(null);
    try {
      const res = await apiFetch<{
        synced_count: number;
        providers: ProviderConfig[];
        router9: Router9Status;
      }>('/api/router9/connect', {
        method: 'POST',
        body: JSON.stringify({ filter_mode: r9FilterMode }),
      });
      onProvidersChanged(res.providers);
      onRouter9Changed(res.router9);
      setStatusNotice(`เชื่อม 9Router อัตโนมัติสำเร็จ (${res.synced_count} โมเดล/Combo) — เลือกใช้ในช่องโมเดลได้เลย`);
    } catch (e) {
      setStatusNotice(`เชื่อม 9Router ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handleStopRouter9 = async () => {
    setLoginBusy('router9_stop');
    setStatusNotice(null);
    try {
      const res = await apiFetch<{ router9: Router9Status }>('/api/router9/stop', { method: 'POST' });
      onRouter9Changed(res.router9);
      setStatusNotice('หยุด 9Router แล้ว');
    } catch (e) {
      setStatusNotice(`หยุด 9Router ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handleSyncRouter9 = async () => {
    setLoginBusy('router9_sync');
    setStatusNotice(null);
    try {
      const res = await apiFetch<{
        synced_count: number;
        providers: ProviderConfig[];
        router9: Router9Status;
      }>('/api/router9/sync', {
        method: 'POST',
        body: JSON.stringify({ filter_mode: r9FilterMode }),
      });
      onProvidersChanged(res.providers);
      onRouter9Changed(res.router9);
      setStatusNotice(`ซิงก์โมเดลจาก 9Router สำเร็จ (${res.synced_count} โมเดล) — เลือกใช้ใน Model Picker ได้เลย`);
    } catch (e) {
      setStatusNotice(`ซิงก์ 9Router ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handlePruneRouter9 = async () => {
    setLoginBusy('router9_prune');
    setStatusNotice('กำลังเทสต์โมเดลใน 9Router ทั้งหมดและคัดตัวที่ตายออก (รอประมาณ 20–40 วินาที)...');
    try {
      const res = await apiFetch<{
        result: {
          tested_count: number;
          alive_count: number;
          rate_limited_count: number;
          kept_count: number;
          removed_count: number;
        };
        providers: ProviderConfig[];
        router9: Router9Status;
      }>('/api/router9/prune', {
        method: 'POST',
        body: JSON.stringify({ also_prune_9router_db: true }),
      });
      onProvidersChanged(res.providers);
      onRouter9Changed(res.router9);
      const r = res.result;
      setStatusNotice(
        `เทสต์ ${r.tested_count} โมเดลเสร็จ: เก็บที่ใช้ได้ ${r.kept_count} ตัว (ตอบสด ${r.alive_count} · ติด 429 ${r.rate_limited_count}) · ลบตัวที่พังออก ${r.removed_count} ตัว`
      );
    } catch (e) {
      setStatusNotice(`เทสต์/คัดโมเดลไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoginBusy(null);
    }
  };

  const handleOpenExternal = async (url: string) => {
    try {
      await apiFetch('/api/shell/open-url', {
        method: 'POST',
        body: JSON.stringify({ url }),
      });
    } catch {
      window.open(url, '_blank');
    }
  };

  const handlePickWorkspace = async () => {
    try {
      const res = await apiFetch<{ path?: string | null }>('/api/shell/pick-folder', {
        method: 'POST',
      });
      if (res.path) {
        setDraftSettings((prev) => ({ ...prev, opencode_workspace: res.path || '' }));
      }
    } catch {
      // ignore
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-xs"
      onClick={onClose}
    >
      <div
        className="flex max-h-[88vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] shadow-2xl ryzex-view-enter"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between gap-3 border-b border-[var(--line)] px-5 py-3.5">
          <div className="flex min-w-0 flex-1 items-center gap-3">
            <h2 className="shrink-0 text-base font-semibold text-[var(--text)]">ตั้งค่าระบบ</h2>
            <div className="min-w-0 flex-1">
              <SegmentedControl
                ariaLabel="Settings tabs"
                value={tab}
                onChange={setTab}
                options={[
                  { value: 'login', label: 'ล็อกอิน AI', icon: <LogIn className="size-3.5" /> },
                  { value: 'gateway', label: 'Router 1:1', icon: <Activity className="size-3.5" /> },
                  { value: 'providers', label: 'API Key', icon: <KeyRound className="size-3.5" /> },
                  { value: 'prompt', label: 'Prompt', icon: <FileText className="size-3.5" /> },
                  { value: 'skills', label: `Skills (${skills.filter((s) => s.enabled).length})`, icon: <Sparkles className="size-3.5" /> },
                  { value: 'opencode', label: 'OpenCode', icon: <Terminal className="size-3.5" /> },
                  { value: 'roblox', label: 'Roblox', icon: <Sliders className="size-3.5" /> },
                ]}
              />
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="ปิดหน้าต่างตั้งค่า"
            className="grid size-8 shrink-0 place-items-center rounded-lg text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
          >
            <X className="size-4" />
          </button>
        </div>

        {statusNotice && (
          <div className="flex items-center justify-between border-b border-emerald-500/20 bg-emerald-500/10 px-5 py-2 text-xs text-emerald-300">
            <span>{statusNotice}</span>
            <button type="button" onClick={() => setStatusNotice(null)}>
              <X className="size-3.5" />
            </button>
          </div>
        )}

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-5">
          {tab === 'gateway' && (
            <GatewayPanel
              serverPort={serverPort}
              settings={draftSettings}
              providers={providers}
              cliAgents={cliAgents}
              combos={combos}
              gatewayKeys={gatewayKeys}
              stats={gatewayStats}
              tools={connectedTools}
              onCombosChanged={onCombosChanged}
              onKeysChanged={onGatewayKeysChanged}
              onStatsChanged={onGatewayStatsChanged}
              onToolsChanged={onConnectedToolsChanged}
              onSettingsSaved={(s) => {
                setDraftSettings(s);
                onSettingsSaved(s);
              }}
              onNotice={(m) => setStatusNotice(m)}
            />
          )}

          {tab === 'login' && (() => {
            const router9Prov = providers.find((p) => p.id === 'router9');
            const syncedModels = router9Prov?.models || [];
            const isConnected = Boolean(
              router9?.running && (syncedModels.length > 0 || router9?.synced)
            );
            const displayCount = syncedModels.length || router9?.synced_count || 0;
            const comboList = router9?.combos || [];
            return (
              <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h3 className="text-sm font-semibold text-[var(--text)]">
                      ล็อกอิน AI (เชื่อมต่ออัตโนมัติ)
                    </h3>
                    <p className="mt-0.5 text-[11.5px] text-[var(--faint)]">
                      เชื่อมบัญชีทั้งหมดจาก 9Router เข้า Ryzex ให้อัตโนมัติในคลิกเดียว หรือล็อกอิน OpenRouter ผ่านเบราว์เซอร์
                    </p>
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={loginBusy !== null}
                    onClick={() => void handleRefreshLoginHub()}
                  >
                    {loginBusy === 'refresh' ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <RefreshCw className="size-3.5" />
                    )}
                    <span>รีเฟรชสถานะ</span>
                  </Button>
                </div>

                {/* 1. Primary: 9Router Auto-Connect */}
                <div className="rounded-2xl border border-sky-500/35 bg-sky-500/[0.05] p-4 space-y-3.5">
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2 text-sm font-semibold text-[var(--text)]">
                        <PlugZap className="size-4 text-sky-400" />
                        <span>9Router Auto-Connect</span>
                        <span
                          className={cn(
                            'rounded-full px-2.5 py-0.5 text-[11px] font-medium',
                            isConnected
                              ? 'bg-emerald-500/15 text-emerald-300'
                              : router9?.running
                              ? 'bg-sky-500/15 text-sky-300'
                              : router9?.installed
                              ? 'bg-amber-500/15 text-amber-300'
                              : 'bg-zinc-500/15 text-[var(--faint)]'
                          )}
                        >
                          {isConnected
                            ? `เชื่อมแล้ว · ${displayCount} โมเดล`
                            : router9?.running
                            ? `ออนไลน์ · ${router9.models.length} โมเดล`
                            : router9?.installed
                            ? 'พบในเครื่อง · พร้อมเชื่อมอัตโนมัติ'
                            : 'ยังไม่พบในเครื่อง'}
                        </span>
                      </div>
                      <p className="mt-1 text-[12px] text-[var(--muted)]">
                        เปิด 9Router (<span className="font-mono text-[var(--text)]">127.0.0.1:20128</span>) แล้วดึงบัญชี / Combo ที่ล็อกอินไว้ใน 9Router เข้ามาใช้งานกับแชทและ Roblox DEX Tools อัตโนมัติทันที
                      </p>
                      {router9?.error && !router9.running && (
                        <div className="mt-1.5 text-[11px] text-amber-300/90">{router9.error}</div>
                      )}
                    </div>

                    <Button
                      size="md"
                      variant="primary"
                      disabled={loginBusy !== null || (!router9?.installed && !router9?.running)}
                      onClick={() => void handleConnectRouter9Auto()}
                    >
                      {loginBusy === 'router9_connect' ? (
                        <Loader2 className="size-4 animate-spin" />
                      ) : (
                        <PlugZap className="size-4" />
                      )}
                      <span>{isConnected ? 'ซิงก์ & เชื่อมใหม่อัตโนมัติ' : 'เชื่อม 9Router อัตโนมัติ'}</span>
                    </Button>
                  </div>

                  {!router9?.installed && !router9?.running && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--line-strong)] bg-[var(--bg)] px-3 py-2 text-xs">
                      <span className="text-[var(--muted)]">
                        ติดตั้งครั้งเดียวผ่าน Terminal: <code className="font-mono text-sky-300">npm i -g 9router</code>
                      </span>
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() =>
                          void copyText('npm i -g 9router').then(() =>
                            setStatusNotice('คัดลอกคำสั่ง npm i -g 9router แล้ว')
                          )
                        }
                      >
                        <Copy className="size-3.5" />
                        <span>คัดลอกคำสั่ง</span>
                      </Button>
                    </div>
                  )}

                  {syncedModels.length > 0 && (
                    <div className="rounded-xl border border-[var(--line)] bg-[var(--bg)]/70 p-2.5 space-y-1.5">
                      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--muted)]">
                        <span>
                          พร้อมใช้ในช่องเลือกโมเดล ({syncedModels.length} รายการ
                          {comboList.length > 0 ? ` · Combo ${comboList.length} ชุด` : ''})
                        </span>
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {syncedModels.slice(0, 8).map((m) => (
                          <span
                            key={m}
                            className="rounded-md border border-[var(--line-strong)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--text)]"
                          >
                            {m}
                          </span>
                        ))}
                        {syncedModels.length > 8 && (
                          <span className="px-1.5 py-0.5 text-[10.5px] text-[var(--faint)]">
                            +{syncedModels.length - 8} โมเดล
                          </span>
                        )}
                      </div>
                    </div>
                  )}

                  <div className="flex flex-wrap items-center justify-between gap-3 border-t border-sky-500/20 pt-3">
                    <div className="flex flex-wrap items-center gap-4">
                      <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
                        <input
                          type="checkbox"
                          checked={draftSettings.auto_connect_router9 !== false}
                          onChange={(e) => {
                            const checked = e.target.checked;
                            const next = {
                              ...draftSettings,
                              auto_connect_router9: checked,
                              auto_start_router9: checked,
                            };
                            setDraftSettings(next);
                            void apiFetch<{ settings: AppSettings }>('/api/settings', {
                              method: 'PATCH',
                              body: JSON.stringify(next),
                            }).then((res) => {
                              onSettingsSaved(res.settings);
                              setStatusNotice(
                                checked
                                  ? 'เปิดเชื่อม 9Router อัตโนมัติตอนเปิดโปรแกรมแล้ว'
                                  : 'ปิดเชื่อม 9Router อัตโนมัติตอนเปิดโปรแกรมแล้ว'
                              );
                            });
                          }}
                          className="rounded border-[var(--line-strong)]"
                        />
                        <span>เชื่อม 9Router อัตโนมัติตอนเปิดโปรแกรม</span>
                      </label>

                      <div className="flex items-center gap-1.5">
                        <span className="text-[11px] text-[var(--faint)]">แสดงโมเดล:</span>
                        <SegmentedControl
                          ariaLabel="9Router model filter"
                          value={r9FilterMode}
                          onChange={setR9FilterMode}
                          options={[
                            { value: 'all', label: 'ทั้งหมด (รวม Combo)' },
                            { value: 'ryzex_matched', label: 'เฉพาะค่ายหลัก' },
                          ]}
                        />
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      {router9?.running && router9?.managed && (
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={loginBusy !== null}
                          onClick={() => void handleStopRouter9()}
                        >
                          <Square className="size-3.5" />
                          <span>หยุด 9Router</span>
                        </Button>
                      )}

                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() =>
                          void handleOpenExternal(
                            router9?.running
                              ? router9.dashboard_url
                              : 'https://github.com/decolua/9router'
                          )
                        }
                      >
                        <ExternalLink className="size-3.5" />
                        <span>{router9?.running ? 'เปิดหน้า Login 9Router' : 'วิธีตั้งค่า 9Router'}</span>
                      </Button>

                      {router9?.running && (
                        <>
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={loginBusy !== null}
                            onClick={() => void handlePruneRouter9()}
                            title="ยิงเทสต์โมเดลจริงแล้วลบตัวที่ใช้งานไม่ได้ออกจาก Ryzex และ 9Router"
                          >
                            {loginBusy === 'router9_prune' ? (
                              <Loader2 className="size-3.5 animate-spin" />
                            ) : (
                              <Trash2 className="size-3.5 text-rose-300" />
                            )}
                            <span>เทสต์ &amp; ลบตัวพังออก</span>
                          </Button>
                          <Button
                            size="sm"
                            variant="accent"
                            disabled={loginBusy !== null}
                            onClick={() => void handleSyncRouter9()}
                          >
                            {loginBusy === 'router9_sync' ? (
                              <Loader2 className="size-3.5 animate-spin" />
                            ) : (
                              <RefreshCw className="size-3.5" />
                            )}
                            <span>ซิงก์โมเดล</span>
                          </Button>
                        </>
                      )}
                    </div>
                  </div>
                </div>

                {/* 2. Secondary: OpenRouter Official 1-Click PKCE OAuth */}
                <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 flex flex-wrap items-center justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2 text-xs font-semibold text-[var(--text)]">
                      <span>OpenRouter — ล็อกอินผ่านเบราว์เซอร์ 1-Click (PKCE OAuth)</span>
                      {providers.some((p) => p.id === 'openrouter_oauth') && (
                        <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10.5px] text-emerald-300">
                          เชื่อมต่อแล้ว
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 text-[11.5px] text-[var(--faint)]">
                      ใช้กรณีต้องการล็อกอิน OpenRouter โดยตรงผ่านเบราว์เซอร์ ไม่ต้องวาง Key เอง
                    </p>
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={loginBusy !== null}
                    onClick={() => void handleOpenRouterOAuth()}
                  >
                    {loginBusy === 'openrouter_oauth' ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <LogIn className="size-3.5" />
                    )}
                    <span>ล็อกอิน OpenRouter</span>
                  </Button>
                </div>
              </div>
            );
          })()}

          {tab === 'providers' && (
            <div className="space-y-5">
              {/* Presets grid (1:1 ryzex-desktop style) */}
              <div>
                <div className="mb-2 text-xs font-semibold text-[var(--muted)]">
                  เลือกเทมเพลตผู้ให้บริการด่วน (หรือกำหนด Custom เอง)
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-5">
                  {(catalog?.provider_presets || []).map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => applyPreset(preset)}
                      className="rounded-xl border border-[var(--line-strong)] bg-[var(--card)] p-2.5 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--panel-subtle)]"
                    >
                      <div className="truncate text-xs font-semibold text-[var(--text)]">
                        {preset.name}
                      </div>
                      <div className="mt-0.5 truncate text-[10.5px] text-[var(--faint)]">
                        {preset.subtitle}
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              {/* Add / Edit Provider Form */}
              <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-3">
                <div className="flex items-center justify-between">
                  <div className="text-xs font-semibold text-[var(--text)]">
                    {editingId ? 'แก้ไขผู้ให้บริการ AI' : 'เพิ่มผู้ให้บริการ AI ใหม่'}
                  </div>
                  {editingId && (
                    <button
                      type="button"
                      onClick={resetProviderForm}
                      className="text-xs text-[var(--muted)] hover:text-[var(--text)]"
                    >
                      ยกเลิกการแก้ไข
                    </button>
                  )}
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <Field label="ชื่อผู้ให้บริการ">
                    <input
                      value={pName}
                      onChange={(e) => setPName(e.target.value)}
                      placeholder="เช่น Linkzy API / OpenRouter / Gemini"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                  <Field label="รูปแบบ API">
                    <select
                      value={pKind}
                      onChange={(e) => setPKind(e.target.value as 'openai_compat' | 'anthropic' | 'ollama')}
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    >
                      <option value="openai_compat">OpenAI-Compatible (/v1/chat/completions)</option>
                      <option value="anthropic">Anthropic Claude (/v1/messages)</option>
                      <option value="ollama">Ollama Native (/api/chat)</option>
                    </select>
                  </Field>
                  <Field label="Base URL">
                    <input
                      value={pBaseUrl}
                      onChange={(e) => setPBaseUrl(e.target.value)}
                      placeholder="https://api.openai.com/v1"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                  <Field label="API Key (เว้นว่างได้สำหรับ Ollama / Local)">
                    <input
                      type="password"
                      value={pApiKey}
                      onChange={(e) => setPApiKey(e.target.value)}
                      placeholder="sk-..."
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                  <Field label="โมเดลเริ่มต้น (Default Model)">
                    <input
                      value={pDefaultModel}
                      onChange={(e) => setPDefaultModel(e.target.value)}
                      placeholder="เช่น gpt-4.1-mini, gemini-2.5-flash"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                  <Field label="รายการโมเดลเพิ่มเติม (คั่นด้วย ,)">
                    <input
                      value={pModelsText}
                      onChange={(e) => setPModelsText(e.target.value)}
                      placeholder="model-a, model-b (หรือกดทดสอบเพื่อดึงอัตโนมัติ)"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                </div>

                <div className="flex justify-end">
                  <Button variant="primary" size="sm" onClick={handleSaveProvider} disabled={savingProv}>
                    {savingProv ? <Loader2 className="size-3.5 animate-spin" /> : <Plus className="size-3.5" />}
                    <span>{editingId ? 'อัปเดตผู้ให้บริการ' : 'เพิ่มผู้ให้บริการ'}</span>
                  </Button>
                </div>
              </div>

              {/* Saved Providers List */}
              <div className="space-y-2">
                <div className="text-xs font-semibold text-[var(--muted)]">
                  ผู้ให้บริการที่เพิ่มไว้ ({providers.length})
                </div>
                {providers.length === 0 ? (
                  <div className="rounded-xl border border-dashed border-[var(--line-strong)] p-5 text-center text-xs text-[var(--faint)]">
                    ยังไม่ได้เพิ่มผู้ให้บริการ API — ตอนนี้สามารถใช้ OpenCode ได้เลย หรือเลือกเทมเพลตด้านบนเพื่อเพิ่มค่ายอื่น
                  </div>
                ) : (
                  <div className="space-y-2">
                    {providers.map((prov) => {
                      const tr = testResults[prov.id];
                      return (
                        <div
                          key={prov.id}
                          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--line-strong)] bg-[var(--card)] p-3"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <span className="text-xs font-semibold text-[var(--text)]">{prov.name}</span>
                              <span className="rounded bg-[var(--panel-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                                {prov.kind}
                              </span>
                              <span className="font-mono text-[10.5px] text-[var(--faint)]">
                                {prov.models.length} โมเดล
                              </span>
                            </div>
                            <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--faint)]">
                              {prov.base_url} · default: {prov.default_model || '—'}
                            </div>
                            {tr && (
                              <div
                                className={cn(
                                  'mt-1 text-[11px]',
                                  tr.ok ? 'text-emerald-400' : 'text-rose-400'
                                )}
                              >
                                {tr.msg}
                              </div>
                            )}
                          </div>
                          <div className="flex items-center gap-1.5">
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => handleTestProvider(prov.id)}
                              disabled={testingId === prov.id}
                            >
                              {testingId === prov.id ? (
                                <Loader2 className="size-3.5 animate-spin" />
                              ) : (
                                <PlugZap className="size-3.5" />
                              )}
                              <span>ทดสอบ & ดึงโมเดล</span>
                            </Button>
                            <Button size="sm" variant="ghost" onClick={() => editProvider(prov)}>
                              แก้ไข
                            </Button>
                            <Button
                              size="sm"
                              variant="danger"
                              onClick={() => handleDeleteProvider(prov.id)}
                            >
                              <Trash2 className="size-3.5" />
                            </Button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'prompt' && (
            <div className="space-y-4">
              <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2 text-sm font-semibold text-[var(--text)]">
                      <span>System Prompt เริ่มต้น (บทบาท / กติกา AI)</span>
                      <span
                        className={cn(
                          'rounded-full px-2 py-0.5 text-[10.5px] font-medium',
                          draftSettings.custom_system_prompt?.trim()
                            ? 'bg-emerald-500/15 text-emerald-400'
                            : 'bg-zinc-500/15 text-[var(--muted)]'
                        )}
                      >
                        {draftSettings.custom_system_prompt?.trim()
                          ? 'ใช้งาน Custom Prompt'
                          : 'ค่าเริ่มต้นของระบบ'}
                      </span>
                    </div>
                    <p className="mt-0.5 text-[11.5px] text-[var(--faint)]">
                      กำหนดบทบาท น้ำเสียง ภาษา หรือคำสั่งเริ่มต้นของ AI ทุกครั้งที่แชท (วางข้อความเองหรือนำเข้าจากไฟล์ .md / .txt ได้)
                    </p>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <input
                      ref={promptFileRef}
                      type="file"
                      accept=".md,.txt,.prompt,text/markdown,text/plain"
                      className="hidden"
                      onChange={(e) => {
                        handleImportPromptFile(e.target.files);
                        e.target.value = '';
                      }}
                    />
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => promptFileRef.current?.click()}
                    >
                      <Upload className="size-3.5" />
                      <span>โหลดจากไฟล์ .md / .txt</span>
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setDraftSettings((s) => ({
                          ...s,
                          custom_system_prompt: '',
                          custom_system_prompt_mode: 'prepend',
                        }));
                        setStatusNotice('ล้างเป็นค่าเริ่มต้นแล้ว — กดบันทึกเพื่อยืนยัน');
                      }}
                      disabled={!draftSettings.custom_system_prompt}
                    >
                      <RotateCcw className="size-3.5" />
                      <span>ล้าง</span>
                    </Button>
                  </div>
                </div>

                <Field label="โหมดการรวมกับเครื่องมือ Roblox DEX Tools">
                  <SegmentedControl
                    ariaLabel="System prompt mode"
                    value={draftSettings.custom_system_prompt_mode || 'prepend'}
                    onChange={(v) =>
                      setDraftSettings((s) => ({
                        ...s,
                        custom_system_prompt_mode: v as 'prepend' | 'replace',
                      }))
                    }
                    options={[
                      {
                        value: 'prepend',
                        label: 'ใช้เป็นบทบาทหลัก + เปิดใช้ DEX Tools (แนะนำ)',
                      },
                      {
                        value: 'replace',
                        label: 'แทนที่ System Prompt เดิมทั้งหมด',
                      },
                    ]}
                  />
                </Field>

                <Field label="เนื้อหา System Prompt (เว้นว่าง = ใช้ค่าเริ่มต้นของแอป)">
                  <textarea
                    rows={14}
                    value={draftSettings.custom_system_prompt || ''}
                    onChange={(e) =>
                      setDraftSettings((s) => ({
                        ...s,
                        custom_system_prompt: e.target.value,
                      }))
                    }
                    placeholder="วาง System Prompt หรือบทบาทที่ต้องการตรงนี้ หรือกดปุ่ม 'โหลดจากไฟล์ .md / .txt' ด้านบน..."
                    className="w-full resize-y rounded-xl border border-[var(--line-strong)] bg-[var(--bg)] p-3 font-mono text-xs leading-relaxed text-[var(--text)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </Field>

                <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                  <span className="font-mono text-[11px] text-[var(--faint)]">
                    {(draftSettings.custom_system_prompt || '').length.toLocaleString()} ตัวอักษร ·{' '}
                    {(draftSettings.custom_system_prompt || '')
                      ? (draftSettings.custom_system_prompt || '').split(/\r?\n/).length
                      : 0}{' '}
                    บรรทัด
                  </span>
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={handleSaveSettings}
                    disabled={savingSettings}
                  >
                    {savingSettings ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Save className="size-3.5" />
                    )}
                    <span>บันทึก System Prompt</span>
                  </Button>
                </div>
              </div>
            </div>
          )}

          {tab === 'skills' && (
            <div className="space-y-5">
              {/* Starter templates + SKILL.md import */}
              <div>
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                  <span className="text-xs font-semibold text-[var(--muted)]">
                    สกิลตัวอย่าง (กดเพื่อเติมลงฟอร์ม) หรือนำเข้าไฟล์ SKILL.md
                  </span>
                  <div>
                    <input
                      ref={skillFileRef}
                      type="file"
                      accept=".md,.txt,.prompt,text/markdown,text/plain"
                      className="hidden"
                      onChange={(e) => {
                        handleImportSkillFile(e.target.files);
                        e.target.value = '';
                      }}
                    />
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => skillFileRef.current?.click()}
                    >
                      <Upload className="size-3.5" />
                      <span>นำเข้าไฟล์ SKILL.md / .md</span>
                    </Button>
                  </div>
                </div>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  {(catalog?.skill_templates || []).map((tpl) => (
                    <button
                      key={tpl.id}
                      type="button"
                      onClick={() => applySkillTemplate(tpl)}
                      className="rounded-xl border border-[var(--line-strong)] bg-[var(--card)] p-3 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--panel-subtle)]"
                    >
                      <div className="truncate text-xs font-semibold text-[var(--text)]">
                        {tpl.name}
                      </div>
                      <div className="mt-1 line-clamp-2 text-[10.5px] text-[var(--faint)]">
                        {tpl.description}
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              {/* Create / Edit Skill Form */}
              <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-3">
                <div className="flex items-center justify-between">
                  <div className="text-xs font-semibold text-[var(--text)]">
                    {editingSkillId ? 'แก้ไขสกิล' : 'สร้างสกิลใหม่'}
                  </div>
                  {editingSkillId && (
                    <button
                      type="button"
                      onClick={resetSkillForm}
                      className="text-xs text-[var(--muted)] hover:text-[var(--text)]"
                    >
                      ยกเลิกการแก้ไข
                    </button>
                  )}
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <Field label="ชื่อสกิล">
                    <input
                      value={sName}
                      onChange={(e) => setSName(e.target.value)}
                      placeholder="เช่น Roblox HUD Builder / Luau Clean Code"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                  <Field label="คำอธิบายสั้นๆ (บอก AI ว่าควรใช้สกิลนี้เมื่อไหร่)">
                    <input
                      value={sDesc}
                      onChange={(e) => setSDesc(e.target.value)}
                      placeholder="เช่น ใช้เมื่อสร้าง ScreenGui / HUD หรือจัดหน้าตา UI"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </Field>
                </div>

                <Field label="โหมดการเรียกใช้งาน">
                  <SegmentedControl
                    ariaLabel="Skill activation mode"
                    value={sAlwaysActive ? 'always' : 'ondemand'}
                    onChange={(v) => setSAlwaysActive(v === 'always')}
                    options={[
                      {
                        value: 'ondemand',
                        label: 'On-Demand — AI โหลดผ่าน tool use_skill เมื่อตรงงาน (ประหยัด token)',
                      },
                      {
                        value: 'always',
                        label: 'Always-On — แนบเข้า System Prompt ทุกข้อความ',
                      },
                    ]}
                  />
                </Field>

                <Field label="คำสั่ง / กติกา / ตัวอย่างโค้ดของสกิล (Markdown)">
                  <textarea
                    rows={8}
                    value={sContent}
                    onChange={(e) => setSContent(e.target.value)}
                    placeholder="# ขั้นตอนและกติกาของสกิล..."
                    className="w-full resize-y rounded-xl border border-[var(--line-strong)] bg-[var(--bg)] p-3 font-mono text-xs leading-relaxed text-[var(--text)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </Field>

                <Field label="เชื่อมโยงกับสกิล / ไฟล์อ้างอิงอื่น (โหลดคู่กันอัตโนมัติเมื่อเรียกใช้สกิลนี้)">
                  <div className="space-y-2 rounded-xl border border-[var(--line-strong)] bg-[var(--bg)] p-2.5">
                    {detectedUnlinkedRefs.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-200">
                        <span>พบการอ้างอิงในเนื้อหา:</span>
                        {detectedUnlinkedRefs.map((refSk) => (
                          <button
                            key={refSk.id}
                            type="button"
                            onClick={() => toggleLinkedSkillId(refSk.id)}
                            className="inline-flex items-center gap-1 rounded-md border border-amber-400/40 bg-amber-500/20 px-2 py-0.5 font-mono text-[10.5px] font-medium text-amber-100 hover:bg-amber-500/30"
                          >
                            <Link2 className="size-3" />
                            <span>+ เชื่อม {refSk.name}</span>
                          </button>
                        ))}
                      </div>
                    )}
                    {linkableSkills.length === 0 ? (
                      <div className="text-[11px] text-[var(--faint)]">
                        ยังไม่มีสกิลอื่นให้เชื่อม — เพิ่มสกิลหรือไฟล์ .md อ้างอิงก่อนแล้วค่อยมาเชื่อมกันได้
                      </div>
                    ) : (
                      <div className="flex flex-wrap gap-1.5">
                        {linkableSkills.map((cand) => {
                          const linked = sLinkedIds.includes(cand.id);
                          return (
                            <button
                              key={cand.id}
                              type="button"
                              onClick={() => toggleLinkedSkillId(cand.id)}
                              className={cn(
                                'inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] transition-colors',
                                linked
                                  ? 'border-indigo-400/50 bg-indigo-500/20 font-medium text-indigo-200'
                                  : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:border-indigo-400/35 hover:text-[var(--text)]'
                              )}
                            >
                              <Link2 className="size-3" />
                              <span className="font-mono">{cand.name}</span>
                              <span className="text-[10px] opacity-70">
                                ({Math.max(1, Math.round(cand.content.length / 1000))}k)
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                    {sLinkedIds.length > 0 && (
                      <div className="text-[10.5px] text-[var(--faint)]">
                        เมื่อเรียกใช้สกิลนี้ (ผ่าน <span className="font-mono">/ชื่อสกิล</span>, ปักหมุด, หรือ <span className="font-mono">use_skill</span>) ระบบจะโหลดไฟล์ที่เชื่อมไว้ {sLinkedIds.length} รายการไปด้วยอัตโนมัติ
                      </div>
                    )}
                  </div>
                </Field>

                <div className="flex items-center justify-between pt-1">
                  <label className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text)]">
                    <input
                      type="checkbox"
                      checked={sEnabled}
                      onChange={(e) => setSEnabled(e.target.checked)}
                      className="accent-emerald-500"
                    />
                    <span>เปิดใช้งานสกิลนี้</span>
                  </label>

                  <Button variant="primary" size="sm" onClick={handleSaveSkill} disabled={savingSkill}>
                    {savingSkill ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Plus className="size-3.5" />
                    )}
                    <span>{editingSkillId ? 'อัปเดตสกิล' : 'บันทึกสกิล'}</span>
                  </Button>
                </div>
              </div>

              {/* Installed Skills List */}
              <div className="space-y-2">
                <div className="text-xs font-semibold text-[var(--muted)]">
                  สกิลที่ติดตั้งไว้ ({skills.length})
                </div>
                {skills.length === 0 ? (
                  <div className="rounded-xl border border-dashed border-[var(--line-strong)] p-5 text-center text-xs text-[var(--faint)]">
                    ยังไม่มีสกิล — เลือกสกิลตัวอย่างด้านบน, นำเข้าไฟล์ SKILL.md, หรือสร้างสกิลเองได้เลย
                  </div>
                ) : (
                  <div className="space-y-2">
                    {skills.map((sk) => (
                      <div
                        key={sk.id}
                        className={cn(
                          'flex flex-wrap items-center justify-between gap-3 rounded-xl border p-3 transition-opacity',
                          sk.enabled
                            ? 'border-[var(--line-strong)] bg-[var(--card)]'
                            : 'border-[var(--line)] bg-[var(--bg)]/50 opacity-60'
                        )}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-xs font-semibold text-[var(--text)]">{sk.name}</span>
                            <span
                              className={cn(
                                'rounded-full px-2 py-0.5 text-[10px] font-medium',
                                sk.always_active
                                  ? 'bg-emerald-500/15 text-emerald-400'
                                  : 'bg-sky-500/15 text-sky-400'
                              )}
                            >
                              {sk.always_active ? 'Always-On' : 'On-Demand (use_skill)'}
                            </span>
                            <span className="font-mono text-[10px] text-[var(--faint)]">
                              {sk.content.length.toLocaleString()} chars
                            </span>
                            {(sk.linked_skill_ids || []).length > 0 && (
                              <span className="inline-flex items-center gap-1 rounded-full border border-indigo-400/35 bg-indigo-500/15 px-2 py-0.5 font-mono text-[10px] text-indigo-200">
                                <Link2 className="size-2.5" />
                                <span>
                                  เชื่อมกับ:{' '}
                                  {(sk.linked_skill_ids || [])
                                    .map((lid) => skills.find((x) => x.id === lid)?.name || lid)
                                    .join(', ')}
                                </span>
                              </span>
                            )}
                            {skills
                              .filter((p) => (p.linked_skill_ids || []).includes(sk.id))
                              .map((parent) => (
                                <span
                                  key={parent.id}
                                  className="inline-flex items-center gap-1 rounded-full border border-[var(--line-strong)] bg-[var(--panel-subtle)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]"
                                >
                                  <span>← อ้างอิงโดย {parent.name}</span>
                                </span>
                              ))}
                          </div>
                          {sk.description && (
                            <div className="mt-0.5 truncate text-[11px] text-[var(--muted)]">
                              {sk.description}
                            </div>
                          )}
                        </div>
                        <div className="flex items-center gap-1.5">
                          <Button
                            size="sm"
                            variant={sk.enabled ? 'secondary' : 'ghost'}
                            onClick={() => handleToggleSkill(sk)}
                          >
                            <span>{sk.enabled ? 'เปิดอยู่' : 'ปิดอยู่'}</span>
                          </Button>
                          <Button size="sm" variant="ghost" onClick={() => editSkill(sk)}>
                            แก้ไข
                          </Button>
                          <Button
                            size="sm"
                            variant="danger"
                            onClick={() => handleDeleteSkill(sk.id)}
                          >
                            <Trash2 className="size-3.5" />
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'opencode' && (
            <div className="space-y-4">
              {/* OpenCode Status Card */}
              <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5">
                    <div
                      className={cn(
                        'grid size-9 place-items-center rounded-xl border',
                        opencode.available
                          ? 'border-emerald-500/30 bg-emerald-500/15 text-emerald-400'
                          : 'border-rose-500/30 bg-rose-500/15 text-rose-400'
                      )}
                    >
                      <Terminal className="size-4" />
                    </div>
                    <div>
                      <div className="flex items-center gap-2 text-sm font-semibold text-[var(--text)]">
                        <span>OpenCode CLI Integration</span>
                        <span
                          className={cn(
                            'rounded-full px-2 py-0.5 text-[10.5px] font-medium',
                            opencode.available
                              ? 'bg-emerald-500/15 text-emerald-400'
                              : 'bg-rose-500/15 text-rose-400'
                          )}
                        >
                          {opencode.available ? `พร้อมใช้งาน v${opencode.version || '?'}` : 'ไม่พบในเครื่อง'}
                        </span>
                      </div>
                      <div className="font-mono text-[11px] text-[var(--faint)]">
                        {opencode.binary_path || opencode.error || 'Auto-detect'}
                      </div>
                    </div>
                  </div>
                  <Button size="sm" variant="secondary" onClick={handleRefreshOpenCode} disabled={ocBusy}>
                    <RefreshCw className={cn('size-3.5', ocBusy && 'animate-spin')} />
                    <span>รีเฟรชโมเดล ({opencode.models.length})</span>
                  </Button>
                </div>

                {/* Mode + Server Control */}
                <div className="grid grid-cols-1 gap-3 border-t border-[var(--line)] pt-3 sm:grid-cols-2">
                  <Field label="โหมดการทำงานของ OpenCode">
                    <SegmentedControl
                      ariaLabel="OpenCode mode"
                      value={draftSettings.opencode_mode}
                      onChange={(v) => setDraftSettings((s) => ({ ...s, opencode_mode: v }))}
                      options={[
                        { value: 'cli', label: 'Direct CLI (แนะนำ)', icon: <Cpu className="size-3.5" /> },
                        { value: 'server', label: 'Attach Server', icon: <Server className="size-3.5" /> },
                      ]}
                    />
                  </Field>

                  <Field label="Embedded `opencode serve`">
                    <div className="flex items-center gap-2">
                      <input
                        type="number"
                        value={draftSettings.opencode_server_port}
                        onChange={(e) =>
                          setDraftSettings((s) => ({
                            ...s,
                            opencode_server_port: Number(e.target.value) || 4096,
                          }))
                        }
                        className="h-8.5 w-24 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2.5 font-mono text-xs text-[var(--text)]"
                      />
                      <Button
                        size="sm"
                        variant={opencode.server_running ? 'danger' : 'secondary'}
                        onClick={handleToggleOpenCodeServer}
                        disabled={ocBusy || !opencode.available}
                      >
                        {opencode.server_running ? (
                          <>
                            <Square className="size-3" />
                            <span>หยุด Server</span>
                          </>
                        ) : (
                          <>
                            <Play className="size-3" />
                            <span>เปิด Server</span>
                          </>
                        )}
                      </Button>
                    </div>
                  </Field>

                  <Field label="Custom OpenCode Server URL (กรณีรันแยก)">
                    <input
                      value={draftSettings.opencode_server_url}
                      onChange={(e) =>
                        setDraftSettings((s) => ({ ...s, opencode_server_url: e.target.value }))
                      }
                      placeholder="http://127.0.0.1:4096"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                    />
                  </Field>

                  <Field label="Workspace Directory สำหรับ OpenCode">
                    <div className="flex items-center gap-2">
                      <input
                        value={draftSettings.opencode_workspace}
                        onChange={(e) =>
                          setDraftSettings((s) => ({ ...s, opencode_workspace: e.target.value }))
                        }
                        placeholder="(เว้นว่าง = โฟลเดอร์ปัจจุบัน)"
                        className="h-9 min-w-0 flex-1 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                      />
                      <Button size="sm" variant="secondary" onClick={handlePickWorkspace}>
                        <FolderOpen className="size-3.5" />
                      </Button>
                    </div>
                  </Field>
                </div>

                {/* Available OpenCode Models preview */}
                {opencode.models.length > 0 && (
                  <div className="border-t border-[var(--line)] pt-3">
                    <div className="mb-1.5 text-[11px] font-medium text-[var(--muted)]">
                      โมเดลที่ตรวจพบจาก OpenCode ({opencode.models.length})
                    </div>
                    <div className="flex max-h-36 flex-wrap gap-1.5 overflow-y-auto rounded-lg border border-[var(--line)] bg-[var(--bg)]/60 p-2">
                      {opencode.models.map((m) => (
                        <span
                          key={m}
                          className="rounded-md border border-[var(--line-strong)] bg-[var(--panel)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]"
                        >
                          {m}
                        </span>
                      ))}
                    </div>
                  </div>
                )}

                <div className="flex justify-end pt-1">
                  <Button variant="primary" size="sm" onClick={handleSaveSettings} disabled={savingSettings}>
                    {savingSettings ? <Loader2 className="size-3.5 animate-spin" /> : <Save className="size-3.5" />}
                    <span>บันทึกการตั้งค่า OpenCode</span>
                  </Button>
                </div>
              </div>
            </div>
          )}

          {tab === 'roblox' && (
            <div className="space-y-4">
              <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-4">
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <Field label={`Local Bridge Port (กำลังรันที่ :${serverPort})`}>
                    <input
                      type="number"
                      value={draftSettings.bridge_port}
                      onChange={(e) =>
                        setDraftSettings((s) => ({
                          ...s,
                          bridge_port: Number(e.target.value) || 18840,
                        }))
                      }
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                    />
                  </Field>

                  <Field label="Public / Tunnel URL (ถ้าใช้ ngrok / cloudflared)">
                    <input
                      value={draftSettings.public_base_url}
                      onChange={(e) =>
                        setDraftSettings((s) => ({ ...s, public_base_url: e.target.value }))
                      }
                      placeholder="เว้นว่าง = http://127.0.0.1:18840"
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                    />
                  </Field>

                  <Field label="DEX Scan Max Depth (1–8)">
                    <input
                      type="number"
                      min={1}
                      max={8}
                      value={draftSettings.max_depth}
                      onChange={(e) =>
                        setDraftSettings((s) => ({
                          ...s,
                          max_depth: Math.max(1, Math.min(8, Number(e.target.value) || 4)),
                        }))
                      }
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                    />
                  </Field>

                  <Field label="DEX Scan Max Nodes (50–2500)">
                    <input
                      type="number"
                      min={50}
                      max={2500}
                      value={draftSettings.max_nodes}
                      onChange={(e) =>
                        setDraftSettings((s) => ({
                          ...s,
                          max_nodes: Math.max(50, Math.min(2500, Number(e.target.value) || 1200)),
                        }))
                      }
                      className="h-9 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-3 font-mono text-xs text-[var(--text)]"
                    />
                  </Field>
                </div>

                <div className="flex flex-wrap gap-6 border-t border-[var(--line)] pt-3">
                  <label className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text)]">
                    <input
                      type="checkbox"
                      checked={draftSettings.auto_scan_on_connect}
                      onChange={(e) =>
                        setDraftSettings((s) => ({ ...s, auto_scan_on_connect: e.target.checked }))
                      }
                      className="accent-sky-500"
                    />
                    <span>สแกน DataModel อัตโนมัติทันทีที่เชื่อมต่อ</span>
                  </label>

                  <label className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text)]">
                    <input
                      type="checkbox"
                      checked={draftSettings.include_snapshot_in_prompt}
                      onChange={(e) =>
                        setDraftSettings((s) => ({
                          ...s,
                          include_snapshot_in_prompt: e.target.checked,
                        }))
                      }
                      className="accent-sky-500"
                    />
                    <span>แนบ Runtime Snapshot ให้ AI / OpenCode อัตโนมัติ</span>
                  </label>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-4 border-t border-[var(--line)] pt-3">
                  <Field label="โหมดสี (Theme)">
                    <SegmentedControl
                      ariaLabel="Theme"
                      value={draftSettings.theme}
                      onChange={(v) => setDraftSettings((s) => ({ ...s, theme: v }))}
                      options={[
                        { value: 'dark', label: 'Dark', icon: <Moon className="size-3.5" /> },
                        { value: 'light', label: 'Light', icon: <Sun className="size-3.5" /> },
                      ]}
                    />
                  </Field>

                  <Field label="ขนาดตัวอักษร (UI Scale)">
                    <SegmentedControl
                      ariaLabel="UI scale"
                      value={draftSettings.ui_scale}
                      onChange={(v) => setDraftSettings((s) => ({ ...s, ui_scale: v }))}
                      options={[
                        { value: 'sm', label: 'เล็ก' },
                        { value: 'md', label: 'ปกติ' },
                        { value: 'lg', label: 'ใหญ่' },
                      ]}
                    />
                  </Field>
                </div>

                <div className="flex justify-end pt-1">
                  <Button variant="primary" size="sm" onClick={handleSaveSettings} disabled={savingSettings}>
                    {savingSettings ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Check className="size-3.5" />
                    )}
                    <span>บันทึกการตั้งค่า</span>
                  </Button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="space-y-1">
      <div className="text-[11px] font-medium text-[var(--muted)]">{label}</div>
      {children}
    </div>
  );
}
