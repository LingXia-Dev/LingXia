// The standard timers come from the engine's host (rong's queue): each callback runs as a page
// task. The runtime wraps them to watch for motion done by hand, and reports what they throw.
import { hostDriven } from './host-wait.js';
import { watchMotion, creationSite } from './motion.js';
import { failHandler, reportHandlerFailure } from './actions.js';

if (hostDriven) {
  for (const name of ['setTimeout', 'setInterval']) {
    const native = globalThis[name];
    if (typeof native !== 'function') continue;
    const wrapped = {
      [name](handler, timeout, ...args) {
        // Anything else is the native's to refuse.
        if (typeof handler !== 'function') return native(handler, timeout, ...args);
        const site = creationSite();
        return native((...given) => watchMotion('timer', site, () => handler(...given)), timeout, ...args);
      },
    }[name];
    Object.defineProperty(globalThis, name, { value: wrapped, writable: true, configurable: true, enumerable: false });
  }
}

/** Native, after a batch: a timer callback threw, reported as a handler's throw is. */
export function timerThrew(message) {
  reportHandlerFailure(['setTimeout', 'timer', null], Error(message));
  failHandler(`VIEW_HANDLER: a timer callback threw: ${message}`);
}
