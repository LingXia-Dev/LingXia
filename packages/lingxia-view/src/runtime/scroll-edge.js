// `scrollEdgeAction` with a handler that returns a Promise: while it is pending its edge is not reported
// again, and on settle the latest news is told once, so a load that is still filling the page is not
// asked for twice and one that has filled it is asked again if the edge is still in view.
import { page } from './state.js';
import { failHandler, reportHandlerFailure } from './actions.js';
import { sited } from './errors.js';

const waits = new Map();

export function resetScrollEdges() { waits.clear(); }

/** The native callback of a scroll's `scrollEdgeAction`, `identity` naming the scroll across renders. */
export function scrollEdgeCallback(identity, handler, site) {
  const callback = (payload, timeStamp) => {
    const { edge, at, reason } = JSON.parse(payload);
    if ((edge !== 'start' && edge !== 'end') || typeof at !== 'boolean') return;
    const key = `${identity}\u0000${edge}`;
    const wait = waits.get(key);
    if (wait) {
      if (at !== wait.at || reason === 'layout') wait.owed = true;
      wait.at = at;
      return;
    }
    return tell(key, handler, { edge, at, reason: reason === 'layout' ? 'layout' : 'scroll', timeStamp }, site);
  };
  callback.scrollEdge = { identity, handler };
  return callback;
}

function tell(key, handler, event, site) {
  const result = handler(Object.freeze(event));
  if (!result || typeof result.then !== 'function') return result;
  const wait = { at: event.at, told: event.at, owed: false };
  waits.set(key, wait);
  const settle = () => {
    if (waits.get(key) !== wait) return;
    waits.delete(key);
    const changed = wait.at !== wait.told;
    if (!wait.owed || (!changed && !wait.at)) return;
    // The scroll's current handler; none when it unmounted meanwhile.
    const identity = key.slice(0, key.lastIndexOf('\u0000'));
    let current;
    for (const entry of page.callbacks.values()) if (entry.callback?.scrollEdge?.identity === identity) current = entry.callback.scrollEdge.handler;
    if (!current) return;
    const next = { edge: event.edge, at: wait.at, reason: changed ? 'scroll' : 'layout', timeStamp: Date.now() };
    let again;
    try { again = tell(key, current, next, site); } catch (thrown) { fail(site, thrown, 'threw'); return; }
    if (again && typeof again.then === 'function') Promise.resolve(again).catch(thrown => fail(site, thrown, 'rejected'));
  };
  Promise.resolve(result).then(settle, settle);
  return result;
}

function fail(site, thrown, how) {
  const error = sited(thrown);
  reportHandlerFailure(site, error);
  failHandler(`VIEW_HANDLER: scrollEdgeAction of <${site[1]}> ${how}: ${error instanceof Error ? error.message : String(error)}`);
}
