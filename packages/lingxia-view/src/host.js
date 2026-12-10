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

// The native session calls only these globals; module code stays unreachable from the host.
export function publishHost(render, catalog, page) {
  setActionPage(page);
  Object.assign(globalThis, {
    __lingxiaRender: render, __lingxiaDescribe: describe, __lingxiaPrepare: (...args) => reading(prepare(...args)),
    __lingxiaPrepareWindows: windows => reading(prepareWindows(windows)), __lingxiaTakeMovedAnchors: takeMovedAnchors, __lingxiaCommit: commit, __lingxiaDiscard: discard,
    __lingxiaReset: reset, __lingxiaDispatch: dispatch, __lingxiaCreateView: createView, __lingxiaSyncData: syncData,
    __lingxiaConfigureActions: configureActions, __lingxiaTakeViewEvents: takeViewEvents,
    __lingxiaReceiveActionResponse: receiveActionResponse, __lingxiaTakeActionErrors: takeActionErrors, __lingxiaTakeHandlerFailure: takeHandlerFailure, __lingxiaSetLoudFailures: setLoudFailures,
    __lingxiaReleasePress: releasePress, __lingxiaRepeatPress: repeatPress, __lingxiaEndRepeat: endRepeat, __lingxiaRequestLeave: requestLeave,
    __lingxiaEnvReads: envReads, __lingxiaSetNow: setNow,
    __lingxiaTakeKeyCommands: takeKeyCommands, __lingxiaKeyCommand: keyCommand,
    __lingxiaRunTimers: runTimers, __lingxiaTimerDue: timerDue, __lingxiaTimersChanged: timersChanged,
    __lingxiaAutomationAction: automationAction, __lingxiaTakeAutomationResults: takeAutomationResults,
    __lingxiaOverlayTimer: overlayTimer, __lingxiaTakeOverlayTimers: takeOverlayTimers,
    __lingxiaEscape: escapeOverlay, __lingxiaPageLeft: pageLeft, __lingxiaInterest: interest, __lingxiaDismissHints: dismissHints, __lingxiaCloseAfter: closeAfterExpired, __lingxiaFonts: takeFonts, __lingxiaProbeListRow: probeListRow,
    __lingxiaOpenPicker: openPicker, __lingxiaPickerKey: pickerKey, __lingxiaClosePicker: closePicker,
    __lingxiaTakePickerResults: takePickerResults, __lingxiaPickerIdentity: pickerIdentity,
    __lingxiaOwnedOverlays: () => JSON.stringify({ picker: pickerIdentity(), popovers: ownedPopovers() }),
    __lingxiaCloseOrphans: (picker, ids) => { if (picker) closePicker(); closeOrphans(ids); },
    __lingxiaTakeFrameMeasures: takeFrameMeasures, __lingxiaFrameMeasured: frameMeasured, __lingxiaWireAck: wireAck, __lingxiaTakeReveals: takeReveals, __lingxiaTakeHaptic: takeHaptic, __lingxiaEvalSpans: takeSpans,
    __lingxiaTakeCanvas: takeCanvas, __lingxiaCanvasFrame: canvasFrame, __lingxiaCanvasRepaint: canvasRepaint, __lingxiaCanvasPicture: canvasPicture, __lingxiaTakeLowered: takeLowered, __lingxiaSeedLowered: seedLowered, __lingxiaFieldText: unboundFieldText,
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
