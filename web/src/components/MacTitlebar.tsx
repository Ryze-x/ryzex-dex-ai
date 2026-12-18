import * as React from 'react';
import { Minus, Plus, X } from 'lucide-react';

declare global {
  interface Window {
    ipc?: {
      postMessage: (msg: string) => void;
    };
  }
}

function sendWinIpc(msg: string) {
  window.ipc?.postMessage(msg);
}

export function MacTitlebar({
  title,
  connected,
  serverPort,
  opencodeVersion,
}: {
  title: string;
  connected: boolean;
  serverPort: number;
  opencodeVersion?: string;
}) {
  const onDragMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button')) return;
    if (e.detail === 2) {
      sendWinIpc('win:maximize');
      return;
    }
    sendWinIpc('win:drag');
  };

  return (
    <>
      <div
        onMouseDown={onDragMouseDown}
        className="relative z-20 flex h-9 shrink-0 items-center justify-between border-b border-[var(--line)] bg-[var(--side-solid)] px-3.5 select-none"
      >
        {/* macOS Traffic Lights */}
        <div className="group flex items-center gap-2">
          <button
            type="button"
            aria-label="ปิดโปรแกรม"
            title="ปิดโปรแกรม"
            onClick={() => sendWinIpc('win:close')}
            className="grid size-3.5 place-items-center rounded-full border border-[#e0443e] bg-[#ff5f57] text-[#4d0000] transition-transform active:scale-90"
          >
            <X className="size-2.5 opacity-0 transition-opacity group-hover:opacity-100" strokeWidth={3} />
          </button>
          <button
            type="button"
            aria-label="ย่อหน้าต่าง"
            title="ย่อหน้าต่าง"
            onClick={() => sendWinIpc('win:minimize')}
            className="grid size-3.5 place-items-center rounded-full border border-[#dea123] bg-[#febc2e] text-[#664100] transition-transform active:scale-90"
          >
            <Minus className="size-2.5 opacity-0 transition-opacity group-hover:opacity-100" strokeWidth={3} />
          </button>
          <button
            type="button"
            aria-label="ขยายเต็มจอ / คืนขนาด"
            title="ขยายเต็มจอ / คืนขนาด"
            onClick={() => sendWinIpc('win:maximize')}
            className="grid size-3.5 place-items-center rounded-full border border-[#1aab29] bg-[#28c840] text-[#004d0a] transition-transform active:scale-90"
          >
            <Plus className="size-2.5 opacity-0 transition-opacity group-hover:opacity-100" strokeWidth={3} />
          </button>
        </div>

        {/* Center Draggable Title */}
        <div className="pointer-events-none absolute left-1/2 top-1/2 flex -translate-x-1/2 -translate-y-1/2 items-center gap-2 text-xs font-medium text-[var(--muted)]">
          <span
            className={
              connected
                ? 'size-2 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(74,222,128,0.65)]'
                : 'size-2 rounded-full bg-zinc-500'
            }
          />
          <span className="max-w-[320px] truncate text-[var(--text)]/90">{title}</span>
        </div>

        {/* Right subtle status */}
        <div className="pointer-events-none flex items-center gap-2 font-mono text-[10.5px] text-[var(--faint)]">
          {opencodeVersion && <span className="hidden sm:inline">OpenCode v{opencodeVersion}</span>}
          <span>127.0.0.1:{serverPort}</span>
        </div>
      </div>

      {/* Invisible Edge Resize Handles for frameless windowed mode */}
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:North')}
        className="fixed inset-x-2 top-0 z-40 h-1 cursor-n-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:South')}
        className="fixed inset-x-2 bottom-0 z-40 h-1 cursor-s-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:West')}
        className="fixed inset-y-2 left-0 z-40 w-1 cursor-w-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:East')}
        className="fixed inset-y-2 right-0 z-40 w-1 cursor-e-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:NorthWest')}
        className="fixed left-0 top-0 z-40 size-2 cursor-nw-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:NorthEast')}
        className="fixed right-0 top-0 z-40 size-2 cursor-ne-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:SouthWest')}
        className="fixed bottom-0 left-0 z-40 size-2 cursor-sw-resize"
      />
      <div
        onMouseDown={(e) => e.button === 0 && sendWinIpc('win:resize:SouthEast')}
        className="fixed bottom-0 right-0 z-40 size-2 cursor-se-resize"
      />
    </>
  );
}
