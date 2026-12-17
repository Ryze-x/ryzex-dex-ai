import * as React from 'react';
import {
  Check,
  Cpu,
  FileText,
  FolderOpen,
  KeyRound,
  Link2,
  Loader2,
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
import { Button, SegmentedControl, cn } from '../framework/primitives';
import { apiFetch } from '../lib/api';
import type { AppSettings, OpenCodeStatus, ProviderConfig, SkillRecord } from '../types/app';

export type SettingsTab = 'providers' | 'prompt' | 'skills' | 'opencode' | 'roblox';

interface SkillTemplate {
  id: string;
  name: string;
  description: string;
  always_active: boolean;
  content: string;
}

const SKILL_TEMPLATES: SkillTemplate[] = [
  {
    id: 'luau-clean',
    name: 'Roblox Luau Clean Architecture',
    description: 'Use when writing or refactoring Roblox Luau scripts for clean structure, modern task APIs, and safe error handling.',
    always_active: false,
    content: `# Roblox Luau Clean Architecture
- Use \`task.wait\`, \`task.spawn\`, \`task.delay\`, and \`task.defer\` instead of legacy \`wait\` / \`spawn\`.
- Cache services at top of file via \`game:GetService(...)\`.
- Guard optional instances with \`FindFirstChild\` / \`WaitForChild\` with timeout and wrap fallible calls in \`pcall\`.
- Provide a clean cleanup/disconnect function for all \`RBXScriptConnection\` listeners and created UI/instances.
- Keep configuration knobs in a single top \`local Config = { ... }\` table.`,
  },
  {
    id: 'hud-ui',
    name: 'Roblox ScreenGui & Modern HUD',
    description: 'Use when building or styling in-game Roblox ScreenGui panels, HUDs, status monitors, or draggable windows.',
    always_active: false,
    content: `# Roblox ScreenGui & Modern HUD
- Mount UI safely in \`Players.LocalPlayer:WaitForChild("PlayerGui")\` with \`ResetOnSpawn = false\` and clean up any previous instance with the same Name.
- Use \`UICorner\`, \`UIStroke\`, \`UIPadding\`, and \`UIListLayout\` for crisp dark-theme layout with clear typography (\`Enum.Font.GothamMedium\` / \`Code\`).
- Keep updates throttled (\`0.1s–0.25s\`) or event-driven instead of heavy per-frame work.
- Include a toggle hotkey or minimize button and a clean Close button that disconnects all loops.`,
  },
  {
    id: 'map-analyzer',
    name: 'DataModel & Map Deep Analyzer',
    description: 'Use when analyzing Roblox map layout, zones, plots, remotes, interactive prompts, or player state.',
    always_active: false,
    content: `# DataModel & Map Deep Analyzer
1. Call \`get_session_info\` first to check \`bridge_live\`.
2. Prefer built-in zero-error live tools: \`inspect_live_path\`, \`inspect_live_player\`, and \`list_live_remotes\` before writing custom \`run_luau_probe\`.
3. Cross-check coordinates (\`Position\`), \`ProximityPrompt\` texts, \`Attributes\`, and \`RemoteEvent\` paths.
4. Present findings grouped by Zone / Interactive Points / Remotes / Player State with exact instance paths.`,
  },
];

function parseSkillMarkdown(raw: string, fallbackName: string): {
  name: string;
  description: string;
  content: string;
} {
  const normalized = raw.replace(/\r\n/g, '\n');
  const fmMatch = /^---\n([\s\S]*?)\n---\n?([\s\S]*)$/.exec(normalized);
  if (!fmMatch) {
    return {
      name: fallbackName.replace(/\.(md|txt|prompt)$/i, ''),
      description: '',
      content: normalized.trim(),
    };
  }
  const fm = fmMatch[1];
  const body = fmMatch[2].trim();
  let name = fallbackName.replace(/\.(md|txt|prompt)$/i, '');
  let description = '';
  for (const line of fm.split('\n')) {
    const m = /^([a-zA-Z0-9_-]+)\s*:\s*(.+)$/.exec(line.trim());
    if (!m) continue;
    const key = m[1].toLowerCase();
    const val = m[2].trim().replace(/^["']|["']$/g, '');
    if (key === 'name' && val) name = val;
    if (key === 'description' && val) description = val;
  }
  return { name, description, content: body || normalized.trim() };
}

interface ProviderPreset {
  id: string;
  name: string;
  kind: 'openai_compat' | 'anthropic' | 'ollama';
  base_url: string;
  default_model: string;
  subtitle: string;
}

const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    id: 'gemini',
    name: 'Google Gemini',
    kind: 'openai_compat',
    base_url: 'https://generativelanguage.googleapis.com/v1beta/openai',
    default_model: 'gemini-2.5-flash',
    subtitle: 'OpenAI-compat · Gemini',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    kind: 'openai_compat',
    base_url: 'https://api.openai.com/v1',
    default_model: 'gpt-4.1-mini',
    subtitle: 'GPT · API Key',
  },
  {
    id: 'claude',
    name: 'Anthropic Claude',
    kind: 'anthropic',
    base_url: 'https://api.anthropic.com',
    default_model: 'claude-sonnet-4-5',
    subtitle: 'Claude Messages API',
  },
  {
    id: 'openrouter',
    name: 'OpenRouter',
    kind: 'openai_compat',
    base_url: 'https://openrouter.ai/api/v1',
    default_model: 'qwen/qwen3-coder:free',
    subtitle: 'รวมหลายค่าย · API Key',
  },
  {
    id: 'deepseek',
    name: 'DeepSeek',
    kind: 'openai_compat',
    base_url: 'https://api.deepseek.com/v1',
    default_model: 'deepseek-chat',
    subtitle: 'DeepSeek API',
  },
  {
    id: 'groq',
    name: 'Groq',
    kind: 'openai_compat',
    base_url: 'https://api.groq.com/openai/v1',
    default_model: 'llama-3.3-70b-versatile',
    subtitle: 'Fast LPU · API Key',
  },
  {
    id: 'nvidia',
    name: 'NVIDIA NIM',
    kind: 'openai_compat',
    base_url: 'https://integrate.api.nvidia.com/v1',
    default_model: 'meta/llama-3.3-70b-instruct',
    subtitle: 'NVIDIA API',
  },
  {
    id: 'ollama',
    name: 'Ollama (Local)',
    kind: 'ollama',
    base_url: 'http://127.0.0.1:11434',
    default_model: 'qwen2.5-coder:7b',
    subtitle: 'โลคอล · ไม่ต้องใช้ Key',
  },
  {
    id: 'lmstudio',
    name: 'LM Studio (Local)',
    kind: 'openai_compat',
    base_url: 'http://127.0.0.1:1234/v1',
    default_model: 'local-model',
    subtitle: 'โลคอล · OpenAI-compat',
  },
  {
    id: 'custom',
    name: 'Custom Provider',
    kind: 'openai_compat',
    base_url: 'https://your-api.example.com/v1',
    default_model: '',
    subtitle: 'กำหนด Endpoint เอง (เช่น linkzy.ink/api/v1)',
  },
];

interface SettingsModalProps {
  open: boolean;
  initialTab: SettingsTab;
  providers: ProviderConfig[];
  skills: SkillRecord[];
  settings: AppSettings;
  opencode: OpenCodeStatus;
  serverPort: number;
  onClose: () => void;
  onProvidersChanged: (providers: ProviderConfig[]) => void;
  onSkillsChanged: (skills: SkillRecord[]) => void;
  onSettingsSaved: (settings: AppSettings) => void;
  onOpenCodeChanged: (oc: OpenCodeStatus) => void;
}

export function SettingsModal({
  open,
  initialTab,
  providers,
  skills,
  settings,
  opencode,
  serverPort,
  onClose,
  onProvidersChanged,
  onSkillsChanged,
  onSettingsSaved,
  onOpenCodeChanged,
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
      const parsed = parseSkillMarkdown(raw, file.name);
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

  React.useEffect(() => {
    setTab(initialTab);
  }, [initialTab, open]);

  React.useEffect(() => {
    setDraftSettings(settings);
  }, [settings]);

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
          <div className="flex items-center gap-3">
            <h2 className="text-base font-semibold text-[var(--text)]">ตั้งค่าระบบ</h2>
            <SegmentedControl
              ariaLabel="Settings tabs"
              value={tab}
              onChange={setTab}
              options={[
                { value: 'providers', label: 'ผู้ให้บริการ AI', icon: <KeyRound className="size-3.5" /> },
                { value: 'prompt', label: 'System Prompt', icon: <FileText className="size-3.5" /> },
                { value: 'skills', label: `Skills (${skills.filter((s) => s.enabled).length})`, icon: <Sparkles className="size-3.5" /> },
                { value: 'opencode', label: 'OpenCode', icon: <Terminal className="size-3.5" /> },
                { value: 'roblox', label: 'Roblox & หน้าตา', icon: <Sliders className="size-3.5" /> },
              ]}
            />
          </div>
          <button
            type="button"
            onClick={onClose}
            className="grid size-8 place-items-center rounded-lg text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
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
          {tab === 'providers' && (
            <div className="space-y-5">
              {/* Presets grid (1:1 ryzex-desktop style) */}
              <div>
                <div className="mb-2 text-xs font-semibold text-[var(--muted)]">
                  เลือกเทมเพลตผู้ให้บริการด่วน (หรือกำหนด Custom เอง)
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-5">
                  {PROVIDER_PRESETS.map((preset) => (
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
                  {SKILL_TEMPLATES.map((tpl) => (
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
