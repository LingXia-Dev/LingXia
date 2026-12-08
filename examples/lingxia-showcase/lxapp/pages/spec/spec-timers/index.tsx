import '../../../theme/index.css';
import { useEvery, useLocal, useTimer } from '@lingxia/view';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specTimers' },
  orientation: 'auto',
} satisfies PageConfig;

export function render() {
  const copied = useTimer();
  const ticks = useLocal(0);
  const ticking = useLocal(true);
  const toast = useLocal(false);
  useEvery(1000, () => ticks.set(n => n + 1), { enabled: ticking.value });
  return (
    <page translate="no" data-testid="spec-timers" className="bg-canvas gap-4 p-6">
      <button data-testid="spec-timers-copy" onClick={() => copied.after(1500)} className="rounded-lg bg-surface-sunken px-4 py-2">
        <text>{copied.running ? 'Copied' : 'Copy'}</text>
      </button>
      <text data-testid="spec-timers-ticks" className="tabular-nums">{String(ticks.value)}</text>
      <button data-testid="spec-timers-pause" aria-pressed={!ticking.value} onClick={() => ticking.set(on => !on)} className="rounded-lg bg-surface-sunken px-4 py-2">
        <text>{ticking.value ? 'Pause' : 'Resume'}</text>
      </button>
      <button data-testid="spec-timers-toast-open" onClick={() => toast.set(true)} className="rounded-lg bg-surface-sunken px-4 py-2">
        <text>Show toast</text>
      </button>
      <popover id="spec-timers-toast" mode="manual" bind={toast} closeAfter={2000}
        data-testid="spec-timers-toast" className="rounded-lg bg-surface-overlay px-4 py-3 shadow-lg">
        <text>Saved</text>
      </popover>
    </page>
  );
}
