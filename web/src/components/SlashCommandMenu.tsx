import * as React from 'react';
import {
  Flame,
  Layers,
  Link2,
  Pin,
  RefreshCw,
  Slash,
  Sparkles,
  Zap,
} from 'lucide-react';
import { cn } from '../framework/primitives';
import type { SkillRecord } from '../types/app';

export type SlashItem =
  | {
      kind: 'command';
      id: 'compact' | 'rescan';
      slug: string;
      title: string;
      description: string;
      disabled?: boolean;
    }
  | {
      kind: 'skill';
      id: string;
      slug: string;
      title: string;
      description: string;
      skill: SkillRecord;
      linkedNames: string[];
      isPinned: boolean;
    };

export function toSkillSlug(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/[\s_]+/g, '-');
}

export function extractSlashToken(
  text: string
): { query: string; startIndex: number } | null {
  const m = /(?:^|\s)(\/([^\s]*))$/.exec(text);
  if (!m) return null;
  const fullToken = m[1];
  const query = m[2] ?? '';
  const startIndex = text.length - fullToken.length;
  return { query, startIndex };
}

export function buildSlashItems(
  skills: SkillRecord[],
  pinnedSkillIds: string[],
  rawQuery: string,
  connected: boolean
): SlashItem[] {
  const q = rawQuery.trim().toLowerCase();

  const commands: SlashItem[] = [
    {
      kind: 'command',
      id: 'compact',
      slug: 'compact',
      title: '/compact',
      description:
        'บีบอัดบริบทแชท สรุปประวัติเก่าเพื่อลด Token และลดอาการหลุด (พิมพ์ /compact <โฟกัส> ได้)',
    },
    {
      kind: 'command',
      id: 'rescan',
      slug: 'rescan',
      title: '/rescan',
      description: connected
        ? 'สั่งสแกน Roblox DataModel ล่าสุดเข้าสู่ DEX ทันที'
        : 'สั่งสแกน Roblox DataModel ใหม่ (ต้องเชื่อมต่อ Roblox ก่อน)',
      disabled: !connected,
    },
  ];

  const skillItems: SlashItem[] = skills.map((sk) => {
    const slug = toSkillSlug(sk.name);
    const linkedNames = (sk.linked_skill_ids || [])
      .map((lid) => skills.find((x) => x.id === lid)?.name)
      .filter((n): n is string => Boolean(n));
    return {
      kind: 'skill',
      id: sk.id,
      slug,
      title: `/${slug}`,
      description: sk.description?.trim() || 'เรียกใช้สกิลนี้กับข้อความที่กำลังจะส่ง',
      skill: sk,
      linkedNames,
      isPinned: pinnedSkillIds.includes(sk.id),
    };
  });

  const all = [...commands, ...skillItems];
  if (!q) return all;

  return all.filter((item) => {
    const hay = `${item.slug} ${item.title} ${item.description}`.toLowerCase();
    return hay.includes(q);
  });
}

interface SlashCommandMenuProps {
  items: SlashItem[];
  selectedIndex: number;
  query: string;
  onSelect: (item: SlashItem, viaTab?: boolean) => void;
  onHoverIndex: (idx: number) => void;
}

export function SlashCommandMenu({
  items,
  selectedIndex,
  query,
  onSelect,
  onHoverIndex,
}: SlashCommandMenuProps) {
  const activeRef = React.useRef<HTMLButtonElement | null>(null);

  React.useEffect(() => {
    activeRef.current?.scrollIntoView({ block: 'nearest' });
  }, [selectedIndex]);

  const commandItems = items
    .map((item, idx) => ({ item, idx }))
    .filter((x) => x.item.kind === 'command');
  const skillItems = items
    .map((item, idx) => ({ item, idx }))
    .filter((x) => x.item.kind === 'skill');

  return (
    <div className="absolute bottom-full left-0 right-0 z-40 mb-2 overflow-hidden rounded-2xl border border-[var(--line-strong)] bg-[var(--panel)] shadow-2xl">
      <div className="flex items-center justify-between border-b border-[var(--line)] px-3 py-2 text-[11px]">
        <div className="flex items-center gap-1.5 font-medium text-[var(--text)]">
          <Slash className="size-3.5 text-sky-400" />
          <span>คำสั่งลัด &amp; Skills</span>
          {query && (
            <span className="rounded bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-sky-300">
              /{query}
            </span>
          )}
        </div>
        <span className="text-[10px] text-[var(--faint)]">
          ↑↓ เลือก · Enter/Tab ใช้ · Esc ปิด
        </span>
      </div>

      {items.length === 0 ? (
        <div className="px-3.5 py-4 text-center text-xs text-[var(--faint)]">
          ไม่พบคำสั่งหรือสกิลที่ตรงกับ <span className="font-mono text-[var(--muted)]">/{query}</span>
        </div>
      ) : (
        <div className="max-h-72 overflow-y-auto p-1.5 space-y-2">
          {commandItems.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--faint)]">
                คำสั่งระบบ
              </div>
              <div className="space-y-0.5">
                {commandItems.map(({ item, idx }) => {
                  if (item.kind !== 'command') return null;
                  const active = idx === selectedIndex;
                  return (
                    <button
                      key={item.id}
                      ref={active ? activeRef : null}
                      type="button"
                      disabled={item.disabled}
                      onMouseEnter={() => onHoverIndex(idx)}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        if (!item.disabled) onSelect(item, false);
                      }}
                      className={cn(
                        'flex w-full items-start gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors disabled:opacity-45',
                        active
                          ? 'bg-sky-500/18 text-[var(--text)] ring-1 ring-sky-500/35'
                          : 'text-[var(--text)]/90 hover:bg-[var(--panel-subtle)]'
                      )}
                    >
                      <span className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-lg bg-violet-500/15 text-violet-300">
                        {item.id === 'compact' ? (
                          <Layers className="size-3.5" />
                        ) : (
                          <RefreshCw className="size-3.5" />
                        )}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="font-mono text-xs font-semibold text-violet-300">
                            {item.title}
                          </span>
                          <span className="rounded bg-violet-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-violet-300">
                            CMD
                          </span>
                        </div>
                        <p className="mt-0.5 truncate text-[11px] text-[var(--muted)]">
                          {item.description}
                        </p>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {skillItems.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--faint)]">
                Skills ({skillItems.length})
              </div>
              <div className="space-y-0.5">
                {skillItems.map(({ item, idx }) => {
                  if (item.kind !== 'skill') return null;
                  const active = idx === selectedIndex;
                  const isGrill = item.slug === 'grill-me';
                  return (
                    <button
                      key={item.id}
                      ref={active ? activeRef : null}
                      type="button"
                      onMouseEnter={() => onHoverIndex(idx)}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        onSelect(item, false);
                      }}
                      className={cn(
                        'flex w-full items-start gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors',
                        active
                          ? 'bg-sky-500/18 text-[var(--text)] ring-1 ring-sky-500/35'
                          : 'text-[var(--text)]/90 hover:bg-[var(--panel-subtle)]'
                      )}
                    >
                      <span
                        className={cn(
                          'mt-0.5 grid size-6 shrink-0 place-items-center rounded-lg',
                          isGrill
                            ? 'bg-amber-500/15 text-amber-300'
                            : 'bg-sky-500/15 text-sky-300'
                        )}
                      >
                        {isGrill ? (
                          <Flame className="size-3.5" />
                        ) : (
                          <Sparkles className="size-3.5" />
                        )}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-mono text-xs font-semibold text-sky-300">
                            {item.title}
                          </span>
                          {item.skill.enabled && item.skill.always_active && (
                            <span className="inline-flex items-center gap-0.5 rounded bg-emerald-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-emerald-300">
                              <Zap className="size-2.5" />
                              Always-On
                            </span>
                          )}
                          {item.skill.enabled && !item.skill.always_active && (
                            <span className="rounded bg-sky-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-sky-300">
                              Auto
                            </span>
                          )}
                          {!item.skill.enabled && (
                            <span className="rounded bg-zinc-500/20 px-1.5 py-0.2 text-[9.5px] font-medium text-zinc-400">
                              Off (เลือกเพื่อใช้รอบนี้)
                            </span>
                          )}
                          {item.linkedNames.length > 0 && (
                            <span className="inline-flex items-center gap-0.5 rounded bg-indigo-500/15 px-1.5 py-0.2 font-mono text-[9.5px] font-medium text-indigo-200">
                              <Link2 className="size-2.5" />
                              <span>{item.linkedNames.join(', ')}</span>
                            </span>
                          )}
                          {item.isPinned && (
                            <span className="inline-flex items-center gap-0.5 rounded bg-amber-500/15 px-1.5 py-0.2 text-[9.5px] font-medium text-amber-300">
                              <Pin className="size-2.5" />
                              Pinned
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 truncate text-[11px] text-[var(--muted)]">
                          {item.description}
                        </p>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
