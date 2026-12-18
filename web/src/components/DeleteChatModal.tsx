import * as React from 'react';
import { AlertTriangle, Loader2, Trash2, X } from 'lucide-react';
import { cn } from '../framework/primitives';
import type { ChatSummary } from '../types/app';

const COUNTDOWN_SECS = 3;

export function DeleteChatModal({
  chat,
  deleting,
  onCancel,
  onConfirm,
}: {
  chat: ChatSummary | null;
  deleting: boolean;
  onCancel: () => void;
  onConfirm: (chatId: string) => void;
}) {
  const [secondsLeft, setSecondsLeft] = React.useState(COUNTDOWN_SECS);

  React.useEffect(() => {
    if (!chat) return;
    setSecondsLeft(COUNTDOWN_SECS);
    const interval = window.setInterval(() => {
      setSecondsLeft((prev) => {
        if (prev <= 1) {
          window.clearInterval(interval);
          return 0;
        }
        return prev - 1;
      });
    }, 1000);
    return () => window.clearInterval(interval);
  }, [chat?.id]);

  React.useEffect(() => {
    if (!chat) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !deleting) {
        onCancel();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [chat, deleting, onCancel]);

  if (!chat) return null;

  const locked = secondsLeft > 0 || deleting;
  const progressPct = Math.round(((COUNTDOWN_SECS - secondsLeft) / COUNTDOWN_SECS) * 100);

  return (
    <div
      className="fixed inset-0 z-[60] flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs"
      onClick={() => {
        if (!deleting) onCancel();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="delete-chat-title"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md overflow-hidden rounded-2xl border border-rose-500/35 bg-[var(--panel)] shadow-2xl ring-1 ring-black/30 ryzex-view-enter"
      >
        {/* Topbar */}
        <div className="flex items-start justify-between gap-3 border-b border-[var(--line)] px-5 py-4">
          <div className="flex items-start gap-3">
            <div className="grid size-10 shrink-0 place-items-center rounded-xl border border-rose-500/35 bg-rose-500/15 text-rose-300">
              <AlertTriangle className="size-5" />
            </div>
            <div>
              <h3 id="delete-chat-title" className="text-sm font-semibold text-[var(--text)]">
                ยืนยันการลบแชทถาวร
              </h3>
              <p className="mt-0.5 text-xs text-[var(--faint)]">
                การลบนี้ไม่สามารถกู้คืนได้ กรุณาตรวจสอบก่อนกดยืนยัน
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={deleting}
            onClick={onCancel}
            aria-label="ปิดหน้าต่างยืนยัน"
            className="grid size-8 shrink-0 place-items-center rounded-lg text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)] disabled:opacity-40"
          >
            <X className="size-4" />
          </button>
        </div>

        {/* Body */}
        <div className="space-y-3 px-5 py-4 text-xs">
          <div className="rounded-xl border border-[var(--line-strong)] bg-[var(--bg)] p-3 space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="truncate text-[13px] font-semibold text-[var(--text)]">
                {chat.title}
              </span>
              {chat.connected && (
                <span className="shrink-0 rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-300">
                  กำลังเชื่อมต่อ Roblox
                </span>
              )}
            </div>
            <div className="font-mono text-[11px] text-[var(--faint)]">
              {chat.model || chat.provider_id}
              {chat.player?.username ? ` · @${chat.player.username}` : ''}
              {chat.instance_count > 0 ? ` · ${chat.instance_count.toLocaleString()} instances` : ''}
            </div>
          </div>

          <ul className="space-y-1 text-[11.5px] leading-relaxed text-[var(--muted)]">
            <li>• ข้อความทั้งหมด, คิวข้อความ และ Runtime Snapshot ของแชทนี้จะถูกลบทิ้ง</li>
            {chat.connected && (
              <li className="text-amber-300/90">
                • การเชื่อมต่อ Roblox ปัจจุบัน (session <span className="font-mono">{chat.session_code}</span>) จะถูกตัดทันที
              </li>
            )}
            {chat.workspace_dir && (
              <li className="text-emerald-300/90">
                • ไฟล์สคริปต์ในโฟลเดอร์งานบนเครื่อง (<span className="font-mono">{chat.workspace_dir}</span>) จะไม่ถูกลบ
              </li>
            )}
          </ul>

          {/* 3-second countdown bar */}
          <div className="space-y-1.5 pt-1">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-[var(--faint)]">
                {secondsLeft > 0
                  ? `ปลดล็อกปุ่มลบในอีก ${secondsLeft} วินาที...`
                  : 'พร้อมยืนยันการลบแล้ว'}
              </span>
              <span className="font-mono tabular-nums text-rose-300">
                {secondsLeft > 0 ? `${secondsLeft}s` : 'OK'}
              </span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--panel-subtle)]">
              <div
                className={cn(
                  'h-full rounded-full transition-all duration-1000 ease-linear',
                  secondsLeft > 0 ? 'bg-amber-400' : 'bg-rose-500'
                )}
                style={{ width: `${progressPct}%` }}
              />
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2 border-t border-[var(--line)] bg-[var(--side-solid)]/60 px-5 py-3">
          <button
            type="button"
            disabled={deleting}
            onClick={onCancel}
            className="inline-flex h-8.5 items-center rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-3.5 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--panel-subtle)] disabled:opacity-50"
          >
            ยกเลิก
          </button>
          <button
            type="button"
            disabled={locked}
            onClick={() => onConfirm(chat.id)}
            className={cn(
              'inline-flex h-8.5 min-w-[136px] items-center justify-center gap-1.5 rounded-lg border px-3.5 text-xs font-semibold transition-colors',
              locked
                ? 'cursor-not-allowed border-rose-500/25 bg-rose-500/10 text-rose-300/60'
                : 'border-rose-500 bg-rose-600 text-white hover:bg-rose-500'
            )}
          >
            {deleting ? (
              <>
                <Loader2 className="size-3.5 animate-spin" />
                <span>กำลังลบ...</span>
              </>
            ) : secondsLeft > 0 ? (
              <>
                <Trash2 className="size-3.5" />
                <span>ยืนยันการลบ ({secondsLeft} วิ)</span>
              </>
            ) : (
              <>
                <Trash2 className="size-3.5" />
                <span>ลบแชทถาวร</span>
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
}
