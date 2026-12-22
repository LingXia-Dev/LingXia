// Runs against the plugin: native opens, export calls and scenarios, with their log.
// The page and `__playground` (for `lxdev app eval`) share it.
import { lx, requirePlugin } from '@lingxia/logic';
import type { NativePluginOpenOptions, NativePluginPageHandle } from '@lingxia/logic/automation';
import { playground } from './manifest';
import type { OpenPage, Outcome, RunEntry, Scenario } from './types';

const LOG_LIMIT = 50;

class PlaygroundError extends Error {
  constructor(readonly code: string, message: string) {
    super(message);
  }
}

const log: RunEntry[] = [];
const listeners = new Set<() => void>();
let current: (OpenPage & { handle: NativePluginPageHandle | null }) | null = null;
let nextId = 1;

function changed() {
  for (const listener of listeners) listener();
}

/** Calls `listener` after every change to the log or the open page; returns an unsubscribe. */
export function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function snapshot(): { runs: RunEntry[]; open: OpenPage | null } {
  return {
    runs: log.map(entry => ({ ...entry })),
    open: current && { page: current.page, placement: current.placement },
  };
}

export function clearLog() {
  // A run still going keeps its row, or its end would have nowhere to land.
  const running = log.filter(entry => entry.status === 'running');
  log.length = 0;
  log.push(...running);
  changed();
}

function pretty(value: unknown): string {
  if (value === undefined) return 'undefined';
  try {
    return JSON.stringify(value, null, 2) ?? String(value);
  } catch {
    return String(value);
  }
}

function clock(): string {
  const now = new Date();
  return [now.getHours(), now.getMinutes(), now.getSeconds()]
    .map(part => String(part).padStart(2, '0'))
    .join(':');
}

function asError(error: unknown): { code: string; message: string } {
  if (error && typeof error === 'object') {
    const { code, name, message } = error as { code?: unknown; name?: unknown; message?: unknown };
    return {
      code: typeof code === 'string' ? code : typeof name === 'string' ? name : 'Error',
      message: typeof message === 'string' ? message : pretty(error),
    };
  }
  return { code: 'Error', message: String(error) };
}

/** Runs `work` as one log row: running, then its value or error. */
async function track(
  label: string,
  detail: string,
  work: (entry: RunEntry) => Promise<unknown>,
): Promise<Outcome> {
  const entry: RunEntry = { id: nextId++, label, detail, time: clock(), status: 'running', text: '' };
  log.unshift(entry);
  log.splice(LOG_LIMIT);
  changed();
  let outcome: Outcome;
  try {
    const value = await work(entry);
    outcome = { ok: true, value };
    entry.status = (value as { status?: unknown } | null)?.status === 'canceled' ? 'canceled' : 'ok';
    entry.text = pretty(value);
    console.info(`[playground] ${label} → ${entry.text}`);
  } catch (error) {
    outcome = { ok: false, error: asError(error) };
    entry.status = 'error';
    entry.text = `${outcome.error.code}: ${outcome.error.message}`;
    console.warn(`[playground] ${label} failed: ${entry.text}`);
  }
  changed();
  return outcome;
}

/** Logs a run that could not start, such as params that are not JSON. */
export function report(label: string, detail: string, error: unknown): Promise<Outcome> {
  return track(label, detail, () => Promise.reject(error));
}

/** A placement as the log shows it; the driver judges whether it is one. */
export function describePlacement(placement: unknown): string {
  if (typeof placement === 'string') return placement;
  const { sheet, drawer } = (placement ?? {}) as { sheet?: { heightRatio?: unknown }; drawer?: { width?: unknown } };
  if (sheet) return sheet.heightRatio === undefined ? 'sheet' : `sheet ${sheet.heightRatio}`;
  if (drawer) return drawer.width === undefined ? 'drawer' : `drawer ${drawer.width}pt`;
  return pretty(placement).replace(/\s+/g, ' ');
}

/** An open run: `opened` settles once the page is up (or the open failed), `settled` when it closes. */
interface OpenRun {
  opened: Promise<Outcome>;
  settled: Promise<Outcome>;
}

function openRun(label: string, page: string, params: unknown, placement: unknown): OpenRun {
  const detail = `${describePlacement(placement ?? 'sheet')} · ${pretty(params ?? {}).replace(/\s+/g, ' ')}`;
  let up!: (outcome: Outcome) => void;
  const shown = new Promise<Outcome>(resolve => (up = resolve));
  const settled = track(label, detail, async entry => {
    if (current) {
      throw new PlaygroundError('E_INVALID_STATE', `"${current.page}" is open; close it first (__playground.close())`);
    }
    current = { page, placement: describePlacement(placement ?? 'sheet'), handle: null };
    changed();
    try {
      // Bad params or placement reject E_INVALID_ARG, an unknown page E_NOT_FOUND: the log shows it.
      const options = {
        page,
        ...(params === undefined ? {} : { params }),
        ...(placement === undefined ? {} : { placement }),
      } as NativePluginOpenOptions;
      const handle = await lx.automation().plugin.openNative(playground.plugin.id, options);
      current.handle = handle;
      up({ ok: true, value: { opened: page, placement: current.placement } });
      if (placement === 'cover') {
        // The user cannot dismiss a cover, and it hides this page.
        entry.text = 'A cover hides the playground until the page closes itself with lx.plugin.close(value), or: lxdev app eval "__playground.close()"';
        console.info(`[playground] ${entry.text}`);
        changed();
      }
      return await handle.result;
    } finally {
      current = null;
    }
  });
  // A failed open settles the run before the page is ever up.
  return { opened: Promise.race([shown, settled]), settled };
}

/**
 * Open a plugin page host-natively. `opened` settles once it is up (or the open failed),
 * `settled` with its result when it closes; the log shows both.
 */
export function openPage(page: string, options: { params?: unknown; placement?: unknown } = {}): OpenRun {
  return openRun(`open ${page}`, page, options.params, options.placement);
}

/** Close the native-opened page, as a dismiss would; resolves once it is gone. False when none is open. */
export async function closeOpen(): Promise<boolean> {
  if (!current?.handle) return false;
  await current.handle.close();
  return true;
}

function callRun(label: string, name: string, args: unknown[]): Promise<Outcome> {
  return track(label, pretty(args).replace(/\s+/g, ' '), async () => {
    const plugin = (await requirePlugin('plugin')) as unknown as Record<string, unknown>;
    const member = plugin[name];
    if (member === undefined) {
      throw new PlaygroundError('E_NOT_FOUND', `lxplugin.ts exports no "${name}"`);
    }
    if (typeof member !== 'function') return member;
    return await (member as (...args: unknown[]) => unknown).apply(plugin, args);
  });
}

/** Call an export of `lxplugin.ts`, as `requirePlugin('plugin')[name](...args)`. */
export function callExport(name: string, ...args: unknown[]): Promise<Outcome> {
  return callRun(`${name}()`, name, args);
}

/** Run a `playground.json` scenario by name; a page scenario resolves once its page is up. */
export function runScenario(name: string): Promise<Outcome> {
  const scenario: Scenario | undefined = playground.scenarios.find(candidate => candidate.name === name);
  if (!scenario) {
    return report(name, '', new PlaygroundError('E_NOT_FOUND', `no scenario "${name}" in playground.json`));
  }
  return 'page' in scenario
    ? openRun(`${name} · open ${scenario.page}`, scenario.page, scenario.params, scenario.placement).opened
    : callRun(`${name} · ${scenario.call}()`, scenario.call, scenario.args ?? []);
}

/** The plugin's `lx` as its own code sees it: the runtime builds it once the plugin loads. */
async function pluginLx(): Promise<typeof lx> {
  // A plugin without exports still gets its `lx` before the load fails on the missing API.
  await requirePlugin('plugin').catch(() => undefined);
  const scoped = (globalThis as unknown as { __LX_PLUGIN_SCOPES__?: Record<string, typeof lx> })
    .__LX_PLUGIN_SCOPES__?.[playground.plugin.id];
  if (!scoped) throw new PlaygroundError('E_INVALID_STATE', 'the plugin did not load; see the log above');
  return scoped;
}

/** Empty a managed directory, keeping the directory itself. */
async function emptyDir(fs: typeof lx.fs, dir: string): Promise<number> {
  const entries = await fs.readDir(dir).catch(() => []);
  for (const entry of entries) {
    await fs.remove(`${dir}/${entry.name}`, { recursive: true });
  }
  return entries.length;
}

/**
 * Wipe what the plugin keeps on this device: its `lx.storage` keys and its userData and
 * userCache files. An open page is closed first. The plugin's module state lives until
 * `lxdev app restart`.
 */
export function resetData(): Promise<Outcome> {
  return track('reset data', '', async () => {
    // Whoever opened it: a page left up would go on showing what was wiped.
    if (!(await closeOpen())) lx.automation().plugin.closeNative(playground.plugin.id);
    const scoped = await pluginLx();
    const keys = (await scoped.storage.list()).length;
    await scoped.storage.clear();
    const files = (await emptyDir(scoped.fs, scoped.fs.userData)) + (await emptyDir(scoped.fs, scoped.fs.userCache));
    return { storageKeys: keys, files };
  });
}

/**
 * `__playground` for `lxdev app eval`. Every call resolves to an `Outcome` and shows in the log;
 * `open` (and a page scenario) resolves once the page is up, its result lands in the log.
 */
export function install() {
  (globalThis as Record<string, unknown>).__playground = Object.freeze({
    open: (page: string, options?: { params?: unknown; placement?: unknown }) => openPage(page, options).opened,
    call: callExport,
    run: runScenario,
    close: closeOpen,
    reset: resetData,
    get log() {
      return snapshot().runs;
    },
    manifest: playground,
  });
}
