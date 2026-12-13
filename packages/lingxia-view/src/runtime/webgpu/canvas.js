// `GPUCanvasContext`: a canvas's frames drawn by a page device into the canvas's ring, one
// texture per task, presented when the task ends. The compositor shows the newest finished one.
import { INTERNAL } from './setlike.js';
import { dictionary, enumValue, invalidState, required, typeError, u32 } from './idl.js';
import { ENUM_INDEX } from './generated/stream.js';
import { native } from './native.js';
import { stateOf as deviceState, GPUDevice } from './device.js';
import { adoptTexture, bindingViewDimension, checkFormat, flush, onTaskEnd, pendingStream } from './objects.js';

// Spec L15403: the formats a canvas takes.
const CANVAS_FORMATS = new Set(['bgra8unorm', 'rgba8unorm', 'rgba16float']);
const ALPHA_MODES = new Set(['opaque', 'premultiplied']);
const COLOR_SPACES = new Set(['srgb', 'display-p3']);
const TONE_MAPPINGS = new Set(['standard', 'extended']);
const TEXTURE_FORMATS = ENUM_INDEX[0];
const RENDER_ATTACHMENT = 0x10, TRANSIENT_ATTACHMENT = 0x20;
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`);

export const contextToken = INTERNAL;
// Contexts holding this task's texture: each presents once the task's streams have crossed.
const presenting = new Set();
// Only offscreen contexts own their ring. Mounted canvases keep the last frame until unmount.
const offscreen = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(id => native('CanvasClosed')?.(id)) : null;
// Configured offscreen contexts, weakly: the anti-leak rule spares a device one still draws with.
const drawing = new Set();
const weak = typeof WeakRef === 'function' ? context => new WeakRef(context) : null;

/** Whether a configured `OffscreenCanvas` context draws with `device`. */
export function offscreenDrawsWith(device) {
  for (const ref of drawing) {
    const context = ref.deref();
    if (!context) drawing.delete(ref);
    else if (context.device === device) return true;
  }
  return false;
}

onTaskEnd(() => {
  for (const context of presenting) context.present();
  presenting.clear();
});

/** Replaces a context's drawing buffer; for its canvas only. */
export const REPLACE = Symbol('replace the drawing buffer');

export class GPUCanvasContext {
  #canvas; #source; #config = null; #current = null; #id; #weak = null;
  /**
   * `source` answers the canvas's drawing-buffer size and its scale: `{ id, size(), scale() }`,
   * `id` the `<canvas>` id its frames show under.
   */
  constructor(token, canvas, source) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#canvas = canvas;
    this.#source = source;
    this.#id = source.id;
  }
  get canvas() { return this.#canvas; }

  configure(configuration) {
    const d = dictionary(configuration, 'configure');
    const device = required(d, 'device', 'configure');
    if (!(device instanceof GPUDevice)) throw typeError('configure: device must be a GPUDevice');
    const state = deviceState(device);
    const format = enumValue(required(d, 'format', 'configure'), TEXTURE_FORMATS, 'configure: format');
    checkFormat(state, format, 'configure: format');
    // Spec L15090: only the canvas formats (CTS web_platform,canvas,configure:format).
    if (!CANVAS_FORMATS.has(format)) throw typeError(`configure: ${format} is not a canvas format; use bgra8unorm, rgba8unorm or rgba16float`);
    const usage = d.usage === undefined ? RENDER_ATTACHMENT : u32(d.usage, 'configure: usage');
    // Spec L15092 (CTS configure:invalid_usage).
    if (usage & TRANSIENT_ATTACHMENT) throw typeError('configure: a canvas texture cannot be TRANSIENT_ATTACHMENT');
    const viewFormats = d.viewFormats === undefined ? [] : Array.from(d.viewFormats, (value, i) => {
      const name = enumValue(value, TEXTURE_FORMATS, `configure: viewFormats[${i}]`);
      checkFormat(state, name, `configure: viewFormats[${i}]`);
      return name;
    });
    const alphaMode = d.alphaMode === undefined ? 'opaque' : enumValue(d.alphaMode, ALPHA_MODES, 'configure: alphaMode');
    const colorSpace = d.colorSpace === undefined ? 'srgb' : enumValue(d.colorSpace, COLOR_SPACES, 'configure: colorSpace');
    const toneMapping = dictionary(d.toneMapping, 'configure: toneMapping');
    const mode = toneMapping.mode === undefined ? 'standard' : enumValue(toneMapping.mode, TONE_MAPPINGS, 'configure: toneMapping.mode');
    if (colorSpace !== 'srgb') warn('a canvas colorSpace other than srgb draws as srgb');
    if (mode !== 'standard') warn('toneMapping extended draws as standard');
    this.#expire();
    this.#config = Object.freeze({ device, format, usage, viewFormats: Object.freeze(viewFormats), colorSpace, toneMapping: Object.freeze({ mode }), alphaMode });
    if (state.dead) return;
    // What the stream holds goes first: a configure error lands after the commands before it.
    flush(state);
    if (this.#id < 0) {
      offscreen?.unregister(this);
      offscreen?.register(this, this.#id, this);
      if (weak) drawing.add(this.#weak ??= weak(this));
    }
    native('Configure')?.(state.id, this.#id, JSON.stringify({ format, usage, viewFormats, alphaMode }));
  }

  unconfigure() {
    this.#expire();
    if (!this.#config) return;
    this.#config = null;
    if (this.#id < 0) {
      offscreen?.unregister(this);
      if (this.#weak) drawing.delete(this.#weak);
      native('CanvasClosed')?.(this.#id);
    } else {
      native('Unconfigure')?.(this.#id);
    }
  }

  getConfiguration() {
    const config = this.#config;
    return config && { ...config, viewFormats: [...config.viewFormats], toneMapping: { ...config.toneMapping } };
  }

  /** The device this context is configured with, for the runtime's anti-leak rule. */
  get device() { return this.#config?.device ?? null; }

  getCurrentTexture() {
    // Spec L15192 (CTS getCurrentTexture:configured).
    if (!this.#config) throw invalidState('getCurrentTexture before configure');
    if (this.#current) return this.#current.texture;
    const { device, format, usage } = this.#config;
    const state = deviceState(device);
    const [width, height] = this.#source.size();
    // Native adopts the slot under `id` immediately; `allocImmediate` skips ids whose drop or
    // consume is still buffered in the stream, so `id` is fresh without flushing mid-frame.
    // Only flush when an error scope is open so any acquisition error lands inside it.
    if (state.scopes.length > 0) flush(state);
    const id = state.ids.allocImmediate();
    const slot = state.dead ? -1 : native('CurrentTexture')?.(state.id, this.#id, id, width, height, this.#source.scale()) ?? -1;
    const texture = adoptTexture(state, id, '', { width, height, depthOrArrayLayers: 1, mipLevelCount: 1, sampleCount: 1, dimension: '2d', format, usage, textureBindingViewDimension: bindingViewDimension(state, undefined, '2d', 1) });
    this.#current = { texture, slot, state, id };
    presenting.add(this);
    // The task's end presents it, whether or not anything else was encoded.
    pendingStream(state);
    return texture;
  }

  /** The task ended: the texture it drew presents and expires. */
  present() {
    const current = this.#current;
    if (!current) return;
    this.#current = null;
    if (!current.state.dead) native('Present')?.(current.state.id, this.#id, current.id, current.slot);
  }

  #expire() {
    if (this.#current) {
      // A resize or unconfigure can precede task end. Submit earlier draws before expiry.
      flush(this.#current.state);
      this.present();
    }
    presenting.delete(this);
  }

  /** The canvas was sized: its drawing buffer is replaced, so the current texture expires. */
  [REPLACE]() {
    this.#expire();
  }
}

/** The canvas's context ended: its configuration goes, and with it the frames it showed. */
export function unconfigureCanvas(context) {
  context.unconfigure();
}
