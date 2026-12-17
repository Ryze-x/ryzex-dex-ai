import type { SseEnvelope } from '../types/app';

export function getAppToken(): string {
  const meta = document.querySelector('meta[name="app-token"]');
  return meta?.getAttribute('content')?.trim() || '';
}

export async function apiFetch<T>(
  path: string,
  options: RequestInit = {}
): Promise<T> {
  const token = getAppToken();
  const headers = new Headers(options.headers || {});
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  if (options.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  const resp = await fetch(path, { ...options, headers });
  const text = await resp.text();
  let parsed: unknown = {};
  if (text) {
    try {
      parsed = JSON.parse(text);
    } catch {
      parsed = { error: text };
    }
  }
  if (!resp.ok) {
    const errMsg =
      typeof parsed === 'object' && parsed && 'error' in parsed
        ? String((parsed as { error?: unknown }).error)
        : `HTTP ${resp.status}`;
    throw new Error(errMsg);
  }
  return parsed as T;
}

export function subscribeEvents(
  onEvent: (env: SseEnvelope) => void,
  onReconnect?: () => void
): () => void {
  const token = getAppToken();
  const url = token
    ? `/api/events?token=${encodeURIComponent(token)}`
    : '/api/events';
  const es = new EventSource(url);
  let hadError = false;
  es.onerror = () => {
    hadError = true;
  };
  es.onopen = () => {
    if (hadError) {
      hadError = false;
      onReconnect?.();
    }
  };
  const eventTypes = [
    'chat_created',
    'chat_updated',
    'chat_deleted',
    'heartbeat',
    'snapshot_updated',
    'command_updated',
    'message_created',
    'ai_start',
    'ai_status',
    'ai_plan',
    'ai_reset_stream',
    'ai_delta',
    'ai_tool_call',
    'ai_tool_result',
    'ai_done',
    'ai_error',
    'banner',
    'resync',
  ];
  for (const name of eventTypes) {
    es.addEventListener(name, (ev) => {
      try {
        const parsed = JSON.parse((ev as MessageEvent).data) as SseEnvelope;
        onEvent(parsed);
      } catch {
        // ignore malformed sse
      }
    });
  }
  return () => es.close();
}

const THAI_MONTHS = [
  'ม.ค.', 'ก.พ.', 'มี.ค.', 'เม.ย.', 'พ.ค.', 'มิ.ย.',
  'ก.ค.', 'ส.ค.', 'ก.ย.', 'ต.ค.', 'พ.ย.', 'ธ.ค.',
];

export function formatThaiShortDate(iso?: string | null): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '—';
  const day = d.getDate();
  const mon = THAI_MONTHS[d.getMonth()];
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  return `${day} ${mon} ${hh}:${mm}`;
}

export function formatClockTime(iso?: string | null): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '—';
  return d.toLocaleTimeString('th-TH', { hour12: false });
}

export function formatRelativeHeartbeat(iso?: string | null, nowMs = Date.now()): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '—';
  const diffSec = Math.max(0, Math.floor((nowMs - d.getTime()) / 1000));
  if (diffSec < 3) return 'เมื่อสักครู่';
  if (diffSec < 60) return `${diffSec} วินาทีที่แล้ว`;
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins} นาทีที่แล้ว`;
  const hrs = Math.floor(mins / 60);
  return `${hrs} ชม. ที่แล้ว`;
}
