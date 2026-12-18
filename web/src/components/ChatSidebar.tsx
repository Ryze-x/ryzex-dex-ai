import * as React from 'react';
import {
  Check,
  Moon,
  Pencil,
  Plus,
  Search,
  Settings2,
  Sun,
  Trash2,
  X,
} from 'lucide-react';
import { cn } from '../framework/primitives';
import { formatThaiShortDate } from '../lib/api';
import type { ChatSummary } from '../types/app';
import type { SettingsTab } from './SettingsModal';

interface ChatSidebarProps {
  chats: ChatSummary[];
  activeChatId: string | null;
  theme: 'dark' | 'light';
  width: number;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onRename: (id: string, title: string) => void;
  onRequestDelete: (chat: ChatSummary) => void;
  onOpenSettings: (tab?: SettingsTab) => void;
  onToggleTheme: () => void;
}

export function ChatSidebar({
  chats,
  activeChatId,
  theme,
  width,
  onSelect,
  onCreate,
  onRename,
  onRequestDelete,
  onOpenSettings,
  onToggleTheme,
}: ChatSidebarProps) {
  const [query, setQuery] = React.useState('');
  const [editingId, setEditingId] = React.useState<string | null>(null);
  const [draftTitle, setDraftTitle] = React.useState('');

  const filtered = React.useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return chats;
    return chats.filter((c) => {
      return (
        c.title.toLowerCase().includes(q) ||
        c.model.toLowerCase().includes(q) ||
        (c.player?.username || '').toLowerCase().includes(q) ||
        (c.player?.display_name || '').toLowerCase().includes(q) ||
        (c.game?.name || '').toLowerCase().includes(q)
      );
    });
  }, [chats, query]);

  const startEdit = (c: ChatSummary, e: React.MouseEvent) => {
    e.stopPropagation();
    setEditingId(c.id);
    setDraftTitle(c.title);
  };

  const commitEdit = (id: string) => {
    const clean = draftTitle.trim();
    if (clean) onRename(id, clean);
    setEditingId(null);
  };

  return (
    <aside
      style={{ width }}
      className="flex h-full shrink-0 flex-col border-r border-[var(--line)] bg-[var(--side-solid)] select-none"
    >
      {/* Header: แชท Roblox + ใหม่ */}
      <div className="flex items-center justify-between gap-2 px-3.5 pt-3.5 pb-2.5">
        <span className="text-[0.95rem] font-semibold tracking-tight text-[var(--text)]">
          แชท Roblox
        </span>
        <button
          type="button"
          onClick={onCreate}
          className="inline-flex h-8 items-center gap-1 rounded-full bg-zinc-900 px-3.5 text-xs font-semibold text-white transition-colors hover:bg-zinc-800 dark:bg-zinc-100 dark:text-zinc-950 dark:hover:bg-white"
        >
          <Plus className="size-3.5" strokeWidth={2.25} />
          <span>ใหม่</span>
        </button>
      </div>

      {/* Search */}
      <div className="px-3 pb-2.5">
        <div className="relative">
          <Search
            className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--faint)]"
            strokeWidth={1.75}
          />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="ค้นหาแชท..."
            className="h-8.5 w-full rounded-lg border border-[var(--line-strong)] bg-[var(--bg)] pl-8 pr-3 text-xs text-[var(--text)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>
      </div>

      {/* Chat list */}
      <div className="flex-1 space-y-2 overflow-y-auto px-3 pb-3">
        {filtered.map((chat) => {
          const active = chat.id === activeChatId;
          const isEditing = editingId === chat.id;
          const shortModel = chat.model
            ? chat.model.split('/').pop() || chat.model
            : chat.provider_id === 'opencode'
            ? 'OpenCode'
            : chat.provider_id;
          const playerTag = chat.player?.display_name
            ? `@${chat.player.display_name}`
            : chat.player?.username
            ? `@${chat.player.username}`
            : 'ยังไม่เชื่อม';

          return (
            <div
              key={chat.id}
              onClick={() => !isEditing && onSelect(chat.id)}
              className={cn(
                'group cursor-pointer rounded-xl border p-3 transition-colors',
                active
                  ? 'border-[var(--line-strong)] bg-[var(--panel-subtle)]'
                  : 'border-transparent bg-transparent hover:border-[var(--line)] hover:bg-[var(--card)]'
              )}
            >
              {isEditing ? (
                <div className="flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
                  <input
                    autoFocus
                    value={draftTitle}
                    onChange={(e) => setDraftTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') commitEdit(chat.id);
                      if (e.key === 'Escape') setEditingId(null);
                    }}
                    className="h-7 min-w-0 flex-1 rounded-md border border-[var(--line-strong)] bg-[var(--bg)] px-2 text-xs text-[var(--text)] focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => commitEdit(chat.id)}
                    className="grid size-7 place-items-center rounded-md text-emerald-400 hover:bg-white/[0.06]"
                  >
                    <Check className="size-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingId(null)}
                    className="grid size-7 place-items-center rounded-md text-[var(--muted)] hover:bg-white/[0.06]"
                  >
                    <X className="size-3.5" />
                  </button>
                </div>
              ) : (
                <>
                  <div className="truncate text-[0.84rem] font-semibold text-[var(--text)]">
                    {chat.title}
                  </div>
                  <div className="mt-0.5 truncate text-[11px] text-[var(--muted)]">
                    {shortModel} · {playerTag}
                  </div>
                  <div className="mt-1 flex items-center gap-1.5 text-[11px]">
                    <span
                      className={cn(
                        'font-medium',
                        chat.connected ? 'text-[var(--ok)]' : 'text-[var(--faint)]'
                      )}
                    >
                      {chat.connected ? 'เชื่อมต่อแล้ว' : 'รอเชื่อมต่อ'}
                    </span>
                    <span className="text-[var(--faint)]">·</span>
                    <span className="tabular-nums text-[var(--faint)]">
                      {formatThaiShortDate(chat.connected_at || chat.updated_at)}
                    </span>
                  </div>
                  <div className="mt-2.5 flex items-center gap-3 border-t border-[var(--line)] pt-2 text-[11px]">
                    <button
                      type="button"
                      onClick={(e) => startEdit(chat, e)}
                      className="inline-flex items-center gap-1 text-[var(--muted)] transition-colors hover:text-[var(--text)]"
                    >
                      <Pencil className="size-3" strokeWidth={1.75} />
                      <span>เปลี่ยนชื่อ</span>
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onRequestDelete(chat);
                      }}
                      className="inline-flex items-center gap-1 text-rose-400/90 transition-colors hover:text-rose-300"
                    >
                      <Trash2 className="size-3" strokeWidth={1.75} />
                      <span>ลบ</span>
                    </button>
                  </div>
                </>
              )}
            </div>
          );
        })}

        {filtered.length === 0 && (
          <div className="rounded-xl border border-dashed border-[var(--line-strong)] p-4 text-center text-xs text-[var(--faint)]">
            ไม่พบแชทที่ค้นหา
          </div>
        )}
      </div>

      {/* Footer note + quick settings */}
      <div className="border-t border-[var(--line)] p-3 space-y-2.5">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => onOpenSettings('providers')}
            className="flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] px-2.5 py-1.5 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--panel-subtle)]"
          >
            <Settings2 className="size-3.5" strokeWidth={1.75} />
            <span>ตั้งค่า AI / OpenCode</span>
          </button>
          <button
            type="button"
            onClick={onToggleTheme}
            title="สลับโหมดสี"
            className="grid size-8 place-items-center rounded-lg border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--muted)] transition-colors hover:bg-[var(--panel-subtle)] hover:text-[var(--text)]"
          >
            {theme === 'dark' ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
          </button>
        </div>
        <p className="text-[11px] leading-relaxed text-[var(--faint)]">
          หนึ่งแชทเชื่อมต่อ Roblox ได้หนึ่งบัญชี — แชทอื่นแยกข้อมูลกันโดยสมบูรณ์
        </p>
      </div>
    </aside>
  );
}
