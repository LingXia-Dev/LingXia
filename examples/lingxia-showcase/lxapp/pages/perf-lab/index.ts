import { definePage, lx } from '@lingxia/logic';

export type PerfScene = 'list' | 'data' | 'state' | 'animation' | 'fill' | 'text' | 'touch' | 'transition' | 'images';
/** One Logic-owned record of the state scene. */
interface PerfRow { id: number; title: string; note: string; count: number; done: boolean }
interface PerfData {
  /** The scene a run drives, or '' between runs. */
  running: PerfScene | '';
  /** Ticks since the run started, about one per display frame. */
  tick: number;
  /** Flips every 600 ms during an animation run. */
  phase: boolean;
  /** The state scene's records, empty otherwise. */
  rows: PerfRow[];
  /** The bridge benchmark's write payload; null otherwise. */
  record?: Record<string, string | number> | null;
}
export interface DriveRequest { scene: PerfScene; ms: number; count: number }
interface BenchRequest { writes: number; requests: number; calls: number }
/**
 * `updateUs`: Logic time of one unawaited `page.update` of a 20-field record, µs.
 * `requestsSkipped`: why no `ui.*` requests ran (mobile shows toasts natively, not in the View).
 */
interface BenchResult { updateUs: number; requestsSkipped?: string }

const sleep = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));
const initialData: PerfData = { running: '', tick: 0, phase: false, rows: [] };

// Drivers for the workloads; the View measures the frames they cause. `drive` returns at
// once so the caller can measure while the scene runs.
export default definePage({
  data: initialData,
  setup(page) {
    const actions = {
      /** Start driving `scene` for `ms`; returns at once. */
      drive(request: DriveRequest) {
        void actions.run(request);
      },
      /** Answers at once with the current tick: an action reply racing a running scene's writes. */
      ping() {
        return page.data.tick;
      },
      // Latencies are read from the runtime's bridge probes (`lxdev logs --grep bridge-probe`).
      async bench({ writes, requests, calls }: BenchRequest): Promise<BenchResult> {
        for (let tick = 1; tick <= writes; tick++) {
          page.update(d => { d.tick = tick; });
          await page.flush();
        }
        // Only desktop answers `ui.*` in the View; mobile shows toasts natively.
        const os = lx.device.info.os;
        const viewUi = os === 'macos' || os === 'windows';
        if (viewUi) {
          // A toast is posted in the background; spacing keeps one request in flight at a time.
          for (let i = 0; i < requests; i++) {
            lx.ui.toast('bench', { durationMs: 1 });
            await sleep(16);
          }
        }
        const record = Object.fromEntries(Array.from({ length: 20 }, (_, i) => [`field${i}`, `value ${i}`]));
        const started = Date.now();
        for (let i = 0; i < calls; i++) page.update(d => { d.record = { ...record, field0: i }; });
        const updateUs = ((Date.now() - started) * 1000) / Math.max(1, calls);
        await page.flush();
        page.update(d => { d.record = null; });
        return viewUi ? { updateUs } : { updateUs, requestsSkipped: `${os} answers ui.* natively, not in the View` };
      },
      async run({ scene, ms, count }: DriveRequest) {
        const until = Date.now() + ms;
        page.update(d => {
          d.running = scene;
          d.tick = 0;
          d.phase = false;
        });
        try {
          if (scene === 'transition') {
            while (Date.now() < until) {
              await lx.nav.go({ page: 'perf-target', params: { rows: String(count) } });
              await sleep(400);
              await lx.nav.back();
              await sleep(400);
            }
          } else if (scene === 'animation') {
            for (let phase = true; Date.now() < until; phase = !phase) {
              page.update(d => { d.phase = phase; });
              await sleep(600);
            }
          } else if (scene === 'state') {
            // A Logic-owned list of records: one record changes per tick, the rest stays.
            const rows: PerfRow[] = Array.from({ length: count }, (_, id) => ({
              id, title: `Record ${id + 1}`, note: 'A second line of text kept in Logic data', count: 0, done: false,
            }));
            page.update(d => { d.rows = rows; });
            await page.flush();
            for (let tick = 1; Date.now() < until; tick++) {
              const row = (tick * 7) % count;
              page.update(d => { d.tick = tick; });
              page.update(d => { d['rows'][row]['count'] = tick; });
              page.update(d => { d['rows'][row]['done'] = tick % 2 === 0; });
              await page.flush();
            }
          } else if (scene === 'data' || scene === 'images' || scene === 'text') {
            // A GPU page can acknowledge a write as soon as its frame is queued for vsync.
            // Multiple presents can therefore share a tick.
            for (let tick = 1; Date.now() < until; tick++) {
              page.update(d => { d.tick = tick; });
              await page.flush();
            }
          } else {
            // List glides natively, fill animates on its own and touch waits for a finger.
            await sleep(ms);
          }
        } finally {
          page.update(d => {
            d.running = '';
            d.phase = false;
            d.rows = [];
          });
        }
      },
    };
    return {
      actions,
    };
  },
});
