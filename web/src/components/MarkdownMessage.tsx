import * as React from 'react';
import { ArrowUpRight } from 'lucide-react';
import { CodeBlock, cn } from '../framework/primitives';

export interface MessageActionChip {
  label: string;
  prompt: string;
}

export function extractActionChips(source: string): {
  cleanedContent: string;
  actions: MessageActionChip[];
} {
  const actions: MessageActionChip[] = [];
  const seen = new Set<string>();
  let inFence = false;
  const keptLines: string[] = [];

  for (const line of (source || '').replace(/\r\n/g, '\n').split('\n')) {
    const trimmed = line.trim();
    if (trimmed.startsWith('```')) {
      inFence = !inFence;
      keptLines.push(line);
      continue;
    }
    if (!inFence) {
      let matchedOnLine = false;
      let stripped = line.replace(/\[\[action:([^|\]]+)\|([^\]]+)\]\]/g, (_m, rawLabel, rawPrompt) => {
        matchedOnLine = true;
        const label = String(rawLabel || '').trim();
        const prompt = String(rawPrompt || '').trim();
        if (label && prompt && !seen.has(prompt)) {
          seen.add(prompt);
          actions.push({ label, prompt });
        }
        return '';
      });
      // Hide incomplete trailing `[[action:...` while streaming
      const partialIdx = stripped.indexOf('[[action:');
      if (partialIdx !== -1) {
        matchedOnLine = true;
        stripped = stripped.slice(0, partialIdx);
      }
      if (matchedOnLine && stripped.replace(/^[-*\s]+/, '') === '') {
        continue;
      }
      keptLines.push(stripped);
      continue;
    }
    keptLines.push(line);
  }

  return {
    cleanedContent: keptLines.join('\n').trimEnd(),
    actions: actions.slice(0, 6),
  };
}

type ParsedBlock =
  | { type: 'heading'; level: 1 | 2 | 3; text: string }
  | { type: 'code'; language: string; code: string }
  | { type: 'table'; headers: string[]; rows: string[][] }
  | { type: 'blockquote'; lines: string[] }
  | { type: 'ul'; items: string[] }
  | { type: 'ol'; items: string[] }
  | { type: 'hr' }
  | { type: 'paragraph'; text: string };

function splitTableRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes('|') || !trimmed.includes('-')) return false;
  return /^\|?(\s*:?-{2,}:?\s*\|)+\s*:?-{2,}:?\s*\|?$/.test(trimmed);
}

function parseBlocks(source: string): ParsedBlock[] {
  const lines = source.replace(/\r\n/g, '\n').split('\n');
  const blocks: ParsedBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed) {
      i += 1;
      continue;
    }

    if (trimmed.startsWith('```')) {
      const language = trimmed.slice(3).trim() || 'text';
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push({ type: 'code', language, code: codeLines.join('\n') });
      continue;
    }

    if (/^(-{3,}|\*{3,})$/.test(trimmed)) {
      blocks.push({ type: 'hr' });
      i += 1;
      continue;
    }

    const headingMatch = /^(#{1,6})\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      const level = Math.min(headingMatch[1].length, 3) as 1 | 2 | 3;
      blocks.push({ type: 'heading', level, text: headingMatch[2] });
      i += 1;
      continue;
    }

    if (trimmed.startsWith('>')) {
      const q: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        q.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      blocks.push({ type: 'blockquote', lines: q });
      continue;
    }

    if (/^[-*]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*]\s+/, ''));
        i += 1;
      }
      blocks.push({ type: 'ul', items });
      continue;
    }

    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ''));
        i += 1;
      }
      blocks.push({ type: 'ol', items });
      continue;
    }

    if (
      trimmed.includes('|') &&
      i + 1 < lines.length &&
      isTableSeparator(lines[i + 1])
    ) {
      const headers = splitTableRow(trimmed);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length) {
        const rowTrimmed = lines[i].trim();
        if (!rowTrimmed || !rowTrimmed.includes('|')) break;
        rows.push(splitTableRow(rowTrimmed));
        i += 1;
      }
      blocks.push({ type: 'table', headers, rows });
      continue;
    }

    const para: string[] = [];
    while (i < lines.length) {
      const ct = lines[i].trim();
      if (
        !ct ||
        ct.startsWith('```') ||
        /^#{1,6}\s+/.test(ct) ||
        ct.startsWith('>') ||
        /^[-*]\s+/.test(ct) ||
        /^\d+\.\s+/.test(ct) ||
        /^(-{3,}|\*{3,})$/.test(ct) ||
        (ct.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
      ) {
        break;
      }
      para.push(lines[i]);
      i += 1;
    }
    if (para.length > 0) {
      blocks.push({ type: 'paragraph', text: para.join('\n') });
    } else {
      i += 1;
    }
  }
  return blocks;
}

function renderInline(text: string): React.ReactNode {
  const regex = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g;
  const parts = text.split(regex);
  return parts.map((seg, idx) => {
    if (!seg) return null;
    if (seg.startsWith('`') && seg.endsWith('`') && seg.length > 2) {
      return (
        <code
          key={idx}
          className="mx-0.5 break-all rounded-md border border-zinc-200/80 bg-zinc-100 px-1.5 py-0.5 font-mono text-[0.82rem] text-zinc-900 dark:border-white/[0.08] dark:bg-[#1a1a21] dark:text-sky-300"
        >
          {seg.slice(1, -1)}
        </code>
      );
    }
    if (seg.startsWith('**') && seg.endsWith('**') && seg.length > 4) {
      return (
        <strong key={idx} className="font-semibold text-zinc-950 dark:text-white">
          {seg.slice(2, -2)}
        </strong>
      );
    }
    if (seg.startsWith('*') && seg.endsWith('*') && seg.length > 2) {
      return (
        <em key={idx} className="italic text-zinc-600 dark:text-zinc-300">
          {seg.slice(1, -1)}
        </em>
      );
    }
    return <React.Fragment key={idx}>{seg}</React.Fragment>;
  });
}

export function MarkdownMessage({
  content,
  canRunLua = false,
  onRunLua,
  hasWorkspace = false,
  onSaveFile,
  onActionClick,
  className,
}: {
  content: string;
  canRunLua?: boolean;
  onRunLua?: (code: string, filename: string) => void;
  hasWorkspace?: boolean;
  onSaveFile?: (code: string, filename: string, mode: 'workspace' | 'save_as') => void;
  onActionClick?: (prompt: string) => void;
  className?: string;
}) {
  const { cleanedContent, actions } = React.useMemo(
    () => extractActionChips(content || ''),
    [content]
  );
  const blocks = React.useMemo(() => parseBlocks(cleanedContent), [cleanedContent]);

  return (
    <div className={cn('space-y-3 text-[0.92rem] leading-[1.6] text-zinc-900 dark:text-zinc-100', className)}>
      {blocks.map((block, idx) => {
        switch (block.type) {
          case 'heading':
            if (block.level === 1) {
              return (
                <h3 key={idx} className="text-base font-semibold text-zinc-950 dark:text-white">
                  {renderInline(block.text)}
                </h3>
              );
            }
            if (block.level === 2) {
              return (
                <h4 key={idx} className="text-[0.95rem] font-semibold text-zinc-900 dark:text-zinc-100">
                  {renderInline(block.text)}
                </h4>
              );
            }
            return (
              <h5 key={idx} className="text-sm font-semibold text-zinc-800 dark:text-zinc-200">
                {renderInline(block.text)}
              </h5>
            );
          case 'code':
            return (
              <CodeBlock
                key={idx}
                code={block.code}
                language={block.language}
                canRun={canRunLua}
                onRun={onRunLua}
                hasWorkspace={hasWorkspace}
                onSaveFile={onSaveFile}
              />
            );
          case 'table':
            return (
              <div
                key={idx}
                className="overflow-x-auto rounded-xl border border-zinc-200/80 dark:border-white/[0.08]"
              >
                <table className="w-full border-collapse text-left text-xs">
                  <thead>
                    <tr className="border-b border-zinc-200/80 bg-zinc-100/80 dark:border-white/[0.08] dark:bg-white/[0.03]">
                      {block.headers.map((h, hi) => (
                        <th
                          key={hi}
                          className="px-3 py-2 font-semibold text-zinc-900 dark:text-zinc-100"
                        >
                          {renderInline(h)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-zinc-200/60 dark:divide-white/[0.06]">
                    {block.rows.map((row, ri) => (
                      <tr key={ri} className="hover:bg-zinc-50/70 dark:hover:bg-white/[0.02]">
                        {block.headers.map((_, ci) => (
                          <td key={ci} className="px-3 py-1.5 text-zinc-700 dark:text-zinc-300">
                            {renderInline(row[ci] ?? '')}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case 'blockquote':
            return (
              <blockquote
                key={idx}
                className="border-l-2 border-zinc-300 pl-3 text-xs italic text-zinc-600 dark:border-zinc-700 dark:text-zinc-400"
              >
                {block.lines.map((l, i) => (
                  <p key={i}>{renderInline(l)}</p>
                ))}
              </blockquote>
            );
          case 'ul':
            return (
              <ul key={idx} className="list-disc space-y-1.5 pl-5 text-zinc-800 dark:text-zinc-200">
                {block.items.map((it, i) => (
                  <li key={i}>{renderInline(it)}</li>
                ))}
              </ul>
            );
          case 'ol':
            return (
              <ol key={idx} className="list-decimal space-y-1.5 pl-5 text-zinc-800 dark:text-zinc-200">
                {block.items.map((it, i) => (
                  <li key={i}>{renderInline(it)}</li>
                ))}
              </ol>
            );
          case 'hr':
            return <hr key={idx} className="border-zinc-200/80 dark:border-white/[0.08]" />;
          default:
            return (
              <p key={idx} className="whitespace-pre-wrap">
                {renderInline(block.text)}
              </p>
            );
        }
      })}
      {actions.length > 0 && onActionClick && (
        <div className="flex flex-wrap items-center gap-2 border-t border-zinc-200/70 pt-2.5 dark:border-white/[0.08]">
          {actions.map((act) => (
            <button
              key={`${act.label}:${act.prompt}`}
              type="button"
              onClick={() => onActionClick(act.prompt)}
              title={act.prompt}
              className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1.5 text-xs font-medium text-sky-300 transition-colors hover:border-sky-400/55 hover:bg-sky-500/20 hover:text-white"
            >
              <span>{act.label}</span>
              <ArrowUpRight className="size-3.5 shrink-0 opacity-80" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
