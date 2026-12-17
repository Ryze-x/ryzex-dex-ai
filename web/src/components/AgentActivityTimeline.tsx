import * as React from 'react';
import { Check, ChevronDown, ChevronRight, Copy, Minus, X } from 'lucide-react';
import { cn, copyText } from '../framework/primitives';
import type { PlanStep, ToolCallActivity } from '../types/app';

function formatElapsed(ms: number): string {
  const sec = Math.max(0, Math.round(ms / 1000));
  if (sec < 60) return `${sec}s`;
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}m ${s}s`;
}

function formatStepDuration(ms?: number): string {
  if (typeof ms !== 'number' || Number.isNaN(ms)) return '';
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function fallbackLabels(tc: ToolCallActivity): { running: string; done: string } {
  if (tc.running_label || tc.done_label) {
    return {
      running: tc.running_label || `Running ${tc.name}`,
      done: tc.done_label || `Ran ${tc.name}`,
    };
  }
  const args = tc.arguments || {};
  switch (tc.name) {
    case 'get_session_info':
      return { running: 'Checking Roblox session info', done: 'Checked Roblox session info' };
    case 'list_services':
      return { running: 'Listing DataModel services', done: 'Listed DataModel services' };
    case 'search_instances': {
      const q = [args.query, args.class_name, args.service].filter(Boolean).join(' ');
      return {
        running: q ? `Searching ${q}` : 'Searching DataModel instances',
        done: q ? `Searched ${q}` : 'Searched DataModel instances',
      };
    }
    case 'inspect_instance':
      return {
        running: `Inspecting ${String(args.path || 'instance')}`,
        done: `Inspected ${String(args.path || 'instance')}`,
      };
    case 'get_class_stats':
      return { running: 'Analyzing ClassName stats', done: 'Analyzed ClassName stats' };
    case 'find_nearby_instances':
      return { running: 'Finding nearby instances', done: 'Found nearby instances' };
    case 'trigger_rescan':
      return { running: 'Rescanning Roblox DataModel', done: 'Rescanned Roblox DataModel' };
    case 'inspect_live_path': {
      const p = typeof args.path === 'string' && args.path.trim() ? args.path.trim() : 'Workspace';
      return { running: `Inspecting live ${p}`, done: `Inspected live ${p}` };
    }
    case 'inspect_live_player':
      return {
        running: 'Inspecting live player state',
        done: 'Inspected live player state',
      };
    case 'list_live_remotes': {
      const s = typeof args.service === 'string' && args.service.trim() ? args.service.trim() : 'all services';
      return { running: `Listing live remotes (${s})`, done: `Listed live remotes (${s})` };
    }
    case 'inspect_live_env':
      return {
        running: 'Inspecting live camera, input, teams & capabilities',
        done: 'Inspected live camera, input, teams & capabilities',
      };
    case 'run_luau_probe': {
      const r = typeof args.reason === 'string' && args.reason.trim() ? args.reason.trim() : 'live Luau probe';
      return { running: `Running ${r}`, done: `Ran ${r}` };
    }
    case 'list_skills':
      return { running: 'Listing installed skills', done: 'Listed installed skills' };
    case 'use_skill': {
      const s = typeof args.name === 'string' && args.name.trim() ? args.name.trim() : 'skill';
      return { running: `Loading skill: ${s}`, done: `Loaded skill: ${s}` };
    }
    default:
      return { running: `Running ${tc.name}`, done: `Ran ${tc.name}` };
  }
}

interface AgentActivityTimelineProps {
  calls: ToolCallActivity[];
  planSteps?: PlanStep[];
  isLive: boolean;
  defaultExpanded?: boolean;
  startedAtMs?: number;
  totalDurationMs?: number;
  statusLabel?: string;
}

export function AgentActivityTimeline({
  calls,
  planSteps = [],
  isLive,
  defaultExpanded = false,
  startedAtMs,
  totalDurationMs,
  statusLabel,
}: AgentActivityTimelineProps) {
  const [expanded, setExpanded] = React.useState(isLive || defaultExpanded);
  const [stepsExpanded, setStepsExpanded] = React.useState(true);
  const [openStepIds, setOpenStepIds] = React.useState<Record<string, boolean>>({});
  const [runningOpen, setRunningOpen] = React.useState(false);
  const [copiedId, setCopiedId] = React.useState<string | null>(null);
  const [tickMs, setTickMs] = React.useState(() => Date.now());

  React.useEffect(() => {
    if (!isLive) return;
    setExpanded(true);
    const id = window.setInterval(() => setTickMs(Date.now()), 500);
    return () => window.clearInterval(id);
  }, [isLive]);

  const elapsedMs = isLive
    ? startedAtMs
      ? Math.max(0, tickMs - startedAtMs)
      : 0
    : typeof totalDurationMs === 'number'
      ? totalDurationMs
      : calls.reduce((acc, c) => acc + (c.duration_ms || 0), 0);

  const runningTool = calls.find((c) => c.status === 'running');
  const completedTools = calls.filter((c) => c.status !== 'running');
  const activeStepElapsedMs = runningTool?.started_at_ms
    ? Math.max(0, tickMs - runningTool.started_at_ms)
    : elapsedMs;

  const activeHeadline = runningTool
    ? fallbackLabels(runningTool).running
    : statusLabel || 'Working...';

  const hasSteps = calls.length > 0;
  const hasPlan = planSteps.length > 0;
  if (!isLive && !hasSteps && !hasPlan && typeof totalDurationMs !== 'number') {
    return null;
  }

  const toggleStep = (id: string) => {
    setOpenStepIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const handleCopy = (id: string, text: string) => {
    copyText(text).then(() => {
      setCopiedId(id);
      window.setTimeout(() => setCopiedId(null), 1500);
    });
  };

  return (
    <div className="mb-3 select-none text-[12.5px]">
      {/* Top compact header bar matching "Worked for 28s v" */}
      <button
        type="button"
        onClick={() => (hasSteps || isLive) && setExpanded((v) => !v)}
        disabled={!hasSteps && !isLive}
        className={cn(
          'inline-flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors',
          'bg-zinc-900/5 hover:bg-zinc-900/10 dark:bg-white/[0.03] dark:hover:bg-white/[0.055]',
          !hasSteps && !isLive && 'cursor-default hover:bg-zinc-900/5 dark:hover:bg-white/[0.03]'
        )}
      >
        <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-[var(--muted)]">
          <span className={cn(isLive && 'ryzex-shimmer-text')}>
            {isLive ? `Working · ${formatElapsed(elapsedMs)}` : `Worked for ${formatElapsed(elapsedMs)}`}
          </span>
          {(hasSteps || isLive) &&
            (expanded ? (
              <ChevronDown className="size-3.5 shrink-0 text-[var(--faint)]" />
            ) : (
              <ChevronRight className="size-3.5 shrink-0 text-[var(--faint)]" />
            ))}
        </span>

        {hasSteps && (
          <span className="shrink-0 font-mono text-[10.5px] text-[var(--faint)]">
            {calls.length} {calls.length === 1 ? 'step' : 'steps'}
          </span>
        )}
      </button>

      {/* Live / Persisted Visual Plan Checklist Card (Antigravity style) */}
      {hasPlan && (
        <div className="agy-plan-card mt-2 rounded-xl px-3.5 py-3 space-y-2.5">
          {planSteps.map((step, idx) => {
            const isDone = step.status === 'done';
            const isActive = step.status === 'in_progress';
            const isFailed = step.status === 'failed';
            const isSkipped = step.status === 'skipped';

            return (
              <div key={`${idx}_${step.title}`} className="flex items-center gap-2.5 text-[13px]">
                {isDone ? (
                  <span className="grid size-[18px] shrink-0 place-items-center rounded-full border border-emerald-400/50 bg-emerald-500/12 text-emerald-400">
                    <Check className="size-3" strokeWidth={2.5} />
                  </span>
                ) : isActive ? (
                  <span className="agy-step-ring">
                    <span className="size-1.5 rounded-full bg-sky-300 shadow-[0_0_6px_rgba(56,189,248,0.85)]" />
                  </span>
                ) : isFailed ? (
                  <span className="grid size-[18px] shrink-0 place-items-center rounded-full border border-rose-400/50 bg-rose-500/12 text-rose-400">
                    <X className="size-3" strokeWidth={2.5} />
                  </span>
                ) : isSkipped ? (
                  <span className="grid size-[18px] shrink-0 place-items-center rounded-full border border-zinc-500/40 text-zinc-500">
                    <Minus className="size-3" strokeWidth={2.25} />
                  </span>
                ) : (
                  <span className="size-[18px] shrink-0 rounded-full border border-zinc-500/40" />
                )}

                <span
                  className={cn(
                    'min-w-0 flex-1 truncate leading-snug',
                    isActive
                      ? 'font-semibold text-[var(--text)]'
                      : isDone
                        ? 'text-[var(--muted)]'
                        : isFailed
                          ? 'text-rose-300'
                          : isSkipped
                            ? 'text-[var(--faint)] line-through'
                            : 'text-[var(--faint)]'
                  )}
                >
                  {step.title}
                </span>
              </div>
            );
          })}
        </div>
      )}

      {/* Expanded activity body */}
      {expanded && (hasSteps || isLive) && (
        <div className="mt-1.5 space-y-1 pl-2">
          {/* Active/current step row: "Running ...  32s v" */}
          {isLive && (
            <div>
              <div className="flex w-full items-center gap-2 py-0.5 text-left text-[12.5px] text-[var(--text)]/90">
                <button
                  type="button"
                  onClick={() => {
                    if (runningTool && runningTool.arguments && Object.keys(runningTool.arguments).length > 0) {
                      setRunningOpen((v) => !v);
                    } else if (completedTools.length > 0) {
                      setStepsExpanded((v) => !v);
                    }
                  }}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left"
                >
                  <span className="truncate font-medium">{activeHeadline}</span>
                  <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--faint)]">
                    {formatElapsed(activeStepElapsedMs)}
                  </span>
                </button>
                {completedTools.length > 0 && (
                  <button
                    type="button"
                    onClick={() => setStepsExpanded((v) => !v)}
                    title={stepsExpanded ? 'ซ่อนขั้นตอนที่เสร็จแล้ว' : 'แสดงขั้นตอนที่เสร็จแล้ว'}
                    className="grid size-5 shrink-0 place-items-center rounded text-[var(--faint)] hover:bg-white/5 hover:text-[var(--text)]"
                  >
                    {stepsExpanded ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                  </button>
                )}
              </div>
              {runningOpen && runningTool && runningTool.arguments && Object.keys(runningTool.arguments).length > 0 && (
                <div className="my-1 ml-2 space-y-1.5 rounded-lg border border-sky-500/25 bg-[var(--bg)]/80 p-2.5 select-text">
                  <div className="flex items-center justify-between text-[10px] font-semibold uppercase tracking-wide text-sky-300/90">
                    <span>Running Arguments</span>
                    <span className="font-mono normal-case text-[var(--faint)]">{runningTool.name}</span>
                  </div>
                  <pre className="max-h-40 overflow-auto rounded-md border border-[var(--line)] bg-[#0b0c0f]/75 p-2 font-mono text-[10.5px] text-sky-300/90 whitespace-pre-wrap break-all">
                    {JSON.stringify(runningTool.arguments, null, 2)}
                  </pre>
                </div>
              )}
            </div>
          )}

          {/* Indented steps list: "Ran ... >" */}
          {(!isLive || stepsExpanded) && completedTools.length > 0 && (
            <div className={cn('space-y-0.5', isLive ? 'pl-3' : 'pl-1')}>
              {completedTools.map((tc, tcIdx) => {
                const stepKey = `${tc.id || tc.name}_${tcIdx}`;
                const labels = fallbackLabels(tc);
                const isOk = tc.status === 'done' || (tc.status === undefined && tc.ok !== false);
                const hasArgs = Boolean(tc.arguments && Object.keys(tc.arguments).length > 0);
                const hasDetails = hasArgs || Boolean(tc.output_preview) || Boolean(tc.summary);
                const isOpen = Boolean(openStepIds[stepKey]);
                const dur = formatStepDuration(tc.duration_ms);

                return (
                  <div key={stepKey}>
                    <button
                      type="button"
                      disabled={!hasDetails}
                      onClick={() => hasDetails && toggleStep(stepKey)}
                      className={cn(
                        'group flex w-full items-center justify-between gap-2 rounded-md px-1.5 py-1 text-left transition-colors',
                        hasDetails && 'hover:bg-zinc-900/5 dark:hover:bg-white/[0.04]'
                      )}
                    >
                      <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] text-[var(--muted)] group-hover:text-[var(--text)]">
                        {!isOk && (
                          <span
                            title="Tool error"
                            className="size-1.5 shrink-0 rounded-full bg-rose-400"
                          />
                        )}
                        <span className="truncate">{labels.done}</span>
                        {hasDetails &&
                          (isOpen ? (
                            <ChevronDown className="size-3 shrink-0 text-[var(--faint)]" />
                          ) : (
                            <ChevronRight className="size-3 shrink-0 text-[var(--faint)]" />
                          ))}
                      </span>
                      {dur && (
                        <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--faint)]">
                          {dur}
                        </span>
                      )}
                    </button>

                    {/* Expandable inspection drawer for this step */}
                    {isOpen && hasDetails && (
                      <div className="my-1 ml-2 space-y-2 rounded-lg border border-[var(--line)] bg-[var(--bg)]/80 p-2.5 select-text">
                        {tc.summary && (
                          <div className="flex items-center justify-between gap-2 text-[11px]">
                            <span className={cn(isOk ? 'text-emerald-400/90' : 'text-rose-400')}>
                              {tc.summary}
                            </span>
                            <span className="font-mono text-[10px] text-[var(--faint)]">
                              {tc.name}
                            </span>
                          </div>
                        )}
                        {hasArgs && (
                          <div>
                            <div className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-[var(--faint)]">
                              Arguments
                            </div>
                            <pre className="max-h-32 overflow-auto rounded-md border border-[var(--line)] bg-[#0b0c0f]/75 p-2 font-mono text-[10.5px] text-sky-300/90 whitespace-pre-wrap break-all">
                              {JSON.stringify(tc.arguments, null, 2)}
                            </pre>
                          </div>
                        )}
                        {tc.output_preview && (
                          <div>
                            <div className="mb-1 flex items-center justify-between">
                              <span className="text-[10px] font-semibold uppercase tracking-wide text-[var(--faint)]">
                                Output
                              </span>
                              <button
                                type="button"
                                onClick={() => handleCopy(stepKey, tc.output_preview || '')}
                                className="inline-flex items-center gap-1 text-[10px] text-[var(--muted)] hover:text-[var(--text)]"
                              >
                                {copiedId === stepKey ? (
                                  <>
                                    <Check className="size-3 text-emerald-400" />
                                    <span className="text-emerald-400">Copied</span>
                                  </>
                                ) : (
                                  <>
                                    <Copy className="size-3" />
                                    <span>Copy</span>
                                  </>
                                )}
                              </button>
                            </div>
                            <pre className="max-h-56 overflow-auto rounded-md border border-[var(--line)] bg-[#0b0c0f]/75 p-2 font-mono text-[10.5px] text-emerald-300/90 whitespace-pre-wrap break-all">
                              {tc.output_preview}
                            </pre>
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}

          {/* Subtle bottom "Working" shimmer line while still active */}
          {isLive && (
            <div className="pl-3 pt-1">
              <span className="ryzex-shimmer-text text-[12px] font-medium">Working</span>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
