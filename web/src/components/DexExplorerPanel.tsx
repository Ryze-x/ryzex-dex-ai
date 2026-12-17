import * as React from 'react';
import {
  Box,
  Camera,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode2,
  Folder,
  Globe,
  Layers,
  Network,
  RefreshCw,
  Search,
  Sparkles,
  Volume2,
} from 'lucide-react';
import { Button, cn, copyText } from '../framework/primitives';
import { formatClockTime } from '../lib/api';
import type { ChatSummary, DexNode, SnapshotData } from '../types/app';

interface DexExplorerPanelProps {
  chat: ChatSummary;
  snapshot?: SnapshotData | null;
  width: number;
  scanning: boolean;
  onScan: () => void;
  onAskAiAboutNode: (node: DexNode) => void;
}

function getClassIcon(className: string) {
  const c = className.toLowerCase();
  if (c === 'service') return <Folder className="size-3.5 text-zinc-400" strokeWidth={1.75} />;
  if (c === 'folder') return <Folder className="size-3.5 text-amber-400/90" strokeWidth={1.75} />;
  if (c === 'camera') return <Camera className="size-3.5 text-sky-400" strokeWidth={1.75} />;
  if (c === 'terrain') return <Globe className="size-3.5 text-emerald-400" strokeWidth={1.75} />;
  if (c === 'model') return <Box className="size-3.5 text-indigo-400" strokeWidth={1.75} />;
  if (c.includes('script')) return <FileCode2 className="size-3.5 text-sky-300" strokeWidth={1.75} />;
  if (c.includes('sound')) return <Volume2 className="size-3.5 text-purple-400" strokeWidth={1.75} />;
  if (c.includes('gui') || c.includes('frame'))
    return <Layers className="size-3.5 text-pink-400" strokeWidth={1.75} />;
  return <Box className="size-3.5 text-zinc-400" strokeWidth={1.75} />;
}

function collectClassNames(snapshot?: SnapshotData | null): string[] {
  const set = new Set<string>();
  const walk = (n: DexNode) => {
    if (n.className) set.add(n.className);
    n.children?.forEach(walk);
  };
  snapshot?.services?.forEach((s) => {
    set.add('Service');
    s.children?.forEach(walk);
  });
  return Array.from(set).sort();
}

function filterTree(
  node: DexNode,
  query: string,
  clsFilter: string
): DexNode | null {
  const q = query.trim().toLowerCase();
  const selfMatch =
    (!q ||
      node.name.toLowerCase().includes(q) ||
      node.className.toLowerCase().includes(q) ||
      node.path.toLowerCase().includes(q)) &&
    (!clsFilter || node.className === clsFilter);

  const filteredChildren = (node.children || [])
    .map((child) => filterTree(child, query, clsFilter))
    .filter((c): c is DexNode => c !== null);

  if (selfMatch || filteredChildren.length > 0) {
    return {
      ...node,
      children: filteredChildren,
    };
  }
  return null;
}

export function DexExplorerPanel({
  chat,
  snapshot,
  width,
  scanning,
  onScan,
  onAskAiAboutNode,
}: DexExplorerPanelProps) {
  const [search, setSearch] = React.useState('');
  const [classFilter, setClassFilter] = React.useState('');
  const [expanded, setExpanded] = React.useState<Set<string>>(() => new Set(['0:Workspace']));
  const [selected, setSelected] = React.useState<{ key: string; node: DexNode } | null>(null);
  const [copiedPath, setCopiedPath] = React.useState(false);

  React.useEffect(() => {
    setSelected(null);
  }, [chat.id]);

  const classNames = React.useMemo(() => collectClassNames(snapshot), [snapshot]);

  const serviceNodes: DexNode[] = React.useMemo(() => {
    if (!snapshot?.services) return [];
    const mapped: DexNode[] = snapshot.services.map((s) => ({
      name: s.name,
      className: 'Service',
      path: s.path,
      accessible: s.accessible,
      childCount: s.children?.length ?? 0,
      truncated: s.truncated,
      error: s.error,
      properties: {
        Name: s.name,
        ClassName: 'Service',
        Accessible: s.accessible,
        Children: s.children?.length ?? 0,
      },
      children: s.children || [],
    }));
    if (!search.trim() && !classFilter) return mapped;
    return mapped
      .map((s) => filterTree(s, search, classFilter))
      .filter((s): s is DexNode => s !== null);
  }, [snapshot, search, classFilter]);

  const toggleExpand = (path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const forceOpen = Boolean(search.trim() || classFilter);

  const renderNode = (node: DexNode, depth: number, nodeKey: string): React.ReactNode => {
    const hasKids = (node.children?.length ?? 0) > 0;
    const isOpen = forceOpen || expanded.has(nodeKey);
    const isSelected = selected?.key === nodeKey;

    return (
      <div key={nodeKey}>
        <div
          onClick={() => {
            setSelected({ key: nodeKey, node });
            if (hasKids) toggleExpand(nodeKey);
          }}
          style={{ paddingLeft: `${depth * 14 + 8}px` }}
          className={cn(
            'group flex cursor-pointer items-center justify-between gap-2 rounded-lg py-1.5 pr-2.5 text-xs transition-colors',
            isSelected
              ? 'bg-[var(--accent)]/15 text-[var(--text)]'
              : 'text-[var(--text)]/90 hover:bg-[var(--panel-subtle)]'
          )}
        >
          <div className="flex min-w-0 items-center gap-1.5">
            {hasKids ? (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  toggleExpand(nodeKey);
                }}
                className="grid size-4 shrink-0 place-items-center text-[var(--faint)] hover:text-[var(--text)]"
              >
                {isOpen ? (
                  <ChevronDown className="size-3.5" />
                ) : (
                  <ChevronRight className="size-3.5" />
                )}
              </button>
            ) : (
              <span className="w-4 shrink-0" />
            )}
            <span className="shrink-0">{getClassIcon(node.className)}</span>
            <span className="truncate font-medium">{node.name}</span>
          </div>
          <span className="shrink-0 rounded bg-[var(--panel-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--faint)]">
            {node.className}
          </span>
        </div>

        {hasKids && isOpen && (
          <div>
            {node.children!.map((child, idx) =>
              renderNode(child, depth + 1, `${nodeKey}/${idx}:${child.name}`)
            )}
          </div>
        )}
      </div>
    );
  };

  const totalInstances = snapshot?.stats?.totalNodes ?? chat.instance_count;
  const accServices = snapshot?.stats?.accessibleServices ?? chat.accessible_services;
  const totalServices = snapshot?.services?.length ?? chat.total_services;

  return (
    <aside
      style={{ width }}
      className="flex h-full shrink-0 flex-col border-l border-[var(--line)] bg-[var(--side-solid)] select-none"
    >
      {/* Header */}
      <div className="border-b border-[var(--line)] p-3.5 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Network className="size-4 text-emerald-400" strokeWidth={2} />
            <span className="text-sm font-semibold text-[var(--text)]">DEX Explorer</span>
          </div>
          <Button
            size="sm"
            variant="secondary"
            onClick={onScan}
            disabled={!chat.connected || scanning}
            className="h-7.5 px-2.5"
          >
            <RefreshCw className={cn('size-3', scanning && 'animate-spin')} />
            <span>สแกนใหม่</span>
          </Button>
        </div>

        {/* Stats pills */}
        <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
          <span className="rounded-full border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 py-0.5 font-mono tabular-nums text-[var(--text)]">
            {totalInstances.toLocaleString()} instances
          </span>
          <span className="rounded-full border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 py-0.5 font-mono tabular-nums text-[var(--muted)]">
            เข้าถึงได้ {accServices}/{totalServices} services
          </span>
        </div>
        <div className="text-[11px] tabular-nums text-[var(--faint)]">
          อัปเดตล่าสุด {formatClockTime(chat.snapshot_updated_at)}
        </div>

        {/* Search + ClassName Filter */}
        <div className="space-y-2 pt-0.5">
          <div className="relative">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--faint)]"
              strokeWidth={1.75}
            />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="ค้นหา Instance / ClassName / Path..."
              className="h-8.5 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] pl-8 pr-3 text-xs text-[var(--text)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>

          <select
            value={classFilter}
            onChange={(e) => setClassFilter(e.target.value)}
            className="h-8.5 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2.5 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
          >
            <option value="">ทุก ClassName</option>
            {classNames.map((cnName) => (
              <option key={cnName} value={cnName}>
                {cnName}
              </option>
            ))}
          </select>
        </div>
      </div>

      {/* Tree View */}
      <div className="flex-1 overflow-y-auto px-2 py-2">
        {serviceNodes.length > 0 ? (
          <div className="space-y-0.5">
            {serviceNodes.map((s, idx) => renderNode(s, 0, `${idx}:${s.name}`))}
          </div>
        ) : (
          <div className="flex h-full flex-col items-center justify-center p-6 text-center">
            <Network className="mb-2 size-7 text-[var(--faint)]/60" strokeWidth={1.5} />
            <p className="text-xs font-medium text-[var(--muted)]">ยังไม่มีข้อมูล Snapshot</p>
            <p className="mt-1 text-[11px] text-[var(--faint)]">
              เชื่อมต่อ Roblox แล้วกด "สแกนใหม่" เพื่อดูโครงสร้าง DataModel แบบเรียลไทม์
            </p>
          </div>
        )}
      </div>

      {/* Bottom Properties Inspector (1:1 from screenshot) */}
      <div className="border-t border-[var(--line)] bg-[var(--panel)]">
        {selected ? (
          <div className="max-h-[240px] overflow-y-auto p-3 space-y-2.5">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="truncate text-xs font-semibold text-[var(--text)]">
                  {selected.node.name}
                </div>
                <div className="truncate font-mono text-[10.5px] text-[var(--faint)]">
                  {selected.node.path}
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => {
                    copyText(selected.node.path).then(() => {
                      setCopiedPath(true);
                      window.setTimeout(() => setCopiedPath(false), 1200);
                    });
                  }}
                  title="คัดลอก Path"
                  className="grid size-6.5 place-items-center rounded-md border border-[var(--line-strong)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--text)]"
                >
                  {copiedPath ? <Check className="size-3 text-emerald-400" /> : <Copy className="size-3" />}
                </button>
                <button
                  type="button"
                  onClick={() => onAskAiAboutNode(selected.node)}
                  title="ส่ง Instance นี้ให้ AI วิเคราะห์"
                  className="inline-flex h-6.5 items-center gap-1 rounded-md border border-sky-500/30 bg-sky-500/15 px-2 text-[10.5px] font-medium text-sky-300 hover:bg-sky-500/25"
                >
                  <Sparkles className="size-3" />
                  <span>ถาม AI</span>
                </button>
              </div>
            </div>

            <div className="divide-y divide-[var(--line)] rounded-lg border border-[var(--line)] bg-[var(--bg)]/70">
              {Object.entries(selected.node.properties || {}).map(([key, val]) => (
                <div key={key} className="flex items-center justify-between gap-2 px-2.5 py-1.5 text-[11px]">
                  <span className="text-[var(--faint)]">{key}</span>
                  <span className="truncate font-mono text-[var(--text)]">
                    {formatPropValue(key, val)}
                  </span>
                </div>
              ))}
            </div>
          </div>
        ) : (
          <div className="px-3.5 py-3 text-center text-xs text-[var(--faint)]">
            เลือก Instance ใน Explorer เพื่อดู Properties
          </div>
        )}
      </div>
    </aside>
  );
}

function formatPropValue(key: string, val: unknown): React.ReactNode {
  if (val === null || val === undefined) return 'nil';
  if (typeof val === 'boolean') return val ? 'true' : 'false';
  if (typeof val === 'number' || typeof val === 'string') return String(val);
  if (typeof val === 'object') {
    const obj = val as Record<string, unknown>;
    if (key === 'Color' && 'r' in obj && 'g' in obj && 'b' in obj) {
      const rgb = `rgb(${obj.r}, ${obj.g}, ${obj.b})`;
      return (
        <span className="inline-flex items-center gap-1.5">
          <span
            className="inline-block size-2.5 rounded-xs border border-white/20"
            style={{ backgroundColor: rgb }}
          />
          <span>
            {String(obj.r)}, {String(obj.g)}, {String(obj.b)}
          </span>
        </span>
      );
    }
    if ('x' in obj && 'y' in obj && 'z' in obj) {
      return `(${obj.x}, ${obj.y}, ${obj.z})`;
    }
    return JSON.stringify(val);
  }
  return String(val);
}
