import * as React from 'react';
import {
  Check,
  Code2,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  RefreshCw,
  Terminal,
  Unlink,
  Wifi,
  WifiOff,
  X,
} from 'lucide-react';
import { Button, CodeBlock, SegmentedControl, cn, copyText } from '../framework/primitives';
import { formatRelativeHeartbeat, formatThaiShortDate, getAppToken } from '../lib/api';
import type { ChatDetail } from '../types/app';

interface ConnectionCardProps {
  detail: ChatDetail;
  nowMs: number;
  scanning: boolean;
  onScan: () => void;
  onCheckRuntime?: () => void;
  onDisconnect: () => void;
  onOpenExternalUrl: (url: string) => void;
}

export function ConnectionCard({
  detail,
  nowMs,
  scanning,
  onScan,
  onCheckRuntime,
  onDisconnect,
  onOpenExternalUrl,
}: ConnectionCardProps) {
  const { chat, loader_url, loader_snippet, studio_plugin_url } = detail;
  const [copiedKey, setCopiedKey] = React.useState<string | null>(null);
  const [showScriptModal, setShowScriptModal] = React.useState(false);
  const [scriptTab, setScriptTab] = React.useState<'loader' | 'plugin'>('loader');
  const [fullScript, setFullScript] = React.useState<string>('');
  const [loadingScript, setLoadingScript] = React.useState(false);
  const [avatarFailed, setAvatarFailed] = React.useState(false);

  const doCopy = (key: string, value: string) => {
    copyText(value).then(() => {
      setCopiedKey(key);
      window.setTimeout(() => setCopiedKey(null), 1500);
    });
  };

  const openScriptPreview = async (tab: 'loader' | 'plugin') => {
    setScriptTab(tab);
    setShowScriptModal(true);
    setLoadingScript(true);
    try {
      const target = tab === 'loader' ? loader_url : studio_plugin_url;
      const resp = await fetch(target);
      const txt = await resp.text();
      setFullScript(txt);
    } catch (e) {
      setFullScript(`-- โหลดสคริปต์ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setLoadingScript(false);
    }
  };

  const downloadLuaFile = async (tab: 'loader' | 'plugin') => {
    try {
      const target = tab === 'loader' ? loader_url : studio_plugin_url;
      const resp = await fetch(target);
      const txt = await resp.text();
      const blob = new Blob([txt], { type: 'text/plain;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download =
        tab === 'loader'
          ? `RyzexDexConnector_${chat.session_code}.lua`
          : `RyzexDexStudioPlugin_${chat.session_code}.lua`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
    } catch {
      // ignore
    }
  };

  const profileUrl = chat.player?.user_id
    ? `https://www.roblox.com/users/${chat.player.user_id}/profile`
    : '';
  const placeIdNum = Number(chat.game?.place_id || 0);
  const gameUrl =
    Number.isFinite(placeIdNum) && placeIdNum > 0
      ? `https://www.roblox.com/games/${Math.trunc(placeIdNum)}`
      : '';

  const heartbeatAgeSec = React.useMemo(() => {
    if (!chat.last_heartbeat_at) return null;
    const t = Date.parse(chat.last_heartbeat_at);
    if (Number.isNaN(t)) return null;
    return Math.max(0, Math.floor((nowMs - t) / 1000));
  }, [chat.last_heartbeat_at, nowMs]);

  const isStaleConnection = Boolean(
    chat.connected && heartbeatAgeSec !== null && heartbeatAgeSec > 45
  );

  const rawAvatarUrl = chat.player?.avatar_url?.trim() || '';
  const avatarSrc = /^https?:\/\//i.test(rawAvatarUrl)
    ? rawAvatarUrl
    : chat.player?.user_id && chat.player.user_id > 0
      ? `/api/roblox/avatar/${chat.player.user_id}?token=${encodeURIComponent(getAppToken())}`
      : '';

  React.useEffect(() => {
    setAvatarFailed(false);
  }, [avatarSrc]);

  return (
    <>
      <div className="rounded-2xl border border-[var(--line-strong)] bg-[var(--card)] p-4">
        {/* Top status row */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2.5">
            {chat.connected ? (
              isStaleConnection ? (
                <span
                  title="ไม่ได้รับ Heartbeat จาก Roblox เกิน 45 วินาที — ลองรันสคริปต์เชื่อมใหม่"
                  className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/35 bg-amber-500/12 px-3 py-1 text-xs font-semibold text-amber-300"
                >
                  <WifiOff className="size-3.5" strokeWidth={2} />
                  <span>สัญญาณขาด ({heartbeatAgeSec}s)</span>
                </span>
              ) : (
                <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/15 px-3 py-1 text-xs font-semibold text-emerald-400">
                  <Wifi className="size-3.5" strokeWidth={2} />
                  <span>เชื่อมต่อแล้ว</span>
                </span>
              )
            ) : (
              <span className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/30 bg-amber-500/10 px-3 py-1 text-xs font-semibold text-amber-400">
                <WifiOff className="size-3.5" strokeWidth={2} />
                <span>รอเชื่อมต่อ Roblox</span>
              </span>
            )}
            <span className="truncate font-mono text-xs text-[var(--faint)]">
              session {chat.session_code}
            </span>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => openScriptPreview('loader')}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 text-xs font-medium text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
            >
              <Code2 className="size-3.5" strokeWidth={1.75} />
              <span>สคริปต์เชื่อม</span>
            </button>

            {chat.connected && (
              <>
                {onCheckRuntime && (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={onCheckRuntime}
                    title="สั่ง AI เช็คชื่อเกมจริง, ตัวรัน (Executor) และฟังก์ชันที่รองรับทันที"
                  >
                    <Cpu className="size-3.5 text-sky-400" strokeWidth={1.75} />
                    <span>เช็คชื่อ &amp; ตัวรัน</span>
                  </Button>
                )}
                <Button size="sm" variant="secondary" onClick={onScan} disabled={scanning}>
                  <RefreshCw className={cn('size-3.5', scanning && 'animate-spin')} strokeWidth={1.75} />
                  <span>สแกนใหม่</span>
                </Button>
                <Button size="sm" variant="danger" onClick={onDisconnect}>
                  <Unlink className="size-3.5" strokeWidth={1.75} />
                  <span>ยกเลิกการเชื่อมต่อ</span>
                </Button>
              </>
            )}
          </div>
        </div>

        {/* Body */}
        {chat.connected ? (
          <div className="mt-3.5 grid grid-cols-1 gap-3 xl:grid-cols-[224px_1fr]">
            {/* Player card */}
            <div className="flex items-center gap-3 rounded-xl border border-[var(--line)] bg-[var(--bg)]/60 p-3">
              {avatarSrc && !avatarFailed ? (
                <img
                  src={avatarSrc}
                  alt={chat.player?.display_name || chat.player?.username || 'Roblox Avatar'}
                  referrerPolicy="no-referrer"
                  onError={() => setAvatarFailed(true)}
                  className="size-12 shrink-0 rounded-xl border border-[var(--line-strong)] bg-zinc-900 object-cover"
                />
              ) : (
                <div className="grid size-12 shrink-0 place-items-center rounded-xl border border-[var(--line-strong)] bg-zinc-800 font-mono text-sm font-bold text-zinc-300">
                  {(chat.player?.display_name || chat.player?.username || 'RB').slice(0, 2).toUpperCase()}
                </div>
              )}
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-semibold text-[var(--text)]">
                  {chat.player?.display_name || chat.player?.username || 'Roblox Session'}
                </div>
                <div className="truncate font-mono text-[11px] text-[var(--muted)]">
                  @{chat.player?.username || 'studio'}
                </div>
                <div className="font-mono text-[10.5px] tabular-nums text-[var(--faint)]">
                  ID {chat.player?.user_id || 0}
                </div>
                {profileUrl && (
                  <button
                    type="button"
                    onClick={() => onOpenExternalUrl(profileUrl)}
                    className="mt-1 inline-flex items-center gap-1 text-[11px] font-medium text-emerald-400 hover:text-emerald-300"
                  >
                    <span>เปิดโปรไฟล์ Roblox</span>
                    <ExternalLink className="size-3" />
                  </button>
                )}
              </div>
            </div>

            {/* 3x3 Metric Tiles (เกมกว้าง 2 ช่องกันชื่อเกมยาวถูกตัด) */}
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              <MetricTile label="เกม" value={chat.game?.name || '—'} className="col-span-2" />
              <MetricTile
                label="ตัวรัน"
                value={chat.executor?.trim() || 'รอเชื่อมใหม่'}
              />
              <MetricTile
                label="Place ID"
                value={chat.game?.place_id || '—'}
                mono
                onOpen={gameUrl ? () => onOpenExternalUrl(gameUrl) : undefined}
              />
              <MetricTile label="Game ID" value={chat.game?.game_id || '—'} mono />
              <MetricTile label="Creator" value={chat.game?.creator || '—'} />
              <MetricTile
                label="Snapshot"
                value={chat.instance_count > 0 ? `${chat.instance_count.toLocaleString()} nodes` : 'รอสแกน'}
                mono
              />
              <MetricTile label="Connected" value={formatThaiShortDate(chat.connected_at)} />
              <MetricTile
                label="Heartbeat"
                value={formatRelativeHeartbeat(chat.last_heartbeat_at, nowMs)}
              />
            </div>
          </div>
        ) : (
          <div className="mt-3.5 space-y-2.5">
            <div className="flex flex-col gap-2 rounded-xl border border-[var(--line)] bg-[var(--bg)]/70 p-3">
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--muted)]">
                  <Terminal className="size-3.5 text-emerald-400" />
                  <span>คำสั่งเชื่อมต่อ (Loader Snippet)</span>
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => doCopy('snippet', loader_snippet)}
                    className="inline-flex h-7 items-center gap-1 rounded-md border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 text-[11px] font-medium text-[var(--text)] hover:bg-[var(--panel-subtle)]"
                  >
                    {copiedKey === 'snippet' ? (
                      <>
                        <Check className="size-3 text-emerald-400" />
                        <span className="text-emerald-400">คัดลอกแล้ว</span>
                      </>
                    ) : (
                      <>
                        <Copy className="size-3" />
                        <span>คัดลอกคำสั่ง</span>
                      </>
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => downloadLuaFile('loader')}
                    className="inline-flex h-7 items-center gap-1 rounded-md border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 text-[11px] font-medium text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
                  >
                    <Download className="size-3" />
                    <span>.lua</span>
                  </button>
                </div>
              </div>
              <code className="block overflow-x-auto rounded-lg border border-[var(--line)] bg-[#0c0d10] px-3 py-2 font-mono text-xs text-emerald-300">
                {loader_snippet}
              </code>
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--faint)]">
                <span className="truncate font-mono">URL: {loader_url}</span>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => doCopy('url', loader_url)}
                    className="text-sky-400 hover:underline"
                  >
                    {copiedKey === 'url' ? 'คัดลอก URL แล้ว' : 'คัดลอก Loader URL'}
                  </button>
                  <span>·</span>
                  <button
                    type="button"
                    onClick={() => openScriptPreview('plugin')}
                    className="text-sky-400 hover:underline"
                  >
                    ดูสคริปต์ Studio Plugin
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Full Script Preview Modal */}
      {showScriptModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-xs"
          onClick={() => setShowScriptModal(false)}
        >
          <div
            className="flex max-h-[85vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-3 border-b border-[var(--line)] px-4 py-3">
              <div>
                <h3 className="text-sm font-semibold text-[var(--text)]">
                  Roblox Connector Script ({chat.session_code})
                </h3>
                <p className="text-xs text-[var(--faint)]">
                  ใช้สคริปต์นี้เชื่อม Roblox เข้ากับแชทปัจจุบันผ่าน Local Rust Bridge
                </p>
              </div>
              <button
                type="button"
                onClick={() => setShowScriptModal(false)}
                className="grid size-8 place-items-center rounded-lg text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
              >
                <X className="size-4" />
              </button>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--line)] px-4 py-2.5">
              <SegmentedControl
                ariaLabel="Script type"
                value={scriptTab}
                onChange={(v) => openScriptPreview(v)}
                options={[
                  { value: 'loader', label: 'Connector Luau (Full)' },
                  { value: 'plugin', label: 'Roblox Studio Plugin' },
                ]}
              />
              <Button size="sm" variant="secondary" onClick={() => downloadLuaFile(scriptTab)}>
                <Download className="size-3.5" />
                <span>ดาวน์โหลด .lua</span>
              </Button>
            </div>

            <div className="flex-1 overflow-y-auto p-4">
              {loadingScript ? (
                <div className="py-12 text-center text-xs text-[var(--muted)]">กำลังโหลดสคริปต์...</div>
              ) : (
                <CodeBlock
                  code={fullScript}
                  language="lua"
                  filename={
                    scriptTab === 'loader'
                      ? `RyzexDexConnector_${chat.session_code}.lua`
                      : `RyzexDexStudioPlugin_${chat.session_code}.lua`
                  }
                />
              )}
            </div>
          </div>
        </div>
      )}
    </>
  );
}

function MetricTile({
  label,
  value,
  mono = false,
  onOpen,
  className,
}: {
  label: string;
  value: string;
  mono?: boolean;
  onOpen?: () => void;
  className?: string;
}) {
  return (
    <div className={cn('rounded-xl border border-[var(--line)] bg-[var(--bg)]/60 px-3 py-2', className)}>
      <div className="flex items-center justify-between gap-1 text-[11px] text-[var(--faint)]">
        <span className="truncate">{label}</span>
        {onOpen && (
          <button
            type="button"
            onClick={onOpen}
            title="เปิดหน้าเกมบน Roblox"
            className="inline-flex shrink-0 items-center gap-0.5 text-[10px] font-medium text-emerald-400 hover:text-emerald-300"
          >
            <span>เปิด</span>
            <ExternalLink className="size-2.5" />
          </button>
        )}
      </div>
      <div
        title={value}
        className={cn(
          'mt-0.5 truncate text-xs font-semibold text-[var(--text)]',
          mono && 'font-mono tabular-nums'
        )}
      >
        {value}
      </div>
    </div>
  );
}
