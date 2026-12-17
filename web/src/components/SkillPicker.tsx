import * as React from 'react';
import { Check, ChevronDown, Link2, Pin, Settings2, Sparkles, Zap } from 'lucide-react';
import { cn } from '../framework/primitives';
import type { SkillRecord } from '../types/app';

interface SkillPickerProps {
  skills: SkillRecord[];
  pinnedSkillIds: string[];
  onTogglePinned: (skillId: string) => void;
  onUpdateSkill: (skill: SkillRecord, patch: Partial<Pick<SkillRecord, 'enabled' | 'always_active'>>) => Promise<void>;
  onOpenManage: () => void;
  align?: 'right' | 'left';
  direction?: 'down' | 'up';
  compact?: boolean;
}

export function SkillPicker({
  skills,
  pinnedSkillIds,
  onTogglePinned,
  onUpdateSkill,
  onOpenManage,
  align = 'right',
  direction = 'down',
  compact = false,
}: SkillPickerProps) {
  const [open, setOpen] = React.useState(false);
  const [busyId, setBusyId] = React.useState<string | null>(null);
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

  const enabledCount = skills.filter((s) => s.enabled).length;
  const pinnedCount = pinnedSkillIds.length;

  const handleToggle = async (
    sk: SkillRecord,
    patch: Partial<Pick<SkillRecord, 'enabled' | 'always_active'>>
  ) => {
    setBusyId(sk.id);
    try {
      await onUpdateSkill(sk, patch);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        title="เลือก / เปิด-ปิด Skills ให้ AI ใช้งาน"
        className={cn(
          'inline-flex items-center gap-1.5 rounded-full border font-medium transition-colors',
          compact ? 'h-7 px-2.5 text-[11px]' : 'h-9 px-3 text-xs',
          enabledCount > 0 || pinnedCount > 0
            ? 'border-sky-500/35 bg-sky-500/12 text-sky-300 hover:bg-sky-500/20'
            : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]'
        )}
      >
        <Sparkles className={compact ? 'size-3' : 'size-3.5'} />
        <span className={compact ? '' : 'hidden md:inline'}>
          {pinnedCount > 0
            ? `Skills (${enabledCount} · +${pinnedCount})`
            : enabledCount > 0
              ? `Skills (${enabledCount})`
              : 'Skills'}
        </span>
        <ChevronDown className="size-3 opacity-75" />
      </button>

      {open && (
        <div
          className={cn(
            'absolute z-40 w-80 overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] shadow-2xl',
            align === 'right' ? 'right-0' : 'left-0',
            direction === 'up' ? 'bottom-9' : 'top-11'
          )}
        >
          <div className="flex items-center justify-between border-b border-[var(--line)] px-3 py-2.5">
            <div>
              <div className="text-xs font-semibold text-[var(--text)]">เลือก Skills ของ AI</div>
              <div className="text-[10.5px] text-[var(--faint)]">
                เปิด/ปิด, สลับ Always-On หรือปักหมุดใช้เฉพาะข้อความนี้
              </div>
            </div>
          </div>

          <div className="max-h-72 overflow-y-auto p-2 space-y-1.5">
            {skills.length === 0 ? (
              <div className="px-2 py-4 text-center text-xs text-[var(--faint)]">
                ยังไม่มีสกิล — กดเพิ่มด้านล่าง
              </div>
            ) : (
              skills.map((sk) => {
                const isPinned = pinnedSkillIds.includes(sk.id);
                const isBusy = busyId === sk.id;
                return (
                  <div
                    key={sk.id}
                    className={cn(
                      'rounded-xl border px-2.5 py-2 transition-colors',
                      sk.enabled || isPinned
                        ? 'border-sky-500/25 bg-[var(--bg)]/80'
                        : 'border-[var(--line)] bg-[var(--bg)]/40 opacity-75'
                    )}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => handleToggle(sk, { enabled: !sk.enabled })}
                        className="flex min-w-0 flex-1 items-start gap-2 text-left"
                      >
                        <span
                          className={cn(
                            'mt-0.5 grid size-4 shrink-0 place-items-center rounded border transition-colors',
                            sk.enabled
                              ? 'border-emerald-400/60 bg-emerald-500/20 text-emerald-300'
                              : 'border-[var(--line-strong)] bg-transparent text-transparent'
                          )}
                        >
                          <Check className="size-3" strokeWidth={2.5} />
                        </span>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--text)]">
                              {sk.name}
                            </span>
                            {sk.enabled && sk.always_active && (
                              <span className="rounded bg-emerald-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-emerald-300">
                                Always-On
                              </span>
                            )}
                            {sk.enabled && !sk.always_active && (
                              <span className="rounded bg-sky-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-sky-300">
                                Auto
                              </span>
                            )}
                            {(sk.linked_skill_ids || []).length > 0 && (
                              <span
                                title={`เชื่อมกับ: ${(sk.linked_skill_ids || [])
                                  .map((lid) => skills.find((x) => x.id === lid)?.name || lid)
                                  .join(', ')}`}
                                className="inline-flex items-center gap-0.5 rounded bg-indigo-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-indigo-200"
                              >
                                <Link2 className="size-2.5" />
                                <span>+{(sk.linked_skill_ids || []).length}</span>
                              </span>
                            )}
                          </div>
                          {sk.description && (
                            <p className="mt-0.5 line-clamp-2 text-[10.5px] leading-snug text-[var(--faint)]">
                              {sk.description}
                            </p>
                          )}
                        </div>
                      </button>

                      <div className="flex shrink-0 items-center gap-1">
                        {sk.enabled && (
                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => handleToggle(sk, { always_active: !sk.always_active })}
                            title={
                              sk.always_active
                                ? 'สลับเป็น Auto (AI เรียกใช้เองเมื่อตรงงาน)'
                                : 'สลับเป็น Always-On (แนบทุกข้อความ)'
                            }
                            className={cn(
                              'grid size-6.5 place-items-center rounded-md border transition-colors',
                              sk.always_active
                                ? 'border-emerald-500/35 bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25'
                                : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:text-[var(--text)]'
                            )}
                          >
                            <Zap className="size-3" />
                          </button>
                        )}
                        {(!sk.enabled || !sk.always_active) && (
                          <button
                            type="button"
                            onClick={() => onTogglePinned(sk.id)}
                            title={
                              isPinned
                                ? 'ยกเลิกปักหมุดในข้อความถัดไป'
                                : 'ปักหมุดบังคับใช้สกิลนี้ในข้อความถัดไป'
                            }
                            className={cn(
                              'grid size-6.5 place-items-center rounded-md border transition-colors',
                              isPinned
                                ? 'border-amber-400/50 bg-amber-500/20 text-amber-300'
                                : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] hover:text-[var(--text)]'
                            )}
                          >
                            <Pin className="size-3" />
                          </button>
                        )}
                      </div>
                    </div>
                  </div>
                );
              })
            )}
          </div>

          <div className="border-t border-[var(--line)] p-2">
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenManage();
              }}
              className="flex w-full items-center justify-center gap-1.5 rounded-lg border border-dashed border-[var(--line-strong)] py-1.5 text-xs font-medium text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
            >
              <Settings2 className="size-3.5" />
              <span>จัดการ / เพิ่มหรือนำเข้า SKILL.md</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
