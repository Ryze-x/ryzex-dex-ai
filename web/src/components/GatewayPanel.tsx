import * as React from 'react';
import {
  Activity,
  Copy,
  KeyRound,
  Layers,
  Link2,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Trash2,
} from 'lucide-react';
import { Button, SegmentedControl, cn, copyText } from '../framework/primitives';
import { apiFetch } from '../lib/api';
import type {
  AppSettings,
  CliAgentStatus,
  ComboEntry,
  ComboRecord,
  ConnectedToolView,
  GatewayApiKeyPublic,
  GatewayStatsSummary,
  ProviderConfig,
  RequestLogRecord,
} from '../types/app';

export function GatewayPanel({
  serverPort,
  settings,
  providers,
  cliAgents,
  combos,
  gatewayKeys,
  stats,
  tools,
  onCombosChanged,
  onKeysChanged,
  onStatsChanged,
  onToolsChanged,
  onSettingsSaved,
  onNotice,
}: {
  serverPort: number;
  settings: AppSettings;
  providers: ProviderConfig[];
  cliAgents: CliAgentStatus[];
  combos: ComboRecord[];
  gatewayKeys: GatewayApiKeyPublic[];
  stats: GatewayStatsSummary | null;
  tools: ConnectedToolView[];
  onCombosChanged: (list: ComboRecord[]) => void;
  onKeysChanged: (list: GatewayApiKeyPublic[]) => void;
  onStatsChanged: (st: GatewayStatsSummary) => void;
  onToolsChanged: (list: ConnectedToolView[]) => void;
  onSettingsSaved: (s: AppSettings) => void;
  onNotice: (msg: string) => void;
}) {
  const [busy, setBusy] = React.useState<string | null>(null);
  const [logs, setLogs] = React.useState<RequestLogRecord[]>([]);
  const [keyName, setKeyName] = React.useState('');
  const [comboName, setComboName] = React.useState('');
  const [comboStrategy, setComboStrategy] = React.useState<'fallback' | 'round_robin'>('fallback');
  const [entries, setEntries] = React.useState<ComboEntry[]>([]);
  const [pickProv, setPickProv] = React.useState(providers[0]?.id || cliAgents.find((a) => a.available)?.id || 'opencode');
  const [pickModel, setPickModel] = React.useState(providers[0]?.default_model || '');
  const [gw20128Url, setGw20128Url] = React.useState<string | null>(null);

  const refreshAll = React.useCallback(async () => {
    setBusy('refresh');
    try {
      const [sRes, lRes, tRes, kRes, cRes] = await Promise.all([
        apiFetch<{ stats: GatewayStatsSummary }>('/api/gateway/stats'),
        apiFetch<{ logs: RequestLogRecord[] }>('/api/gateway/logs'),
        apiFetch<{ tools: ConnectedToolView[] }>('/api/gateway/tools'),
        apiFetch<{ keys: GatewayApiKeyPublic[] }>('/api/gateway/keys'),
        apiFetch<{ combos: ComboRecord[] }>('/api/combos'),
      ]);
      onStatsChanged(sRes.stats);
      setLogs(lRes.logs || []);
      onToolsChanged(tRes.tools || []);
      onKeysChanged(kRes.keys || []);
      onCombosChanged(cRes.combos || []);
    } catch (e) {
      onNotice(`โหลดข้อมูล Gateway ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  }, [onCombosChanged, onKeysChanged, onNotice, onStatsChanged, onToolsChanged]);

  React.useEffect(() => {
    void apiFetch<{ logs: RequestLogRecord[] }>('/api/gateway/logs')
      .then((r) => setLogs(r.logs || []))
      .catch(() => {});
  }, []);

  const saveSetting = async (patch: Partial<AppSettings>) => {
    const next = { ...settings, ...patch };
    const res = await apiFetch<{ settings: AppSettings }>('/api/settings', { method: 'PATCH', body: JSON.stringify(next) });
    onSettingsSaved(res.settings);
  };

  const createKey = async () => {
    setBusy('new_key');
    try {
      const res = await apiFetch<{ raw_key: string; keys: GatewayApiKeyPublic[] }>('/api/gateway/keys', {
        method: 'POST',
        body: JSON.stringify({ name: keyName.trim() || 'CLI Key', rtk_enabled: true }),
      });
      onKeysChanged(res.keys || []);
      setKeyName('');
      await copyText(res.raw_key);
      onNotice(`สร้าง API Key ${res.raw_key.slice(0, 10)}... และคัดลอกเข้าคลิปบอร์ดแล้ว`);
    } catch (e) {
      onNotice(`สร้างคีย์ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const copyKey = async (id?: string) => {
    try {
      const res = await apiFetch<{ raw_key: string }>('/api/gateway/keys/reveal', {
        method: 'POST',
        body: JSON.stringify({ id }),
      });
      await copyText(res.raw_key);
      onNotice('คัดลอก Gateway API Key แล้ว');
    } catch (e) {
      onNotice(`คัดลอกไม่สำเร็จ: ${String(e)}`);
    }
  };

  const addComboStep = () => {
    if (!pickProv.trim() || !pickModel.trim()) return;
    setEntries((prev) => [...prev, { provider_id: pickProv.trim(), model: pickModel.trim(), enabled: true }]);
  };

  const saveCombo = async () => {
    if (!comboName.trim() || entries.length === 0) {
      onNotice('กรอกชื่อ Combo และเพิ่มโมเดลอย่างน้อย 1 ตัว');
      return;
    }
    setBusy('save_combo');
    try {
      const res = await apiFetch<{ combos: ComboRecord[] }>('/api/combos', {
        method: 'POST',
        body: JSON.stringify({ name: comboName.trim(), strategy: comboStrategy, entries, enabled: true }),
      });
      onCombosChanged(res.combos || []);
      setComboName('');
      setEntries([]);
      onNotice('สร้าง Combo Fallback สำเร็จ (เรียกใช้ผ่าน combo/' + comboName.trim() + ')');
    } catch (e) {
      onNotice(`บันทึก Combo ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const providerChoices = [
    ...providers.map((p) => ({ id: p.id, label: p.name, def: p.default_model || p.models[0] || '' })),
    ...cliAgents.filter((a) => a.available).map((a) => ({ id: a.id, label: a.name, def: a.default_model })),
    { id: 'opencode', label: 'OpenCode CLI', def: 'opencode/big-pickle' },
  ];

  const primaryUrl = `http://127.0.0.1:${serverPort}/v1`;

  return (
    <div className="space-y-4 text-xs">
      {/* Header + Stats */}
      <div className="rounded-2xl border border-emerald-500/30 bg-emerald-500/[0.04] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-2 font-semibold text-[var(--text)]">
              <Activity className="size-4 text-emerald-400" />
              <span>Ryzex Native AI Gateway (1:1 9Router in Rust)</span>
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-2 font-mono text-[11px] text-[var(--muted)]">
              <span>Endpoint: {primaryUrl}</span>
              <button type="button" onClick={() => void copyText(primaryUrl).then(() => onNotice('คัดลอก Endpoint แล้ว'))} className="text-sky-400 hover:underline">คัดลอก</button>
              {gw20128Url && <span className="text-emerald-300">· Dedicated: {gw20128Url}</span>}
            </div>
          </div>
          <div className="flex items-center gap-1.5">
            <Button size="sm" variant="secondary" disabled={busy !== null} onClick={() => {
              setBusy('gw_start');
              void apiFetch<{ base_url: string }>('/api/gateway/start', { method: 'POST', body: JSON.stringify({ port: settings.gateway_port || 20130 }) })
                .then((r) => { setGw20128Url(r.base_url); onNotice(`เปิดพอร์ต ${r.base_url} แล้ว`); })
                .catch((e) => onNotice(String(e)))
                .finally(() => setBusy(null));
            }}>
              <Play className="size-3.5" /><span>เปิดพอร์ต :{settings.gateway_port || 20130}</span>
            </Button>
            <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => void refreshAll()}>
              <RefreshCw className={cn('size-3.5', busy === 'refresh' && 'animate-spin')} />
            </Button>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
          <StatBox label="คำขอทั้งหมด" value={String(stats?.total_requests ?? 0)} sub={`${stats?.success_requests ?? 0} สำเร็จ · ${stats?.error_requests ?? 0} พลาด`} />
          <StatBox label="Tokens รวม" value={((stats?.total_input_tokens ?? 0) + (stats?.total_output_tokens ?? 0)).toLocaleString()} sub={`เฉลี่ย ${stats?.avg_latency_ms ?? 0} ms`} />
          <StatBox label="RTK ประหยัด Token" value={(stats?.total_saved_tokens ?? 0).toLocaleString()} sub={settings.rtk_enabled !== false ? 'RTK เปิดอยู่' : 'RTK ปิดอยู่'} highlight />
          <StatBox label="Combos ที่ใช้งาน" value={String(combos.filter((c) => c.enabled).length)} sub={`${gatewayKeys.length} API Keys`} />
        </div>

        <div className="flex flex-wrap gap-4 border-t border-[var(--line)] pt-2.5 text-[11px] text-[var(--muted)]">
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input type="checkbox" checked={settings.rtk_enabled !== false} onChange={(e) => void saveSetting({ rtk_enabled: e.target.checked })} />
            <span>เปิด RTK Token Saver (บีบอัด tool outputs ลด token 20–40%)</span>
          </label>
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input type="checkbox" checked={Boolean(settings.gateway_auto_start)} onChange={(e) => void saveSetting({ gateway_auto_start: e.target.checked })} />
            <span>เปิดพอร์ต :{settings.gateway_port || 20130} อัตโนมัติตอนเปิดโปรแกรม</span>
          </label>
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input type="checkbox" checked={Boolean(settings.gateway_require_auth)} onChange={(e) => void saveSetting({ gateway_require_auth: e.target.checked })} />
            <span>บังคับตรวจสอบ rzx_... Key ทุกคำขอ</span>
          </label>
        </div>
      </div>

      {/* Combo Fallback Builder */}
      <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 font-semibold text-[var(--text)]">
            <Layers className="size-4 text-sky-400" />
            <span>Combo Routing &amp; Auto-Fallback (ตั้งชื่อเรียกหลายค่ายต่อกัน)</span>
          </div>
          <SegmentedControl
            ariaLabel="Combo strategy"
            value={comboStrategy}
            onChange={setComboStrategy}
            options={[{ value: 'fallback', label: 'เรียงลำดับ Fallback' }, { value: 'round_robin', label: 'สลับกระจายโหลด' }]}
          />
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
          <input value={comboName} onChange={(e) => setComboName(e.target.value)} placeholder="ชื่อ Combo เช่น coding-free" className="h-8.5 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2.5 text-xs" />
          <select value={pickProv} onChange={(e) => { setPickProv(e.target.value); const found = providerChoices.find((c) => c.id === e.target.value); if (found?.def) setPickModel(found.def); }} className="h-8.5 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2 text-xs">
            {providerChoices.map((c) => <option key={c.id} value={c.id}>{c.label}</option>)}
          </select>
          <input value={pickModel} onChange={(e) => setPickModel(e.target.value)} placeholder="ชื่อโมเดล" className="h-8.5 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2.5 font-mono text-xs" />
          <div className="flex gap-1.5">
            <Button size="sm" variant="secondary" onClick={addComboStep} className="flex-1"><Plus className="size-3.5" /><span>เพิ่มสเต็ป</span></Button>
            <Button size="sm" variant="primary" disabled={busy !== null} onClick={() => void saveCombo()}>บันทึก</Button>
          </div>
        </div>

        {entries.length > 0 && (
          <div className="flex flex-wrap gap-1.5 rounded-lg border border-[var(--line)] bg-[var(--bg)] p-2">
            {entries.map((e, i) => (
              <span key={i} className="inline-flex items-center gap-1 rounded bg-sky-500/15 px-2 py-0.5 font-mono text-[11px] text-sky-200">
                #{i + 1} {e.provider_id}/{e.model}
                <button type="button" onClick={() => setEntries((prev) => prev.filter((_, idx) => idx !== i))} className="text-rose-300">×</button>
              </span>
            ))}
          </div>
        )}

        {combos.length > 0 && (
          <div className="space-y-1.5">
            {combos.map((c) => (
              <div key={c.id} className="flex items-center justify-between gap-2 rounded-xl border border-[var(--line)] bg-[var(--bg)] px-3 py-2">
                <div className="min-w-0">
                  <span className="font-mono font-semibold text-sky-300">combo/{c.name}</span>
                  <span className="ml-2 text-[10.5px] text-[var(--faint)]">[{c.strategy}]</span>
                  <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                    {c.entries.map((e) => `${e.provider_id}/${e.model}`).join(' → ')}
                  </div>
                </div>
                <Button size="sm" variant="danger" onClick={() => void apiFetch<{ combos: ComboRecord[] }>(`/api/combos/${c.id}`, { method: 'DELETE' }).then((r) => onCombosChanged(r.combos || []))}>
                  <Trash2 className="size-3.5" />
                </Button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* External CLI 1-Click Connect & Gateway API Keys */}
      <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
        <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-3.5 space-y-2.5">
          <div className="flex items-center gap-1.5 font-semibold text-[var(--text)]"><Link2 className="size-4 text-violet-400" /><span>เชื่อม CLI ภายนอก 1-Click (เหมือน 9router connect)</span></div>
          <div className="space-y-1.5">
            {tools.map((t) => (
              <div key={t.tool} className="flex items-center justify-between gap-2 rounded-lg border border-[var(--line)] bg-[var(--bg)] px-2.5 py-2">
                <div className="min-w-0">
                  <div className="font-medium text-[var(--text)]">{t.label} {t.configured && <span className="ml-1 text-[10px] text-emerald-400">● เชื่อมแล้ว</span>}</div>
                  <div className="truncate font-mono text-[10px] text-[var(--faint)]">{t.configured ? `${t.base_url} (${t.masked_key})` : t.config_path}</div>
                </div>
                <div className="flex shrink-0 gap-1">
                  <Button size="sm" variant="secondary" disabled={busy !== null} onClick={() => {
                    setBusy(`conn_${t.tool}`);
                    void apiFetch<{ tools: ConnectedToolView[] }>('/api/gateway/tools/connect', {
                      method: 'POST',
                      body: JSON.stringify({ tool: t.tool, port: gw20128Url ? (settings.gateway_port || 20130) : serverPort, model: combos[0] ? `combo/${combos[0].name}` : undefined }),
                    }).then((r) => { onToolsChanged(r.tools || []); onNotice(`เชื่อม ${t.label} เข้ากับ Ryzex Gateway แล้ว (สำรองไฟล์เดิมแล้ว)`); })
                      .catch((e) => onNotice(String(e)))
                      .finally(() => setBusy(null));
                  }}>เชื่อม</Button>
                  {t.configured && (
                    <Button size="sm" variant="ghost" title="คืนค่าเดิม (*.bak-ryzex)" onClick={() => void apiFetch<{ tools: ConnectedToolView[] }>('/api/gateway/tools/reset', { method: 'POST', body: JSON.stringify({ tool: t.tool }) }).then((r) => { onToolsChanged(r.tools || []); onNotice(`คืนค่าเดิมให้ ${t.label} แล้ว`); })}>
                      <RotateCcw className="size-3.5" />
                    </Button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-3.5 space-y-2.5">
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text)]"><KeyRound className="size-4 text-amber-400" /><span>Gateway API Keys (rzx_...)</span></span>
            <div className="flex gap-1">
              <input value={keyName} onChange={(e) => setKeyName(e.target.value)} placeholder="ชื่อคีย์" className="h-7 w-24 rounded-md border border-[var(--line-strong)] bg-[var(--bg)] px-2 text-[11px]" />
              <Button size="sm" variant="primary" disabled={busy !== null} onClick={() => void createKey()} className="h-7 px-2 text-[11px]">+ สร้าง</Button>
            </div>
          </div>
          <div className="max-h-40 space-y-1.5 overflow-y-auto">
            {gatewayKeys.map((k) => (
              <div key={k.id} className="flex items-center justify-between gap-2 rounded-lg border border-[var(--line)] bg-[var(--bg)] px-2.5 py-1.5">
                <div className="min-w-0">
                  <div className="font-medium text-[var(--text)]">{k.name} <span className="font-mono text-[10px] text-[var(--faint)]">{k.key_prefix}</span></div>
                  <div className="font-mono text-[10px] text-[var(--muted)]">{k.total_requests} req · {k.total_tokens.toLocaleString()} tok · ประหยัด {k.saved_tokens.toLocaleString()}</div>
                </div>
                <div className="flex shrink-0 gap-1">
                  <Button size="sm" variant="ghost" onClick={() => void copyKey(k.id)} title="คัดลอก Key"><Copy className="size-3" /></Button>
                  <Button size="sm" variant="danger" onClick={() => void apiFetch<{ keys: GatewayApiKeyPublic[] }>(`/api/gateway/keys/${k.id}`, { method: 'DELETE' }).then((r) => onKeysChanged(r.keys || []))}><Trash2 className="size-3" /></Button>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Recent Request Logs */}
      {logs.length > 0 && (
        <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-3.5 space-y-2">
          <div className="font-semibold text-[var(--text)]">ประวัติคำขอล่าสุดผ่าน Gateway ({logs.length})</div>
          <div className="max-h-40 overflow-auto rounded-lg border border-[var(--line)] bg-[var(--bg)]">
            <table className="w-full text-left font-mono text-[10.5px]">
              <thead className="border-b border-[var(--line)] text-[var(--faint)]">
                <tr><th className="px-2 py-1">Status</th><th className="px-2 py-1">Route</th><th className="px-2 py-1">Tokens</th><th className="px-2 py-1">RTK Saved</th><th className="px-2 py-1">Latency</th></tr>
              </thead>
              <tbody className="divide-y divide-[var(--line)]">
                {logs.slice(0, 20).map((l) => (
                  <tr key={l.id}>
                    <td className={cn('px-2 py-1', l.status_code < 400 ? 'text-emerald-400' : 'text-rose-400')}>{l.status_code} {l.api_format}</td>
                    <td className="px-2 py-1 truncate max-w-[200px]">{l.combo_name ? `combo/${l.combo_name} → ` : ''}{l.provider_id}/{l.model}</td>
                    <td className="px-2 py-1">{l.input_tokens + l.output_tokens}</td>
                    <td className="px-2 py-1 text-emerald-300">{l.saved_tokens}</td>
                    <td className="px-2 py-1">{l.latency_ms}ms</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}

function StatBox({ label, value, sub, highlight }: { label: string; value: string; sub: string; highlight?: boolean }) {
  return (
    <div className="rounded-xl border border-[var(--line)] bg-[var(--bg)]/80 px-3 py-2">
      <div className="text-[10.5px] text-[var(--faint)]">{label}</div>
      <div className={cn('mt-0.5 font-mono text-sm font-bold tabular-nums', highlight ? 'text-emerald-300' : 'text-[var(--text)]')}>{value}</div>
      <div className="text-[10px] text-[var(--muted)]">{sub}</div>
    </div>
  );
}
