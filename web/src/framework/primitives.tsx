import * as React from 'react';
import {
  Check,
  Copy,
  Download,
  FileCode2,
  FolderDown,
  Play,
  Terminal,
  WrapText,
} from 'lucide-react';

export function cn(...classes: Array<string | false | null | undefined>) {
  return classes.filter(Boolean).join(' ');
}

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger' | 'accent';
  size?: 'sm' | 'md';
}

export function Button({
  variant = 'secondary',
  size = 'md',
  className,
  type = 'button',
  ...props
}: ButtonProps) {
  const variantClasses: Record<NonNullable<ButtonProps['variant']>, string> = {
    primary:
      'bg-zinc-900 text-white border-zinc-900 hover:bg-zinc-800 dark:bg-zinc-100 dark:text-zinc-950 dark:border-zinc-100 dark:hover:bg-zinc-200',
    accent:
      'bg-sky-600 text-white border-sky-600 hover:bg-sky-700 dark:bg-sky-600 dark:border-sky-600 dark:hover:bg-sky-500',
    secondary:
      'bg-white text-zinc-800 border-zinc-200 hover:bg-zinc-50 hover:border-zinc-300 dark:bg-zinc-900 dark:text-zinc-200 dark:border-zinc-800 dark:hover:bg-zinc-800',
    ghost:
      'bg-transparent text-zinc-600 border-transparent hover:bg-zinc-100 hover:text-zinc-900 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100',
    danger:
      'bg-white text-red-700 border-red-200 hover:bg-red-50 dark:bg-red-950/30 dark:text-red-300 dark:border-red-900/60 dark:hover:bg-red-950/60',
  };

  const sizeClasses: Record<NonNullable<ButtonProps['size']>, string> = {
    sm: 'h-8 px-3 text-xs gap-1.5',
    md: 'h-9 px-3.5 text-sm gap-2',
  };

  return (
    <button
      type={type}
      className={cn(
        'inline-flex items-center justify-center rounded-lg border font-medium whitespace-nowrap shrink-0 transition-colors duration-150 disabled:opacity-50 disabled:pointer-events-none',
        variantClasses[variant],
        sizeClasses[size],
        className
      )}
      {...props}
    />
  );
}

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: React.ReactNode;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  className,
}: {
  options: SegmentedOption<T>[];
  value: T;
  onChange: (val: T) => void;
  ariaLabel: string;
  className?: string;
}) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className={cn(
        'inline-flex items-center gap-1 rounded-lg border border-zinc-200 bg-zinc-100/80 p-1 overflow-x-auto max-w-full no-scrollbar dark:border-zinc-800 dark:bg-zinc-900',
        className
      )}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(opt.value)}
            className={cn(
              'inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium whitespace-nowrap shrink-0 transition-all duration-150',
              active
                ? 'bg-white text-zinc-900 shadow-xs dark:bg-zinc-800 dark:text-white'
                : 'text-zinc-600 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
            )}
          >
            {opt.icon}
            <span>{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}

export function copyText(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    return navigator.clipboard.writeText(text).catch(() => fallbackCopy(text));
  }
  fallbackCopy(text);
  return Promise.resolve();
}

function fallbackCopy(text: string) {
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.style.position = 'fixed';
  ta.style.opacity = '0';
  document.body.appendChild(ta);
  ta.select();
  try {
    document.execCommand('copy');
  } catch {
    // ignore
  }
  document.body.removeChild(ta);
}

export interface CodeBlockProps {
  code: string;
  filename?: string;
  language?: string;
  showLineNumbers?: boolean;
  canRun?: boolean;
  onRun?: (code: string, filename: string) => void;
  hasWorkspace?: boolean;
  onSaveFile?: (code: string, filename: string, mode: 'workspace' | 'save_as') => void;
  className?: string;
}

function suggestFilenameFromCode(code: string, language: string, explicit?: string): string {
  if (explicit && explicit.trim()) return explicit.trim();
  const firstLine = code.split('\n')[0]?.trim() || '';
  const commentFile = /^--\s*([\w./-]+\.(?:luau?|txt|json|md))$/i.exec(firstLine);
  if (commentFile) return commentFile[1];
  const lang = language.toLowerCase();
  if (lang === 'lua' || lang === 'luau') return 'script.luau';
  if (lang === 'json') return 'config.json';
  if (lang === 'ts' || lang === 'typescript') return 'script.ts';
  if (lang === 'js' || lang === 'javascript') return 'script.js';
  if (lang === 'rs' || lang === 'rust') return 'main.rs';
  if (lang === 'py' || lang === 'python') return 'script.py';
  if (lang === 'md' || lang === 'markdown') return 'notes.md';
  return 'snippet.txt';
}

export function CodeBlock({
  code,
  filename,
  language = 'lua',
  showLineNumbers = true,
  canRun = false,
  onRun,
  hasWorkspace = false,
  onSaveFile,
  className,
}: CodeBlockProps) {
  const [copied, setCopied] = React.useState(false);
  const [wrapped, setWrapped] = React.useState(false);
  const [saveOpen, setSaveOpen] = React.useState(false);
  const [saveName, setSaveName] = React.useState(() =>
    suggestFilenameFromCode(code, language, filename)
  );
  const savePopoverRef = React.useRef<HTMLDivElement>(null);
  const lines = React.useMemo(() => code.replace(/\n$/, '').split('\n'), [code]);

  React.useEffect(() => {
    setSaveName(suggestFilenameFromCode(code, language, filename));
  }, [code, language, filename]);

  React.useEffect(() => {
    if (!saveOpen) return;
    const onDoc = (e: MouseEvent) => {
      if (savePopoverRef.current && !savePopoverRef.current.contains(e.target as Node)) {
        setSaveOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setSaveOpen(false);
    };
    window.addEventListener('mousedown', onDoc);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDoc);
      window.removeEventListener('keydown', onKey);
    };
  }, [saveOpen]);

  const label = filename || language || 'code';
  const isLua = /^(lua|luau)$/i.test(language) || /\.luau?$/i.test(label);

  const handleCopy = () => {
    copyText(code).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  };

  const handleDownload = () => {
    const blob = new Blob([code], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename || (isLua ? 'script.lua' : 'snippet.txt');
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  return (
    <div
      className={cn(
        'relative rounded-xl border border-zinc-200 bg-[#141417] text-zinc-100 dark:border-white/[0.08]',
        className
      )}
    >
      <div className="flex items-center justify-between gap-2 rounded-t-xl border-b border-zinc-800/80 bg-[#18181b] px-3.5 py-2">
        <div className="flex min-w-0 items-center gap-2">
          {language === 'bash' || language === 'sh' ? (
            <Terminal className="size-3.5 shrink-0 text-zinc-400" strokeWidth={1.75} />
          ) : (
            <FileCode2 className="size-3.5 shrink-0 text-zinc-400" strokeWidth={1.75} />
          )}
          <span className="truncate font-mono text-xs font-medium text-zinc-200">{label}</span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {isLua && onRun && (
            <button
              type="button"
              disabled={!canRun}
              onClick={() => onRun(code, filename || 'generated_script.lua')}
              title={canRun ? 'ส่งสคริปต์ไปรันใน Roblox' : 'ต้องเชื่อมต่อ Roblox ก่อนจึงจะรันได้'}
              className="inline-flex h-7 items-center gap-1 rounded-md border border-emerald-500/30 bg-emerald-500/15 px-2.5 text-[11px] font-medium text-emerald-300 transition-colors hover:bg-emerald-500/25 disabled:opacity-40 disabled:pointer-events-none"
            >
              <Play className="size-3" strokeWidth={2} />
              <span>รันใน Roblox</span>
            </button>
          )}
          {onSaveFile && (
            <div ref={savePopoverRef} className="relative">
              <button
                type="button"
                onClick={() => {
                  if (hasWorkspace) {
                    setSaveOpen((s) => !s);
                  } else {
                    onSaveFile(code, saveName || suggestFilenameFromCode(code, language, filename), 'save_as');
                  }
                }}
                title={
                  hasWorkspace
                    ? 'บันทึกลงไฟล์ในโฟลเดอร์ที่เชื่อม หรือเลือกที่เก็บเอง'
                    : 'บันทึกโค้ดนี้ลงไฟล์ในเครื่อง (Save As)'
                }
                className="inline-flex h-7 items-center gap-1 rounded-md border border-sky-500/30 bg-sky-500/15 px-2.5 text-[11px] font-medium text-sky-300 transition-colors hover:bg-sky-500/25"
              >
                <FolderDown className="size-3.5" strokeWidth={1.9} />
                <span>ลงไฟล์</span>
              </button>
              {saveOpen && (
                <div className="absolute right-0 top-8 z-40 w-64 rounded-xl border border-zinc-700 bg-[#18181f] p-2.5 shadow-2xl ring-1 ring-black/40 space-y-2">
                  <div className="text-[11px] font-medium text-zinc-300">ชื่อไฟล์ที่จะบันทึก</div>
                  <input
                    type="text"
                    value={saveName}
                    onChange={(e) => setSaveName(e.target.value)}
                    className="h-7 w-full rounded-md border border-zinc-700 bg-zinc-900 px-2 font-mono text-[11px] text-zinc-100 focus:border-sky-500 focus:outline-none"
                  />
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => {
                        onSaveFile(code, saveName.trim() || 'script.luau', 'workspace');
                        setSaveOpen(false);
                      }}
                      className="flex-1 rounded-md bg-sky-600 px-2 py-1 text-[11px] font-medium text-white hover:bg-sky-500"
                    >
                      ลงโฟลเดอร์ที่เชื่อม
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        onSaveFile(code, saveName.trim() || 'script.luau', 'save_as');
                        setSaveOpen(false);
                      }}
                      className="rounded-md border border-zinc-700 bg-zinc-800 px-2 py-1 text-[11px] text-zinc-200 hover:bg-zinc-700"
                    >
                      Save As...
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}
          <button
            type="button"
            onClick={() => setWrapped((w) => !w)}
            aria-pressed={wrapped}
            title="สลับตัดบรรทัด"
            className={cn(
              'grid size-7 place-items-center rounded-md transition-colors',
              wrapped ? 'bg-zinc-800 text-zinc-100' : 'text-zinc-400 hover:bg-zinc-800/80 hover:text-zinc-100'
            )}
          >
            <WrapText className="size-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={handleDownload}
            title="ดาวน์โหลดไฟล์"
            className="grid size-7 place-items-center rounded-md text-zinc-400 transition-colors hover:bg-zinc-800/80 hover:text-zinc-100"
          >
            <Download className="size-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={handleCopy}
            title={copied ? 'คัดลอกแล้ว' : 'คัดลอกโค้ด'}
            className={cn(
              'grid size-7 place-items-center rounded-md transition-colors',
              copied ? 'text-emerald-400' : 'text-zinc-400 hover:bg-zinc-800/80 hover:text-zinc-100'
            )}
          >
            {copied ? <Check className="size-3.5" strokeWidth={2} /> : <Copy className="size-3.5" strokeWidth={1.75} />}
          </button>
        </div>
      </div>

      <div className="max-h-[420px] overflow-x-auto overflow-y-auto rounded-b-xl py-3">
        <code
          className={cn(
            'block font-mono text-[12.5px] leading-[1.6]',
            wrapped ? 'whitespace-pre-wrap break-words' : 'whitespace-pre min-w-max'
          )}
        >
          {lines.map((line, index) => (
            <div key={index} className="flex px-3.5 hover:bg-white/[0.025]">
              {showLineNumbers && (
                <span
                  aria-hidden="true"
                  className="mr-4 w-7 shrink-0 select-none text-right tabular-nums text-zinc-600"
                >
                  {index + 1}
                </span>
              )}
              <span className="flex-1 text-zinc-200">{line || '\u00A0'}</span>
            </div>
          ))}
        </code>
      </div>
    </div>
  );
}

export function ResizeHandle({
  side,
  onResize,
  label,
}: {
  side: 'left' | 'right';
  onResize: (deltaX: number) => void;
  label: string;
}) {
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    let lastX = e.clientX;
    let rafId = 0;
    let pendingDx = 0;
    const flush = () => {
      rafId = 0;
      if (pendingDx !== 0) {
        const dx = pendingDx;
        pendingDx = 0;
        onResize(side === 'left' ? dx : -dx);
      }
    };
    const move = (ev: PointerEvent) => {
      pendingDx += ev.clientX - lastX;
      lastX = ev.clientX;
      if (!rafId) {
        rafId = window.requestAnimationFrame(flush);
      }
    };
    const up = () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        flush();
      }
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft') onResize(side === 'left' ? -16 : 16);
        if (e.key === 'ArrowRight') onResize(side === 'left' ? 16 : -16);
      }}
      className="hidden lg:block w-1 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-blue-500/40 focus-visible:bg-blue-500/60"
    />
  );
}
