import { releasePress, repeatPress, endRepeat } from './runtime/press.js';
import { render as rendering, page, page as state } from './runtime/state.js';
import { describe, prepare, prepareWindows, takeMovedAnchors, takeThrown, commit, discard, reset, dispatch, probeListRow } from './runtime/tree.js';
import { createView, syncData, envReads, envOf } from './runtime/hooks.js';
import { configureActions, setActionPage, takeViewEvents, receiveActionResponse, takeActionErrors, takeHandlerFailure, setLoudFailures, requestLeave, automationAction, takeAutomationResults } from './runtime/actions.js';
import { overlayTimer, takeOverlayTimers, escapeOverlay } from './runtime/overlay.js';
import { openPicker, pickerKey, closePicker, takePickerResults, pickerIdentity, hasPicker } from './runtime/picker.js';
import { takeFonts } from './runtime/fonts.js';
import { takeReveals } from './runtime/reveal.js';
import { takeHaptic } from './runtime/haptic.js';
import { takeFrameMeasures, frameMeasured } from './runtime/frames.js';
import { wireAck } from './runtime/encode.js';
import { takeLowered, seedLowered } from './runtime/elements.js';
import { closeAfterExpired, closeOrphans, closePassing, dismissHints, interest, ownedPopovers } from './runtime/toplayer.js';
import { takeSpans } from './runtime/profile.js';
import { takeCanvas, canvasFrame, canvasRepaint, canvasPicture, Path2D, ImageData } from './runtime/canvas.js';
import { fieldText } from './runtime/calendar.js';
import { registerLanguageCatalogue } from './runtime/i18n.js';
import { setNow } from './runtime/clock.js';
import { runTimers, timerDue, timersChanged } from './runtime/timers.js';
import { takeKeyCommands, keyCommand } from './runtime/key-commands.js';
import { setEnvReads } from './runtime/host-words.js';

import { performance } from './runtime/web.js';
import { fetch, fetchDone, Headers, Request, Response, location, createObjectURL, revokeObjectURL } from './runtime/fetch.js';
import { copied } from './runtime/clipboard.js';
import { Event, EventTarget, DOMException } from './runtime/events.js';
import { AudioContext, AudioNode, AudioParam, AudioBuffer, AudioScheduledSourceNode, AudioBufferSourceNode, OscillatorNode, GainNode, StereoPannerNode, PannerNode, BiquadFilterNode, DynamicsCompressorNode, AudioDestinationNode, AudioListener, AudioSession, audioEvents, session as audioSession } from './runtime/audio.js';
import { scheduler, setPageTasks, runYields, longTask } from './runtime/task.js';
import { timerThrew } from './runtime/std-timers.js';
import { OffscreenCanvas, gpuCanvasVisible } from './runtime/gpu-canvas.js';
import { OffscreenCanvasRenderingContext2D, offscreen2dTaskEnd, offscreen2dEncoded } from './runtime/offscreen-canvas-2d.js';
import { ImageBitmap, createImageBitmap, bitmapDone } from './runtime/image-bitmap.js';
import { requestAnimationFrame, cancelAnimationFrame, animationFrame } from './runtime/animation-frame.js';
import { gpu, loseGpu, gpuTaskEnd, gpuWake, exposeWebGPU, hasWebGPU, installTestHook as installWebGPUTestHook } from './runtime/webgpu/index.js';
globalThis.__lingxiaRegisterCatalogue = registerLanguageCatalogue;

// An unbound date or time field's own value in the user's clock and language, as a bound one
// shows it. The core asks while it prepares a frame, before the commit, so its own language and
// hour cycle come first; the committed page's env fills in. Never throws.
function unboundFieldText(kind, iso, opts) {
  if (typeof iso !== 'string') return '';
  try {
    if (kind !== 'date' && kind !== 'time') return iso;
    const env = envOf(page.committed?.view);
    return fieldText(kind, iso, { seconds: opts?.seconds === true, language: opts?.language || (env?.language),
      hourCycle: opts?.hourCycle || env?.hourCycle }).displayValue;
  } catch { return iso; }
}

// Pushed over, switched away from or closed inside the app: the passing layers close as a tap
// outside would. Dialogs and manual popovers stay. True when anything closed.
function pageLeft() {
  const picker = hasPicker();
  if (picker) closePicker();
  const popovers = closePassing();
  return picker || popovers;
}

// A render's buffer, with what of the environment it read left where the host reads it without a call.
function reading(buffer) { setEnvReads(envReads()); return buffer; }

// Says what runs the page, naming no browser: engines that sniff for one take the standard path.
// Android reads as Linux, so nothing sniffs for "Android"; pages tell the platform from useEnv().
export const userAgent = host => {
  const platform = host?.uaPlatform ?? host?.platform ?? 'unknown';
  return `LingXia/${host?.version ?? '0'} (${/android/i.test(platform) ? 'Linux' : platform})`;
};
const navigator = Object.freeze({
  get userAgent() { return userAgent(globalThis.__lingxiaViewHost); },
  get language() { return envOf(page.committed?.view)?.language || 'en'; },
  get languages() { return Object.freeze([this.language]); },
  audioSession,
  // Only where native has WebGPU: engines test `navigator.gpu` to choose their backend.
  ...(hasWebGPU() ? { gpu } : {}),
});

// Engines tell a worker scope by it: `self instanceof WorkerGlobalScope` holds, as in a worker.
class WorkerGlobalScope {
  constructor() { throw TypeError('Illegal constructor'); }
  static [Symbol.hasInstance](value) { return value === globalThis; }
}

// The scope is an event target, as a worker's is; the host sends it no events.
const scopeListeners = new Map();
const scopeEvents = {
  addEventListener(type, listener) {
    if (typeof listener !== 'function' && typeof listener?.handleEvent !== 'function') return;
    if (!scopeListeners.has(type)) scopeListeners.set(type, new Set());
    scopeListeners.get(type).add(listener);
  },
  removeEventListener(type, listener) { scopeListeners.get(type)?.delete(listener); },
  dispatchEvent(event) {
    for (const listener of [...(scopeListeners.get(event.type) ?? [])]) {
      if (typeof listener === 'function') listener.call(globalThis, event); else listener.handleEvent(event);
    }
    return !event.defaultPrevented;
  },
};

// The native session calls only these globals; module code stays unreachable from the host.
export function publishHost(render, catalog, page) {
  setActionPage(page);
  installWebGPUTestHook();
  Object.assign(globalThis, {
    __lingxiaRender: render, __lingxiaDescribe: describe, __lingxiaPrepare: (...args) => reading(prepare(...args)),
    __lingxiaPrepareWindows: windows => reading(prepareWindows(windows)), __lingxiaTakeMovedAnchors: takeMovedAnchors, __lingxiaCommit: commit, __lingxiaDiscard: discard,
    __lingxiaReset: reset, __lingxiaDispatch: dispatch, __lingxiaAudioEvents: audioEvents, __lingxiaCreateView: createView, __lingxiaSyncData: syncData,
    __lingxiaConfigureActions: configureActions, __lingxiaTakeViewEvents: takeViewEvents,
    __lingxiaReceiveActionResponse: receiveActionResponse, __lingxiaTakeActionErrors: takeActionErrors, __lingxiaTakeHandlerFailure: takeHandlerFailure, __lingxiaSetLoudFailures: setLoudFailures,
    __lingxiaReleasePress: releasePress, __lingxiaRepeatPress: repeatPress, __lingxiaEndRepeat: endRepeat, __lingxiaRequestLeave: requestLeave,
    __lingxiaEnvReads: envReads, __lingxiaSetNow: setNow, __lingxiaPageTasks: setPageTasks, __lingxiaRunYields: runYields, __lingxiaLongTask: longTask,
    __lingxiaAnimationFrame: animationFrame, __lingxiaGpuCanvasVisible: gpuCanvasVisible, __lingxiaGpuCanvasLose: loseGpu, __lingxiaGpuTaskEnd: gpuTaskEnd, __lingxiaGpuWake: gpuWake, __lingxiaOffscreen2dTaskEnd: offscreen2dTaskEnd, __lingxiaOffscreen2dEncoded: offscreen2dEncoded,
    __lingxiaTakeKeyCommands: takeKeyCommands, __lingxiaKeyCommand: keyCommand,
    __lingxiaRunTimers: runTimers, __lingxiaTimerDue: timerDue, __lingxiaTimersChanged: timersChanged, __lingxiaTimerThrew: timerThrew,
    __lingxiaAutomationAction: automationAction, __lingxiaTakeAutomationResults: takeAutomationResults,
    __lingxiaOverlayTimer: overlayTimer, __lingxiaTakeOverlayTimers: takeOverlayTimers,
    __lingxiaEscape: escapeOverlay, __lingxiaPageLeft: pageLeft, __lingxiaInterest: interest, __lingxiaDismissHints: dismissHints, __lingxiaCloseAfter: closeAfterExpired, __lingxiaFonts: takeFonts, __lingxiaProbeListRow: probeListRow,
    __lingxiaOpenPicker: openPicker, __lingxiaPickerKey: pickerKey, __lingxiaClosePicker: closePicker,
    __lingxiaTakePickerResults: takePickerResults, __lingxiaPickerIdentity: pickerIdentity,
    __lingxiaOwnedOverlays: () => JSON.stringify({ picker: pickerIdentity(), popovers: ownedPopovers() }),
    __lingxiaCloseOrphans: (picker, ids) => { if (picker) closePicker(); closeOrphans(ids); },
    __lingxiaTakeFrameMeasures: takeFrameMeasures, __lingxiaFrameMeasured: frameMeasured, __lingxiaWireAck: wireAck, __lingxiaTakeReveals: takeReveals, __lingxiaTakeHaptic: takeHaptic, __lingxiaEvalSpans: takeSpans,
    __lingxiaTakeCanvas: takeCanvas, __lingxiaCanvasFrame: canvasFrame, __lingxiaCanvasRepaint: canvasRepaint, __lingxiaCanvasPicture: canvasPicture, __lingxiaFetchDone: fetchDone, __lingxiaCopied: copied, __lingxiaBitmapDone: bitmapDone, __lingxiaTakeLowered: takeLowered, __lingxiaSeedLowered: seedLowered, __lingxiaFieldText: unboundFieldText,
    // Read as `__lingxiaRendering.site`, a property: after an abort every guest function throws at
    // its checkpoint. Cleared when a render completes, so it names only a render that never returned.
    __lingxiaRendering: rendering,
    __lingxiaThrown: takeThrown,
    // Testing only: the component functions the committed render called.
    __lingxiaLastRenderComponents: () => state.committed?.components ?? 0,
  });
  // Web code builds paths with the global `Path2D`.
  globalThis.Path2D ??= Path2D;
  globalThis.ImageData ??= ImageData;
  if (catalog !== undefined) globalThis.__lingxiaActionCatalog = catalog;
}

// Installed as the module loads, before page modules and the libraries they bundle run.
// Engines and their loaders time frames with it. An engine's own `performance` keeps its other
// members and reads this clock.
if (!globalThis.performance) globalThis.performance = performance;
else if (globalThis.performance.now !== performance.now) {
  try {
    Object.defineProperty(globalThis.performance, 'now', { value: performance.now, configurable: true, writable: true });
  } catch {
    globalThis.performance = performance;
  }
}
// The Web Worker global scope engines run in: their loaders fetch and test `instanceof` against
// these.
const scope = { self: globalThis, WorkerGlobalScope, ...scopeEvents, navigator, location, fetch, Headers, Request, Response, Event, EventTarget, DOMException, scheduler, OffscreenCanvas, OffscreenCanvasRenderingContext2D, ImageBitmap, createImageBitmap, requestAnimationFrame, cancelAnimationFrame, AudioContext, AudioNode,
  AudioParam, AudioBuffer, AudioScheduledSourceNode, AudioBufferSourceNode, OscillatorNode, GainNode, StereoPannerNode, PannerNode,
  BiquadFilterNode, DynamicsCompressorNode, AudioDestinationNode, AudioListener, AudioSession };
for (const [name, value] of Object.entries(scope)) globalThis[name] ??= value;
exposeWebGPU();
// Loaders hand embedded files to fetch as object URLs.
if (typeof globalThis.URL === 'function') {
  globalThis.URL.createObjectURL ??= createObjectURL;
  globalThis.URL.revokeObjectURL ??= revokeObjectURL;
}
