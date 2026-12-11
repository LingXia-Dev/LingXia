import { useLocal } from '@lingxia/view';

export const config = { title: 'Timers' };

// Standard timers on a device: a 100 ms interval records the gaps between its runs (about 1 s
// while the page is hidden), and every fourth run maps a GPU buffer, which settles hidden too.
export function render() {
  const runs = useLocal(0);
  const gaps = useLocal('');
  const timeout = useLocal('waiting');
  const maps = useLocal(0);
  const start = async () => {
    setTimeout(() => timeout.set('fired'), 50);
    const adapter = await navigator.gpu.requestAdapter();
    const device = adapter && await adapter.requestDevice({ label: 'timers' });
    const buffer = device?.createBuffer({ size: 16, usage: GPUBufferUsage.MAP_READ });
    let last = performance.now(), wall = Date.now(), mapping = false, n = 0;
    const recent: number[] = [];
    setInterval(() => {
      const now = performance.now();
      recent.push(Math.round(now - last));
      if (recent.length > 6) recent.shift();
      last = now;
      const at = Date.now();
      if (at - wall > 300) console.log(`TIMERS_GAP run ${n + 1} wall ${at - wall} perf ${recent[recent.length - 1]}`);
      wall = at;
      runs.set(++n);
      gaps.set(recent.join(' '));
      if (buffer && !mapping && n % 4 === 0) {
        mapping = true;
        buffer.mapAsync(GPUMapMode.READ).then(() => { buffer.unmap(); mapping = false; maps.set(m => m + 1); });
      }
    }, 100);
  };
  return (
    <page className="p-4 gap-3">
      <text className="text-xl font-bold">Timers</text>
      <button data-testid="start" onClick={start}><text>Start</text></button>
      <text data-testid="timeout">{`timeout ${timeout.value}`}</text>
      <text data-testid="runs">{`runs ${runs.value}`}</text>
      <text data-testid="gaps">{`gaps ${gaps.value}`}</text>
      <text data-testid="maps">{`maps ${maps.value}`}</text>
    </page>
  );
}
