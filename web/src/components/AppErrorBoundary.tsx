import * as React from 'react';
import { AlertTriangle, RotateCcw } from 'lucide-react';

interface State {
  hasError: boolean;
  message: string;
}

export class AppErrorBoundary extends React.Component<
  { children: React.ReactNode },
  State
> {
  state: State = { hasError: false, message: '' };

  static getDerivedStateFromError(error: unknown): State {
    const msg =
      error instanceof Error
        ? `${error.name}: ${error.message}`
        : String(error || 'Unknown UI error');
    return { hasError: true, message: msg };
  }

  componentDidCatch(error: unknown) {
    console.error('[Ryzex DEX AI] Uncaught UI Error:', error);
  }

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    return (
      <div className="flex h-screen w-screen items-center justify-center bg-[#0f1012] p-6 text-zinc-100">
        <div className="w-full max-w-md rounded-2xl border border-rose-500/35 bg-[#181a1f] p-5 shadow-2xl space-y-4">
          <div className="flex items-start gap-3">
            <div className="grid size-10 shrink-0 place-items-center rounded-xl border border-rose-500/35 bg-rose-500/15 text-rose-300">
              <AlertTriangle className="size-5" />
            </div>
            <div className="min-w-0 flex-1">
              <h2 className="text-sm font-semibold text-white">
                หน้าจอเกิดข้อผิดพลาดชั่วคราว
              </h2>
              <p className="mt-1 text-xs text-zinc-400">
                ข้อมูลแชทและการตั้งค่าในฐานข้อมูลยังอยู่ครบ สามารถกดรีโหลดหน้าต่างได้ทันที
              </p>
            </div>
          </div>

          <div className="max-h-28 overflow-auto rounded-lg border border-zinc-800 bg-[#0f1012] p-2.5 font-mono text-[11px] text-rose-300">
            {this.state.message}
          </div>

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => this.setState({ hasError: false, message: '' })}
              className="rounded-lg border border-zinc-700 bg-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-700"
            >
              ลองกู้หน้าจอเดิม
            </button>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-sky-500"
            >
              <RotateCcw className="size-3.5" />
              <span>รีโหลดหน้าต่าง</span>
            </button>
          </div>
        </div>
      </div>
    );
  }
}
