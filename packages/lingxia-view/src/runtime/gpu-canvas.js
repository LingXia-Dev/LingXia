// `<canvas context="webgpu">`: the runtime opens a context with `onContext` when the page is about
// to show and the canvas has a box, resizes it through `onResize`, and ends it on close or loss.
// Every callback runs as its own next task of the page, never inside render or a handler.
import { scheduler, contextLoading } from './task.js';
import { pageTimer } from './timers.js';
import { EventTarget, DOMException } from './events.js';
import { AbortController } from './abort.js';
import { sited } from './errors.js';
import { GPUCanvasContext, REPLACE, contextToken, offscreenDrawsWith, unconfigureCanvas } from './webgpu/canvas.js';
import { stateOf as deviceState } from './webgpu/device.js';
import { OffscreenCanvasRenderingContext2D, create2DContext, resize2DContext, transfer2DToImageBitmap, convertToBlob2D, resetOffscreen2d } from './offscreen-canvas-2d.js';

const ABANDON_MS = 10000, MAX_SCALE = 2, WEBGL = new Set(['webgl', 'webgl2', 'experimental-webgl']);

let visible = false, deviceScale = 1;
// Mounted WebGPU canvases, by cell.
let live = new Map();

const warn = message => globalThis.__lingxiaWarn?.(message);
const fail = message => globalThis.__lingxiaCanvasFailed?.(message.slice(0, 2048));
const messageOf = thrown => { const error = sited(thrown); return error instanceof Error ? error.message : String(error); };
const nameOf = props => typeof props.ariaLabel === 'string' && props.ariaLabel ? `WebGPU canvas ${JSON.stringify(props.ariaLabel)}`
  : typeof props['data-testid'] === 'string' ? `WebGPU canvas ${JSON.stringify(props['data-testid'])}` : 'a WebGPU canvas';
// What a test names a canvas by: its data-testid, else its aria-label.
const labelOf = props => [props.testId, props['data-testid'], props.ariaLabel, props['aria-label']].find(value => typeof value === 'string' && value) ?? null;
const nextTask = fn => scheduler.yield().then(fn);
const pixels = (points, scale) => Math.max(1, Math.round(points * scale));

let headless = 0;

// Dev builds log each stage a canvas passes, so one that stays empty says where it stopped.
const trace = what => globalThis.__lingxiaGpuTrace?.(what);

// The context a canvas made, if any: what copyExternalImageToTexture asks of a canvas source.
const CONTEXT = Symbol('context');
/** The context `canvas` has made (2D or WebGPU), or null. */
export const canvasContextOf = canvas => canvas[CONTEXT] ?? null;

/** View's `OffscreenCanvas`: supports `'2d'` (CPU-rasterized) and `'webgpu'`; the canvas `onContext` receives keeps its size from the box. */
export class OffscreenCanvas extends EventTarget {
  #width; #height; #context = null; #contextType = null;
  get [CONTEXT]() { return this.#context; }
  constructor(width, height) {
    super();
    this.#width = width >>> 0; this.#height = height >>> 0;
  }
  get width() { return this.#width; }
  set width(value) {
    const next = value >>> 0;
    if (this.#contextType === '2d') resize2DContext(this.#context, next, this.#height);
    this.#width = next;
    if (this.#contextType === 'webgpu') this.#context[REPLACE]();
  }
  get height() { return this.#height; }
  set height(value) {
    const next = value >>> 0;
    if (this.#contextType === '2d') resize2DContext(this.#context, this.#width, next);
    this.#height = next;
    if (this.#contextType === 'webgpu') this.#context[REPLACE]();
  }
  getContext(type, options) {
    if (this.#contextType !== null && this.#contextType !== type) {
      if (WEBGL.has(type)) warn(`VIEW_WEBGPU: getContext('${type}') on an OffscreenCanvas answers null: View has WebGPU: use three/webgpu, or Pixi with preference 'webgpu'`);
      return null;
    }
    if (type === '2d') {
      if (!this.#context) {
        this.#context = create2DContext(this, options);
        this.#contextType = '2d';
      }
      return this.#context;
    }
    // A canvas no element shows: its frames are drawn and never composited.
    if (type === 'webgpu') {
      if (!this.#context) {
        this.#context = new GPUCanvasContext(contextToken, this, { id: -(++headless), size: () => [this.#width, this.#height], scale: () => 1 });
        this.#contextType = 'webgpu';
      }
      return this.#context;
    }
    if (WEBGL.has(type)) warn(`VIEW_WEBGPU: getContext('${type}') on an OffscreenCanvas answers null: View has WebGPU: use three/webgpu, or Pixi with preference 'webgpu'`);
    return null;
  }
  transferToImageBitmap() {
    const ctx = this[CONTEXT];
    if (ctx instanceof OffscreenCanvasRenderingContext2D) return transfer2DToImageBitmap(this, ctx);
    if (ctx) throw new DOMException('transferToImageBitmap: View does not transfer a WebGPU canvas', 'NotSupportedError');
    throw new DOMException('transferToImageBitmap: the OffscreenCanvas has no context', 'InvalidStateError');
  }
  convertToBlob(options) {
    const ctx = this[CONTEXT];
    if (ctx && !(ctx instanceof OffscreenCanvasRenderingContext2D)) {
      return Promise.reject(new DOMException('convertToBlob: View does not encode a WebGPU canvas', 'NotSupportedError'));
    }
    return convertToBlob2D(this, ctx, options);
  }
}

// The canvas one context owns: a write within 1 px of the box at scale takes effect at once,
// pending or not, since engines size their own attachments from it (three floors, Pixi rounds);
// one further off is ignored and reported.
function contextCanvas(state, record) {
  const canvas = new OffscreenCanvas(record.width, record.height);
  const own = (axis, get) => ({
    get, configurable: true,
    set(value) {
      // Layout can advance while the engine awaits its device. Its attachments still
      // use the last delivered size until deliverResize switches both axes together.
      const want = record.sent[axis === 'width' ? 0 : 1], next = Number(value) >>> 0;
      if (Math.abs(next - want) > 1) {
        warn(`VIEW_WEBGPU: ${state.name} set its ${axis} to ${next} px, its box is ${want} px at scale ${record.scale}: size the engine from onContext and onResize; the runtime sets the canvas size`);
        return;
      }
      if (record[axis] === next) return;
      record[axis] = next;
      // As OffscreenCanvas's own setter: the drawing buffer is replaced, the current texture expires.
      record.context?.[REPLACE]();
    },
  });
  Object.defineProperties(canvas, {
    [CONTEXT]: { configurable: true, get: () => record.context ?? null },
    width: own('width', () => record.width),
    height: own('height', () => record.height),
    getContext: { configurable: true, value(type) {
      // One context per canvas; its texture follows `width` and `height`, shown at `scale`.
      if (type === 'webgpu' && !record.context) trace(`${state.name}: getContext('webgpu')`);
      if (type === 'webgpu') return record.context ??= new GPUCanvasContext(contextToken, canvas, {
        id: state.id, size: () => [record.width, record.height], scale: () => record.scale,
      });
      if (WEBGL.has(type)) warn(`VIEW_WEBGPU: ${state.name} asked for getContext('${type}'), which answers null: View has WebGPU: use three/webgpu, or Pixi with preference 'webgpu'`);
      return null;
    } },
  });
  return canvas;
}

/** In render: a WebGPU canvas's props, kept on its canvas entry and read at commit. */
export function resolveWebGPUCanvas(props, cell) {
  const { onResize, maxScale } = props;
  // A canvas whose `context` went away keeps its kind, and the mounting `onContext`.
  const onContext = props.onContext ?? live.get(cell)?.onContext;
  if (typeof onContext !== 'function') throw Error('VIEW_CANVAS: onContext takes a function (event) => disposer');
  if (onResize !== undefined && typeof onResize !== 'function') throw Error('VIEW_CANVAS: onResize takes a function (event) => void');
  if (maxScale !== undefined && !(typeof maxScale === 'number' && maxScale > 0 && maxScale <= 8)) throw Error('VIEW_CANVAS: maxScale takes a scale above 0, up to 8');
  return { onContext, onResize, maxScale: maxScale ?? MAX_SCALE, name: nameOf(props), label: labelOf(props) };
}

/** A canvas mounted as one kind keeps it: a later `context` change is ignored and reported. */
export function canvasKind(props, cell) {
  const kind = props.context === 'webgpu' ? 'webgpu' : '2d';
  cell.canvasKind ??= kind;
  if (cell.canvasKind !== kind && !cell.kindWarned) {
    cell.kindWarned = true;
    warn(`VIEW_WEBGPU: ${nameOf(props)} changed its context to ${props.context === undefined ? 'none' : JSON.stringify(props.context)} after it mounted, which does nothing: give the canvas a new key to reopen it`);
  }
  return cell.canvasKind;
}

/** At commit, with the committed canvas entries: closes the ones that left, mounts the new. */
export function commitGpuCanvases(canvases) {
  for (const [cell, state] of live) if (!canvases.get(cell)?.gpu) close(cell, state);
  for (const [cell, { gpu: entry }] of canvases) {
    if (!entry) continue;
    let state = live.get(cell);
    if (!state) {
      state = { onContext: entry.onContext, name: entry.name, box: null, scale: 1, pixels: [0, 0], record: null, needs: true, resize: false, serial: 0 };
      live.set(cell, state);
      trace(`${entry.name}: mounted`);
    }
    // The latest render's handlers serve the next context; a live one keeps running.
    state.onContext = entry.onContext; state.onResize = entry.onResize; state.name = entry.name; state.label = entry.label; state.id = entry.id;
    if (state.maxScale !== entry.maxScale) { state.maxScale = entry.maxScale; resized(state); }
  }
  trigger();
}

/** A WebGPU canvas's content box, in points, and the device scale it was laid out at. */
export function gpuCanvasLayout(cell, width, height, scale) {
  if (typeof scale === 'number' && scale > 0) deviceScale = scale;
  const state = live.get(cell);
  if (!state || !Number.isFinite(width) || !Number.isFinite(height)) return;
  if (state.box?.width === width && state.box?.height === height && state.device === deviceScale) return;
  state.box = { width, height }; state.device = deviceScale;
  trace(`${state.name}: laid out at ${width}x${height} pt, scale ${deviceScale}`);
  resized(state);
  trigger();
}

function resized(state) {
  if (!state.box) return;
  state.scale = Math.min(state.device ?? deviceScale, state.maxScale ?? MAX_SCALE);
  state.pixels = [pixels(state.box.width, state.scale), pixels(state.box.height, state.scale)];
  // Held while pending; none between a loss and its replacement, whose event carries the size.
  const { record } = state;
  if (record && !record.ended && (record.sent[0] !== state.pixels[0] || record.sent[1] !== state.pixels[1] || record.scale !== state.scale)) state.resize = true;
}

const empty = box => !box || box.width <= 0 || box.height <= 0;
const deviceLost = device => deviceState(device)?.dead === true;

// "About to show", or any change while shown: open what needs a context, deliver resizes.
function trigger() {
  if (!visible) return;
  for (const state of live.values()) {
    if (state.needs && empty(state.box) && !state.tracedWait) { state.tracedWait = true; trace(`${state.name}: shown, waiting for its layout`); }
    if (state.needs && !state.opening && !empty(state.box) && (!state.record || state.record.free)) {
      state.opening = true;
      nextTask(() => open(state));
    } else if (state.resize && state.record?.state === 'settled' && !state.record.ended && !empty(state.box) && !state.resizing) {
      state.resizing = true;
      nextTask(() => deliverResize(state));
    }
  }
}

function open(state) {
  state.opening = false;
  if (state.closed || !state.needs || !visible || empty(state.box)) return;
  state.needs = false; state.resize = false;
  const controller = new AbortController();
  const record = { serial: ++state.serial, controller, state: 'pending', disposer: null, ended: false, free: false,
    width: state.pixels[0], height: state.pixels[1], sent: [...state.pixels], scale: state.scale };
  state.record = record;
  contextLoading(1);
  const canvas = contextCanvas(state, record);
  const event = Object.freeze({ width: state.box.width, height: state.box.height, scale: state.scale, timeStamp: Date.now(), canvas, signal: controller.signal });
  trace(`${state.name}: onContext delivered, ${event.width}x${event.height} pt at scale ${event.scale}`);
  let result;
  try { result = state.onContext(event); } catch (error) { failed(state, record, error); return; }
  Promise.resolve(result).then(disposer => settled(state, record, disposer), error => failed(state, record, error));
}

// A pending call stops counting toward the long window once it settles or is abandoned.
function unload(record) {
  if (record.counted) return;
  record.counted = true;
  contextLoading(-1);
}

function settled(state, record, disposer) {
  if (record.state !== 'pending') return;
  unload(record);
  record.state = 'settled';
  trace(`${state.name}: onContext settled`);
  record.disposer = typeof disposer === 'function' ? disposer : null;
  if (record.ended) { nextTask(() => dispose(state, record)); return; }
  // A resize held while pending arrives now, if it differs from the event's.
  resized(state);
  trigger();
}

function failed(state, record, error) {
  if (record.state !== 'pending') return;
  unload(record);
  record.state = 'failed';
  // A rejection after abort is the abort itself: never reported.
  if (record.ended) { record.free = true; releaseDevice(record); trigger(); return; }
  fail(`VIEW_CANVAS: onContext of ${state.name} threw: ${messageOf(error)}; the canvas stays empty until it remounts`);
}

function deliverResize(state) {
  state.resizing = false;
  const { record } = state;
  if (!state.resize || !visible || state.closed || record?.state !== 'settled' || record.ended || empty(state.box)) return;
  state.resize = false;
  record.width = state.pixels[0]; record.height = state.pixels[1]; record.sent = [...state.pixels]; record.scale = state.scale;
  try {
    state.onResize?.(Object.freeze({ width: state.box.width, height: state.box.height, scale: state.scale, timeStamp: Date.now() }));
  } catch (error) {
    fail(`VIEW_CANVAS: onResize of ${state.name} threw: ${messageOf(error)}`);
  }
}

function dispose(state, record) {
  const { disposer } = record;
  record.disposer = null; record.free = true;
  if (disposer) {
    try { disposer(); } catch (error) { fail(`VIEW_CANVAS: the disposer of ${state.name} threw: ${messageOf(error)}; its context ended anyway`); }
  }
  releaseDevice(record);
  trigger();
}

// Anti-leak rule: an ended context's device is destroyed unless another live canvas, or a
// configured OffscreenCanvas, draws with it, so a page that forgets `device.destroy()` never runs
// into the cap of four.
function releaseDevice(record) {
  const device = record.context?.device ?? record.device;
  if (record.context) unconfigureCanvas(record.context);
  record.device = null;
  if (!device || offscreenDrawsWith(device)) return;
  for (const other of live.values()) {
    const { record: theirs } = other;
    if (theirs && theirs !== record && !theirs.ended && theirs.context?.device === device) return;
  }
  device.destroy();
}

// The context ends: `signal` aborts as one next task, the disposer runs as another (or at settle).
function end(state, why) {
  const { record } = state;
  if (!record || record.ended) return;
  record.ended = true;
  // The context stays configured until its disposer ran: the page's frames in between draw on,
  // into nothing on a lost device, and never throw. The device goes after the disposer (anti-leak).
  if (record.context) record.device = record.context.device;
  nextTask(() => {
    record.controller.abort(new DOMException(`the context of ${state.name} ended: ${why}`, 'AbortError'));
    if (record.state === 'settled') nextTask(() => dispose(state, record));
    else if (record.state === 'failed') { record.free = true; releaseDevice(record); trigger(); }
  });
  if (record.state !== 'pending') return;
  // A pending call still unsettled after 10 s of shown time is abandoned: the replacement opens.
  pageTimer(ABANDON_MS, 'an onContext', () => {
    if (record.state !== 'pending' || record.free || state.closed) return;
    record.free = true; record.abandoned = true;
    unload(record);
    warn(`VIEW_WEBGPU: onContext of ${state.name} was still pending 10 s after its context ended, so the next one opened: pass event.signal to loaders and return when it aborts`);
    trigger();
  });
}

function close(cell, state) {
  live.delete(cell);
  // Its frames leave the screen with it, the one kept on show included.
  if (state.id !== undefined) globalThis.__lingxiaGpuCanvasClosed?.(state.id);
  state.closed = true; state.needs = false; state.resize = false;
  end(state, 'the canvas closed');
}

/** A lost device, or the runtime releasing the page: every context ends and one replacement opens at the next show. */
export function loseGpuCanvases(why = 'the device was lost') {
  let ended = 0;
  for (const state of live.values()) {
    if (state.needs) continue;
    ended++;
    end(state, why);
    state.needs = true; state.resize = false;
  }
  trigger();
  return ended;
}

/**
 * A lost page device: every pending `onContext` of the page ends, and every context drawing with
 * a lost device, each with one replacement at the next show.
 */
export function endPendingGpuContexts(why) {
  let ended = 0;
  for (const state of live.values()) {
    const { record } = state;
    if (state.needs || !record || record.ended) continue;
    if (record.state !== 'pending' && !deviceLost(record.context?.device)) continue;
    ended++;
    end(state, why);
    state.needs = true; state.resize = false;
  }
  trigger();
  return ended;
}

/** Runs `lose`, answering its result and the labels of the canvases whose context it ended. */
export function lostCanvases(lose) {
  const open = [...live.values()].filter(state => !state.needs);
  const result = lose();
  return { result, canvases: open.filter(state => state.needs).map(state => state.label ?? null) };
}

/** The device canvas `id`'s context draws with: null for none yet, undefined for no WebGPU canvas `id`. */
export function gpuCanvasDevice(id) {
  for (const state of live.values()) if (state.id === id && !state.closed) return state.record && !state.record.ended ? state.record.context?.device ?? null : null;
  return undefined;
}

/** Ends canvas `id`'s context, if it still has one, with one replacement at the next show. */
export function endGpuCanvas(id, why) {
  for (const state of live.values()) {
    if (state.id !== id || state.needs) continue;
    end(state, why);
    state.needs = true; state.resize = false;
  }
  trigger();
}

/** Native: the page is about to show, or left the screen; contexts stay across hide and show. */
export function gpuCanvasVisible(shown) {
  if (visible !== (shown === true)) trace(`page ${shown === true ? 'about to show' : 'hidden'}, ${live.size} WebGPU canvases`);
  visible = shown === true;
  trigger();
}

export function resetGpuCanvases() {
  // A reset page's pending calls no longer load anything that will show.
  for (const [cell, state] of live) { close(cell, state); if (state.record) unload(state.record); }
  live = new Map();
  resetOffscreen2d();
}
