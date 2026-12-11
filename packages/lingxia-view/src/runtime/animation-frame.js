// `requestAnimationFrame`: callbacks run once, at the page's next frame, all with that frame's
// timestamp on the `performance.now()` clock. They run only while the page shows; a hidden page
// keeps them until it shows again, as a hidden document does.
import { mark, unmark, FRAME } from './host-words.js';
import { failHandler, reportHandlerFailure } from './actions.js';
import { sited } from './errors.js';
import { watchMotion, creationSite } from './motion.js';

let next = 1;
let queued = new Map();
let asked = false, ran = false;

const messageOf = error => error instanceof Error ? `${error.name === 'Error' ? '' : `${error.name}: `}${error.message}` : String(error);

export function requestAnimationFrame(callback) {
  if (typeof callback !== 'function') throw TypeError("requestAnimationFrame: the callback must be a function");
  const id = next++;
  if (!asked) { asked = true; globalThis.__lingxiaGpuTrace?.('requestAnimationFrame: the first callback queued'); }
  queued.set(id, { callback, site: creationSite() });
  mark(FRAME);
  return id;
}

export function cancelAnimationFrame(id) {
  queued.delete(id);
  if (!queued.size) unmark(FRAME);
}

/** Native, at a frame of the shown page: runs what was queued before it. Answers what waits now. */
export function animationFrame() {
  if (!queued.size) { unmark(FRAME); return 0; }
  const run = queued;
  queued = new Map();
  unmark(FRAME);
  if (!ran) { ran = true; globalThis.__lingxiaGpuTrace?.('requestAnimationFrame: the first callbacks ran'); }
  const time = performance.now();
  for (const { callback, site } of run.values()) {
    try {
      watchMotion('requestAnimationFrame', site, () => callback(time));
    } catch (thrown) {
      // As in a browser: one callback's throw is reported, as a handler's is, and the others run.
      const error = sited(thrown);
      reportHandlerFailure(['requestAnimationFrame', 'frame', null], error);
      failHandler(`VIEW_HANDLER: a requestAnimationFrame callback threw: ${messageOf(error)}`);
    }
  }
  return queued.size;
}

export function resetAnimationFrames() {
  queued = new Map();
  asked = ran = false;
  unmark(FRAME);
}
