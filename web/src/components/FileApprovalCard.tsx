import * as React from 'react';
import {
  Check,
  ChevronDown,
  ChevronRight,
  FileCode2,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  X,
} from 'lucide-react';
import { cn } from '../framework/primitives';
import { apiFetch } from '../lib/api';
import type { FileApprovalPayload } from '../types/app';

export function FileApprovalCard({
  approval,
  onResolved,
}: {
  approval: FileApprovalPayload;
  onResolved: (approvalId: string) => void;
}) {
  const [expanded, setExpanded] = React.useState(true);
  const [busy, setBusy] = React.useState<string | null>(null);
  const [customFilename, setCustomFilename] = React.useState(approval.requested_path || '');
  const [pickedDir, setPickedDir] = React.useState<string | null>(approval.workspace_dir || null);
  const [errorMsg, setErrorMsg] = React.useState<string | null>(null);

  const isFolder = approval.action === 'create_folder' || approval.is_new_folder;
  const isEdit = approval.action === 'edit_file' || approval.exists;

  const badgeText = isFolder
    ? 'ขอสร้างโฟลเดอร์ใหม่'
    : isEdit
    ? 'ขอแก้ไขไฟล์เดิม'
    : 'ขอสร้างไฟล์ใหม่';

  const pickFolder = async (): Promise<string | null> => {
    const res = await apiFetch<{ path?: string | null }>('/api/shell/pick-folder', {
      method: 'POST',
    });
    const dir = res.path?.trim() || null;
    if (dir) setPickedDir(dir);
    return dir;
  };

  const submitDecision = async (
    decision: 'approve_once' | 'approve_and_trust' | 'deny',
    forcePickDir = false
  ) => {
    setErrorMsg(null);
    setBusy(forcePickDir ? 'pick' : decision);
    try {
      let targetDir = pickedDir;
      if (decision !== 'deny' && (forcePickDir || !targetDir)) {
        targetDir = await pickFolder();
        if (!targetDir) {
          setBusy(null);
          return;
        }
      }
      await apiFetch(`/api/chats/${approval.chat_id}/approvals/${approval.approval_id}`, {
        method: 'POST',
        body: JSON.stringify({
          decision,
          override_dir: targetDir || undefined,
          override_filename:
            customFilename.trim() && customFilename.trim() !== approval.requested_path
              ? customFilename.trim()
              : undefined,
        }),
      });
      onResolved(approval.approval_id);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setBusy(null);
    }
  };

  const previewText = approval.diff_preview || approval.content_preview;

  return (
    <div className="my-3 overflow-hidden rounded-2xl border border-amber-500/40 bg-amber-500/[0.06] shadow-sm">
      <div className="flex flex-wrap items-start justify-between gap-2 border-b border-amber-500/20 bg-amber-500/[0.08] px-3.5 py-2.5">
        <div className="flex min-w-0 items-start gap-2.5">
          <div className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg border border-amber-500/35 bg-amber-500/15 text-amber-300">
            {isFolder ? (
              <FolderPlus className="size-4" />
            ) : isEdit ? (
              <FileCode2 className="size-4" />
            ) : (
              <FilePlus2 className="size-4" />
            )}
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/20 px-2 py-0.5 text-[10.5px] font-semibold text-amber-200">
                <ShieldAlert className="size-3" />
                {badgeText}
              </span>
              {approval.bytes > 0 && (
                <span className="font-mono text-[10.5px] text-[var(--faint)]">
                  {(approval.bytes / 1024).toFixed(1)} KB
                </span>
              )}
            </div>
            <div className="mt-1 text-xs font-medium text-[var(--text)]">
              {approval.reason || 'AI ต้องการบันทึกไฟล์ลงเครื่องของคุณ'}
            </div>
            <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--muted)]">
              {pickedDir ? `${pickedDir}\\${customFilename || approval.requested_path}` : `ยังไม่เชื่อมโฟลเดอร์ · ${customFilename || approval.requested_path}`}
            </div>
          </div>
        </div>

        {previewText && (
          <button
            type="button"
            onClick={() => setExpanded((e) => !e)}
            className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-[var(--muted)] hover:bg-white/5 hover:text-[var(--text)]"
          >
            {expanded ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
            <span>{approval.diff_preview ? 'ดู Diff' : 'ดูโค้ด'}</span>
          </button>
        )}
      </div>

      <div className="space-y-2.5 px-3.5 py-3">
        {/* Editable filename / relative path */}
        <div className="flex flex-wrap items-center gap-2">
          <label className="text-[11px] text-[var(--faint)]">ชื่อไฟล์/พาธ:</label>
          <input
            type="text"
            value={customFilename}
            onChange={(e) => setCustomFilename(e.target.value)}
            className="h-7 min-w-[200px] flex-1 rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] px-2.5 font-mono text-[11.5px] text-[var(--text)] focus:border-amber-400/60 focus:outline-none"
          />
          <button
            type="button"
            disabled={busy !== null}
            onClick={() => void pickFolder()}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
          >
            <FolderOpen className="size-3.5" />
            <span>{pickedDir ? 'เปลี่ยนโฟลเดอร์' : 'เลือกโฟลเดอร์'}</span>
          </button>
        </div>

        {/* Code / Diff Preview */}
        {expanded && previewText && (
          <div className="max-h-56 overflow-auto rounded-xl border border-zinc-800 bg-[#121216] p-2.5 font-mono text-[11.5px] leading-relaxed">
            {approval.diff_preview ? (
              approval.diff_preview.split('\n').map((line, i) => (
                <div
                  key={i}
                  className={cn(
                    'whitespace-pre px-1.5',
                    line.startsWith('+') && !line.startsWith('+++')
                      ? 'bg-emerald-500/15 text-emerald-300'
                      : line.startsWith('-') && !line.startsWith('---')
                      ? 'bg-rose-500/15 text-rose-300'
                      : line.startsWith('@@')
                      ? 'text-sky-400'
                      : 'text-zinc-400'
                  )}
                >
                  {line || ' '}
                </div>
              ))
            ) : (
              <pre className="whitespace-pre text-zinc-200">{approval.content_preview}</pre>
            )}
          </div>
        )}

        {errorMsg && (
          <div className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
            {errorMsg}
          </div>
        )}

        {/* Action Buttons */}
        <div className="flex flex-wrap items-center justify-end gap-2 pt-0.5">
          <button
            type="button"
            disabled={busy !== null}
            onClick={() => void submitDecision('deny')}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 text-xs font-medium text-rose-300 transition-colors hover:bg-rose-500/20 disabled:opacity-50"
          >
            {busy === 'deny' ? <Loader2 className="size-3.5 animate-spin" /> : <X className="size-3.5" />}
            <span>ปฏิเสธ</span>
          </button>

          <button
            type="button"
            disabled={busy !== null}
            onClick={() => void submitDecision('approve_and_trust')}
            title="อนุญาตเขียนไฟล์นี้ และอนุญาตอัตโนมัติสำหรับไฟล์อื่นในโฟลเดอร์เดียวกันของแชทนี้"
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-sky-500/35 bg-sky-500/15 px-3 text-xs font-medium text-sky-200 transition-colors hover:bg-sky-500/25 disabled:opacity-50"
          >
            {busy === 'approve_and_trust' ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <ShieldCheck className="size-3.5" />
            )}
            <span>อนุญาตอัตโนมัติในโฟลเดอร์นี้</span>
          </button>

          <button
            type="button"
            disabled={busy !== null}
            onClick={() => void submitDecision('approve_once')}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-emerald-500/40 bg-emerald-500/20 px-3.5 text-xs font-semibold text-emerald-200 transition-colors hover:bg-emerald-500/30 disabled:opacity-50"
          >
            {busy === 'approve_once' ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <Check className="size-3.5" />
            )}
            <span>{pickedDir ? 'อนุญาตเขียนครั้งนี้' : 'เลือกโฟลเดอร์แล้วเขียน'}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
