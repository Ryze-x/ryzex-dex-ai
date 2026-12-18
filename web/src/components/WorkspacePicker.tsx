import * as React from 'react';
import {
  Check,
  ExternalLink,
  Folder,
  FolderOpen,
  Shield,
  ShieldAlert,
  ShieldOff,
  Unlink,
} from 'lucide-react';
import { cn } from '../framework/primitives';
import { apiFetch } from '../lib/api';
import type { ChatSummary } from '../types/app';

function folderBasename(path?: string | null): string {
  if (!path) return '';
  const parts = path.replace(/[\\/]+$/, '').split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function WorkspacePicker({
  chat,
  onUpdated,
  onNotify,
}: {
  chat: ChatSummary;
  onUpdated: (chat: ChatSummary) => void;
  onNotify: (kind: string, message: string) => void;
}) {
  const [open, setOpen] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const ref = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDoc);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDoc);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const linked = Boolean(chat.workspace_dir?.trim());
  const policy = chat.workspace_write_policy || 'ask';

  const patchWorkspace = async (workspace_dir?: string, workspace_write_policy?: string) => {
    setBusy(true);
    try {
      const res = await apiFetch<{ chat: ChatSummary }>(`/api/chats/${chat.id}/workspace`, {
        method: 'PATCH',
        body: JSON.stringify({
          workspace_dir,
          workspace_write_policy,
        }),
      });
      onUpdated(res.chat);
    } catch (e) {
      onNotify('error', `ตั้งค่าโฟลเดอร์ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handlePick = async () => {
    setBusy(true);
    try {
      const res = await apiFetch<{ path?: string | null }>('/api/shell/pick-folder', {
        method: 'POST',
      });
      if (res.path?.trim()) {
        await patchWorkspace(res.path.trim(), undefined);
        onNotify('info', `เชื่อมโฟลเดอร์ ${folderBasename(res.path)} แล้ว`);
      }
    } catch (e) {
      onNotify('error', `เลือกโฟลเดอร์ไม่สำเร็จ: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleOpenExplorer = async () => {
    if (!chat.workspace_dir) return;
    try {
      await apiFetch('/api/shell/open-path', {
        method: 'POST',
        body: JSON.stringify({ path: chat.workspace_dir }),
      });
    } catch (e) {
      onNotify('error', `เปิดโฟลเดอร์ไม่สำเร็จ: ${String(e)}`);
    }
  };

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={
          linked
            ? `โฟลเดอร์งานที่เชื่อม: ${chat.workspace_dir} (${policy})`
            : 'เชื่อมโฟลเดอร์ในเครื่องเพื่อให้ AI อ่าน/เขียนไฟล์สคริปต์ได้'
        }
        className={cn(
          'inline-flex h-9 max-w-[175px] items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition-colors',
          linked
            ? policy === 'auto_workspace'
              ? 'border-emerald-500/35 bg-emerald-500/12 text-emerald-300 hover:bg-emerald-500/20'
              : 'border-sky-500/35 bg-sky-500/12 text-sky-300 hover:bg-sky-500/20'
            : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]'
        )}
      >
        {linked ? <FolderOpen className="size-3.5 shrink-0" /> : <Folder className="size-3.5 shrink-0" />}
        <span className="hidden truncate md:inline">
          {linked ? folderBasename(chat.workspace_dir) : 'โฟลเดอร์'}
        </span>
      </button>

      {open && (
        <div className="absolute right-0 top-11 z-50 w-80 max-w-[calc(100vw-2rem)] overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] p-3 shadow-2xl ring-1 ring-black/25 space-y-3">
          <div className="space-y-1">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-[var(--text)]">โฟลเดอร์งาน (Workspace)</span>
              {linked && (
                <button
                  type="button"
                  onClick={handleOpenExplorer}
                  className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] text-sky-400 hover:bg-sky-500/10"
                >
                  <ExternalLink className="size-3" />
                  <span>เปิด Explorer</span>
                </button>
              )}
            </div>
            <div className="truncate rounded-lg border border-[var(--line)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--muted)]">
              {linked ? chat.workspace_dir : 'ยังไม่ได้เชื่อมโฟลเดอร์'}
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handlePick()}
              className="inline-flex h-8 flex-1 items-center justify-center gap-1.5 rounded-lg border border-sky-500/35 bg-sky-500/15 px-3 text-xs font-medium text-sky-200 transition-colors hover:bg-sky-500/25 disabled:opacity-50"
            >
              <FolderOpen className="size-3.5" />
              <span>{linked ? 'เปลี่ยนโฟลเดอร์' : 'เลือกโฟลเดอร์เชื่อม'}</span>
            </button>
            {linked && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void patchWorkspace('', undefined)}
                title="ยกเลิกการเชื่อมโฟลเดอร์"
                className="inline-flex h-8 items-center justify-center gap-1 rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 text-xs text-[var(--muted)] hover:bg-rose-500/10 hover:text-rose-300"
              >
                <Unlink className="size-3.5" />
              </button>
            )}
          </div>

          <div className="space-y-1.5 border-t border-[var(--line)] pt-2.5">
            <div className="text-[11px] font-medium text-[var(--faint)]">สิทธิ์การเขียนไฟล์ของ AI</div>
            {(
              [
                {
                  value: 'ask',
                  label: 'ถามขออนุญาตทุกครั้ง (แนะนำ)',
                  desc: 'ขึ้นการ์ดให้ดูโค้ด/Diff แล้วกดอนุญาตก่อนเขียนลงเครื่อง',
                  icon: ShieldAlert,
                },
                {
                  value: 'auto_workspace',
                  label: 'เขียนอัตโนมัติในโฟลเดอร์นี้',
                  desc: 'AI เขียน/แก้ไฟล์เฉพาะภายในโฟลเดอร์ที่เชื่อมได้เลย',
                  icon: Shield,
                },
                {
                  value: 'deny',
                  label: 'ไม่อนุญาตให้ AI เขียนไฟล์',
                  desc: 'AI แสดงโค้ดในแชทเท่านั้น (ยังกดปุ่มลงไฟล์เองได้)',
                  icon: ShieldOff,
                },
              ] as const
            ).map((opt) => {
              const Icon = opt.icon;
              const active = policy === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  disabled={busy}
                  onClick={() => void patchWorkspace(undefined, opt.value)}
                  className={cn(
                    'flex w-full items-start gap-2 rounded-xl border px-2.5 py-2 text-left transition-colors',
                    active
                      ? 'border-sky-500/40 bg-sky-500/12 text-[var(--text)]'
                      : 'border-transparent hover:border-[var(--line)] hover:bg-[var(--panel-subtle)] text-[var(--muted)]'
                  )}
                >
                  <Icon className="mt-0.5 size-3.5 shrink-0" />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between text-xs font-medium">
                      <span>{opt.label}</span>
                      {active && <Check className="size-3.5 text-sky-400" />}
                    </div>
                    <div className="mt-0.5 text-[10.5px] text-[var(--faint)]">{opt.desc}</div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
