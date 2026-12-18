import * as React from 'react';
import {
  Box,
  Camera,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  FileCode2,
  FileText,
  Folder,
  FolderOpen,
  Globe,
  Layers,
  Network,
  RefreshCw,
  Search,
  Sparkles,
  Volume2,
} from 'lucide-react';
import { Button, cn, copyText } from '../framework/primitives';
import { apiFetch, formatClockTime } from '../lib/api';
import type { ChatSummary, DexNode, SnapshotData } from '../types/app';

interface WorkspaceEntry {
  path: string;
  name: string;
  kind: 'dir' | 'file';
  size: number;
}

interface DexExplorerPanelProps {
  chat: ChatSummary;
  snapshot?: SnapshotData | null;
  width: number;
  scanning: boolean;
  workspaceFilesVersion?: number;
  onScan: () => void;
  onAskAiAboutNode: (node: DexNode) => void;
  onAskAiAboutFile?: (relPath: string) => void;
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
  workspaceFilesVersion = 0,
  onScan,
  onAskAiAboutNode,
  onAskAiAboutFile,
}: DexExplorerPanelProps) {
  const [panelTab, setPanelTab] = React.useState<'dex' | 'files'>('dex');
  const [search, setSearch] = React.useState('');
  const [classFilter, setClassFilter] = React.useState('');
  const [expanded, setExpanded] = React.useState<Set<string>>(() => new Set(['0:Workspace']));
  const [selected, setSelected] = React.useState<{ key: string; node: DexNode } | null>(null);
  const [copiedPath, setCopiedPath] = React.useState(false);

  // Workspace files tab state
  const [wsEntries, setWsEntries] = React.useState<WorkspaceEntry[]>([]);
  const [wsLoading, setWsLoading] = React.useState(false);
  const [selectedFile, setSelectedFile] = React.useState<{
    path: string;
    content: string;
    total_lines: number;
  } | null>(null);

  const loadWorkspaceFiles = React.useCallback(async () => {
    if (!chat.workspace_dir) {
      setWsEntries([]);
      setSelectedFile(null);
      return;
    }
    setWsLoading(true);
    try {
      const res = await apiFetch<{ entries?: WorkspaceEntry[] }>(
        `/api/chats/${chat.id}/workspace/files`
      );
      setWsEntries(res.entries || []);
    } catch {
      setWsEntries([]);
    } finally {
      setWsLoading(false);
    }
  }, [chat.id, chat.workspace_dir]);

  React.useEffect(() => {
    setSelected(null);
    setSelectedFile(null);
  }, [chat.id]);

  React.useEffect(() => {
    if (panelTab === 'files') {
      void loadWorkspaceFiles();
    }
  }, [panelTab, loadWorkspaceFiles, workspaceFilesVersion]);

  const handlePreviewFile = async (relPath: string) => {
    try {
      const res = await apiFetch<{ path: string; content: string; total_lines: number }>(
        `/api/chats/${chat.id}/workspace/file?path=${encodeURIComponent(relPath)}`
      );
      setSelectedFile(res);
    } catch {
      setSelectedFile(null);
    }
  };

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
        {/* Mode Switcher: DEX Explorer vs Local Workspace Files */}
        <div className="flex items-center gap-1 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] p-0.5">
          <button
            type="button"
            onClick={() => setPanelTab('dex')}
            className={cn(
              'flex flex-1 items-center justify-center gap-1.5 rounded-md py-1 text-xs font-medium transition-colors',
              panelTab === 'dex'
                ? 'bg-[var(--panel-subtle)] text-[var(--text)]'
                : 'text-[var(--faint)] hover:text-[var(--text)]'
            )}
          >
            <Network className="size-3.5 text-emerald-400" />
            <span>DEX Explorer</span>
          </button>
          <button
            type="button"
            onClick={() => setPanelTab('files')}
            className={cn(
              'flex flex-1 items-center justify-center gap-1.5 rounded-md py-1 text-xs font-medium transition-colors',
              panelTab === 'files'
                ? 'bg-[var(--panel-subtle)] text-[var(--text)]'
                : 'text-[var(--faint)] hover:text-[var(--text)]'
            )}
          >
            <FolderOpen className="size-3.5 text-sky-400" />
            <span>ไฟล์งาน</span>
          </button>
        </div>

        {panelTab === 'dex' ? (
          <>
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
          </>
        ) : (
          <div className="space-y-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-[var(--text)]">
                ไฟล์ในโฟลเดอร์งาน ({wsEntries.length})
              </span>
              <div className="flex items-center gap-1">
                {chat.workspace_dir && (
                  <button
                    type="button"
                    onClick={() =>
                      void apiFetch('/api/shell/open-path', {
                        method: 'POST',
                        body: JSON.stringify({ path: chat.workspace_dir }),
                      })
                    }
                    title="เปิดโฟลเดอร์ใน Explorer"
                    className="grid size-7 place-items-center rounded-md text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
                  >
                    <ExternalLink className="size-3.5" />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void loadWorkspaceFiles()}
                  title="รีเฟรชรายการไฟล์"
                  className="grid size-7 place-items-center rounded-md text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
                >
                  <RefreshCw className={cn('size-3.5', wsLoading && 'animate-spin')} />
                </button>
              </div>
            </div>
            <div className="truncate rounded-lg border border-[var(--line)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--faint)]">
              {chat.workspace_dir || 'ยังไม่ได้เชื่อมโฟลเดอร์ (กดปุ่ม โฟลเดอร์ ด้านบน)'}
            </div>
          </div>
        )}
      </div>

      {panelTab === 'files' ? (
        <div className="flex min-h-0 flex-1 flex-col">
          <div className="flex-1 overflow-y-auto px-2 py-2">
            {!chat.workspace_dir ? (
              <div className="px-3 py-8 text-center text-xs text-[var(--faint)]">
                กดปุ่ม <b>โฟลเดอร์</b> บนหัวแชทเพื่อเชื่อมโฟลเดอร์ แล้วไฟล์ที่ AI เขียนจะแสดงแบบเรียลไทม์ตรงนี้
              </div>
            ) : wsEntries.length === 0 ? (
              <div className="px-3 py-8 text-center text-xs text-[var(--faint)]">
                {wsLoading ? 'กำลังโหลดไฟล์...' : 'โฟลเดอร์นี้ยังไม่มีไฟล์'}
              </div>
            ) : (
              <div className="space-y-0.5">
                {wsEntries.map((ent) => {
                  const isSel = selectedFile?.path === ent.path;
                  return (
                    <button
                      key={ent.path}
                      type="button"
                      onClick={() => {
                        if (ent.kind === 'file') void handlePreviewFile(ent.path);
                      }}
                      className={cn(
                        'flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-xs transition-colors',
                        isSel
                          ? 'bg-sky-500/15 text-sky-200'
                          : 'text-[var(--text)] hover:bg-[var(--panel-subtle)]'
                      )}
                    >
                      <span className="flex min-w-0 items-center gap-1.5">
                        {ent.kind === 'dir' ? (
                          <Folder className="size-3.5 shrink-0 text-amber-400" />
                        ) : /\.(luau?|ts|tsx|js|rs|py|json)$/i.test(ent.name) ? (
                          <FileCode2 className="size-3.5 shrink-0 text-sky-300" />
                        ) : (
                          <FileText className="size-3.5 shrink-0 text-zinc-400" />
                        )}
                        <span className="truncate font-mono text-[11.5px]">{ent.path}</span>
                      </span>
                      {ent.kind === 'file' && (
                        <span className="shrink-0 font-mono text-[10px] text-[var(--faint)]">
                          {ent.size < 1024 ? `${ent.size}B` : `${(ent.size / 1024).toFixed(1)}K`}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {selectedFile && (
            <div className="border-t border-[var(--line)] bg-[var(--panel)] p-3 space-y-2">
              <div className="flex items-center justify-between gap-2">
                <span className="truncate font-mono text-[11px] font-semibold text-sky-300">
                  {selectedFile.path} ({selectedFile.total_lines} บรรทัด)
                </span>
                {onAskAiAboutFile && (
                  <button
                    type="button"
                    onClick={() => onAskAiAboutFile(selectedFile.path)}
                    className="inline-flex shrink-0 items-center gap-1 rounded-md border border-sky-500/35 bg-sky-500/15 px-2 py-0.5 text-[10.5px] font-medium text-sky-200 hover:bg-sky-500/25"
                  >
                    <Sparkles className="size-3" />
                    <span>ให้ AI แก้ไฟล์นี้</span>
                  </button>
                )}
              </div>
              <pre className="max-h-48 overflow-auto rounded-lg border border-zinc-800 bg-[#121216] p-2 font-mono text-[10.5px] leading-relaxed text-zinc-200 select-text">
                {selectedFile.content}
              </pre>
            </div>
          )}
        </div>
      ) : (
      <>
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
      </>
      )}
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
