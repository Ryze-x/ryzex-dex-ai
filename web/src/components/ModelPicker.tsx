import * as React from 'react';
import { ChevronDown, Cpu, Layers, Plus, Search, Terminal } from 'lucide-react';
import { cn } from '../framework/primitives';
import type { CliAgentStatus, ComboRecord, OpenCodeStatus, ProviderConfig } from '../types/app';

interface ModelPickerProps {
  providerId: string;
  model: string;
  providers: ProviderConfig[];
  opencode: OpenCodeStatus;
  cliAgents?: CliAgentStatus[];
  combos?: ComboRecord[];
  onSelect: (providerId: string, model: string) => void;
  onOpenSettings: (tab: 'providers' | 'login' | 'gateway' | 'opencode') => void;
}

export function ModelPicker({
  providerId,
  model,
  providers,
  opencode,
  cliAgents = [],
  combos = [],
  onSelect,
  onOpenSettings,
}: ModelPickerProps) {
  const [open, setOpen] = React.useState(false);
  const [query, setQuery] = React.useState('');
  const ref = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener('mousedown', onDoc);
    return () => window.removeEventListener('mousedown', onDoc);
  }, [open]);

  const activeProviderName = React.useMemo(() => {
    if (providerId === 'combo') return 'Combo Fallback';
    if (providerId === 'opencode') return 'OpenCode';
    const cli = cliAgents.find((a) => a.id === providerId);
    if (cli) return cli.name;
    return providers.find((p) => p.id === providerId)?.name || providerId;
  }, [providerId, providers, cliAgents]);

  const shortModel = model ? model.split('/').pop() || model : 'เลือกโมเดล';
  const q = query.trim().toLowerCase();

  const ocModels = React.useMemo(() => {
    if (!q) return opencode.models;
    return opencode.models.filter((m) => m.toLowerCase().includes(q));
  }, [opencode.models, q]);

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="inline-flex h-9 max-w-[280px] items-center gap-2 rounded-full border border-[var(--line-strong)] bg-[var(--panel)] px-3.5 text-xs transition-colors hover:bg-[var(--panel-subtle)]"
      >
        {providerId === 'combo' ? (
          <Layers className="size-3.5 shrink-0 text-amber-400" strokeWidth={2} />
        ) : providerId === 'opencode' || providerId.startsWith('cli_') ? (
          <Terminal className="size-3.5 shrink-0 text-emerald-400" strokeWidth={2} />
        ) : (
          <Cpu className="size-3.5 shrink-0 text-sky-400" strokeWidth={2} />
        )}
        <span className="truncate font-semibold text-[var(--text)]">{shortModel}</span>
        <span className="hidden truncate text-[11px] text-[var(--faint)] sm:inline">
          {activeProviderName}
        </span>
        <ChevronDown className="size-3.5 shrink-0 text-[var(--muted)]" />
      </button>

      {open && (
        <div className="absolute right-0 top-11 z-40 w-80 overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] shadow-2xl">
          <div className="border-b border-[var(--line)] p-2.5">
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--faint)]" />
              <input
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="ค้นหาโมเดลหรือผู้ให้บริการ..."
                className="h-8 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] pl-8 pr-2.5 text-xs text-[var(--text)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
          </div>

          <div className="max-h-80 overflow-y-auto p-2 space-y-3">
            {/* Combos Group */}
            {combos.filter((c) => c.enabled && (!q || c.name.toLowerCase().includes(q))).length > 0 && (
              <div>
                <div className="flex items-center justify-between px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-amber-400">
                  <span>Combo Auto-Fallback</span>
                  <button type="button" onClick={() => { setOpen(false); onOpenSettings('gateway'); }} className="text-[10.5px] normal-case text-[var(--muted)] hover:text-[var(--text)]">จัดการ</button>
                </div>
                <div className="space-y-0.5">
                  {combos.filter((c) => c.enabled && (!q || c.name.toLowerCase().includes(q))).map((c) => {
                    const targetModel = `combo/${c.name}`;
                    const selected = providerId === 'combo' && model === targetModel;
                    return (
                      <button
                        key={c.id}
                        type="button"
                        onClick={() => { onSelect('combo', targetModel); setOpen(false); }}
                        className={cn(
                          'flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left font-mono text-[11.5px] transition-colors',
                          selected ? 'bg-amber-500/15 text-amber-300' : 'text-[var(--text)] hover:bg-[var(--panel-subtle)]'
                        )}
                      >
                        <span className="truncate">{targetModel}</span>
                        <span className="text-[10px] text-[var(--faint)]">{c.entries.length} steps</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            {/* OpenCode Group */}
            <div>
              <div className="flex items-center justify-between px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-emerald-400">
                <span>OpenCode ({opencode.available ? `v${opencode.version || 'CLI'}` : 'offline'})</span>
                <button
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    onOpenSettings('opencode');
                  }}
                  className="text-[10.5px] normal-case text-[var(--muted)] hover:text-[var(--text)]"
                >
                  ตั้งค่า
                </button>
              </div>
              {ocModels.length > 0 ? (
                <div className="space-y-0.5">
                  {ocModels.slice(0, 40).map((m) => {
                    const selected = providerId === 'opencode' && model === m;
                    return (
                      <button
                        key={m}
                        type="button"
                        onClick={() => {
                          onSelect('opencode', m);
                          setOpen(false);
                        }}
                        className={cn(
                          'flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left font-mono text-[11.5px] transition-colors',
                          selected
                            ? 'bg-emerald-500/15 text-emerald-300'
                            : 'text-[var(--text)] hover:bg-[var(--panel-subtle)]'
                        )}
                      >
                        <span className="truncate">{m}</span>
                      </button>
                    );
                  })}
                </div>
              ) : (
                <div className="px-2.5 py-1.5 text-[11px] text-[var(--faint)]">
                  {opencode.available ? 'ไม่พบโมเดลที่ตรงกับคำค้น' : 'ยังไม่ได้ตั้งค่า OpenCode'}
                </div>
              )}
            </div>

            {/* Official Subscription CLI Agents (Claude / Codex / Gemini) */}
            {cliAgents.filter((a) => a.available).map((agent) => {
              const filtered = q
                ? agent.models.filter(
                    (m) =>
                      m.toLowerCase().includes(q) ||
                      agent.name.toLowerCase().includes(q) ||
                      agent.vendor.toLowerCase().includes(q)
                  )
                : agent.models;
              if (q && filtered.length === 0) return null;
              return (
                <div key={agent.id} className="border-t border-[var(--line)] pt-2">
                  <div className="flex items-center justify-between px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-violet-400">
                    <span>{agent.name}</span>
                    {agent.mcp_supported && (
                      <span className="rounded bg-violet-500/15 px-1.5 py-0.5 text-[9.5px] normal-case text-violet-300">
                        DEX MCP
                      </span>
                    )}
                  </div>
                  <div className="space-y-0.5">
                    {filtered.map((m) => {
                      const selected = providerId === agent.id && model === m;
                      return (
                        <button
                          key={`${agent.id}:${m}`}
                          type="button"
                          onClick={() => {
                            onSelect(agent.id, m);
                            setOpen(false);
                          }}
                          className={cn(
                            'flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left font-mono text-[11.5px] transition-colors',
                            selected
                              ? 'bg-violet-500/15 text-violet-200'
                              : 'text-[var(--text)] hover:bg-[var(--panel-subtle)]'
                          )}
                        >
                          <span className="truncate">{m}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}

            {/* Custom AI Providers (9Router Auto first) */}
            {[...providers]
              .sort((a, b) => (a.id === 'router9' ? -1 : b.id === 'router9' ? 1 : 0))
              .map((prov) => {
              const allModels = prov.models.length > 0
                ? prov.models
                : prov.default_model
                ? [prov.default_model]
                : [];
              const filtered = q
                ? allModels.filter(
                    (m) =>
                      m.toLowerCase().includes(q) || prov.name.toLowerCase().includes(q)
                  )
                : allModels;
              if (q && filtered.length === 0) return null;

              return (
                <div key={prov.id} className="border-t border-[var(--line)] pt-2">
                  <div className="px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-sky-400">
                    {prov.name}
                  </div>
                  <div className="space-y-0.5">
                    {filtered.map((m) => {
                      const selected = providerId === prov.id && model === m;
                      return (
                        <button
                          key={`${prov.id}:${m}`}
                          type="button"
                          onClick={() => {
                            onSelect(prov.id, m);
                            setOpen(false);
                          }}
                          className={cn(
                            'flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left font-mono text-[11.5px] transition-colors',
                            selected
                              ? 'bg-sky-500/15 text-sky-300'
                              : 'text-[var(--text)] hover:bg-[var(--panel-subtle)]'
                          )}
                        >
                          <span className="truncate">{m}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>

          <div className="flex items-center gap-1.5 border-t border-[var(--line)] p-2">
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenSettings('login');
              }}
              className="flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-violet-500/35 bg-violet-500/10 py-1.5 text-xs font-medium text-violet-300 transition-colors hover:bg-violet-500/20"
            >
              <span>ล็อกอิน AI (9Router Auto)</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenSettings('providers');
              }}
              className="flex items-center justify-center gap-1 rounded-lg border border-dashed border-[var(--line-strong)] px-2.5 py-1.5 text-xs font-medium text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
            >
              <Plus className="size-3.5" />
              <span>API Key</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
