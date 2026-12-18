import { bridgeError, resourceError } from './errors.js';
import { callArguments } from './actions.js';
import { abortReason } from './abort.js';
import { onStreamData } from './stream.js';
import { render } from './state.js';

const aborted = error => error?.code === 'E_ABORT';
const settle = value => value ?? null;

// Only committed definitions start work; tickets invalidate late results. A same-query reload
// keeps the previous value visible and marks it stale until a new value lands (including an empty
// stream reload, which finishes `done` with the prior item still marked `stale`). A new query
// (different action or params) hides the previous query's value immediately during render and
// clears it on commit.
const sameReadQuery = (a, b) => a.action === b.action && a.key === b.key;
const freshPending = Object.freeze({ status: 'pending', stale: false, value: null, result: null, error: null });
const freshIdle = Object.freeze({ status: 'idle', stale: false, value: null, result: null, error: null });

export function readResource(state, report) {
  let definition, mounted = false, ticket = 0, stream, call, snapshot = state.value, rendered;
  const update = patch => { snapshot = { ...snapshot, ...patch }; state.set(snapshot); };
  // A load superseded or unmounted is canceled, so Logic stops working on it.
  const stop = () => {
    const old = stream; stream = undefined; old?.cancel();
    const calling = call; call = undefined; calling?.abort(abortReason('The read was superseded'));
  };
  const failed = (current, error) => {
    if (mounted && current === ticket) update({ status: 'failed', stale: snapshot.value !== null, error: resourceError(error, report) });
  };
  const reload = async () => {
    if (!mounted || !definition.action || definition.paused) return;
    stop();
    const current = ++ticket;
    update({ status: 'pending', stale: snapshot.value !== null, error: null, result: null });
    const params = definition.params === undefined ? [] : [definition.params];
    if (!definition.stream) {
      const controller = call = new AbortController();
      try {
        const value = await definition.action(definition.params, { signal: controller.signal });
        if (call === controller) call = undefined;
        if (mounted && current === ticket) update({ status: 'done', stale: false, value: settle(value), error: null });
      } catch (error) {
        if (call === controller) call = undefined;
        failed(current, error);
      }
      return;
    }
    try {
      const opened = stream = definition.action(...params);
      onStreamData(opened, value => {
        if (mounted && current === ticket) update({ status: 'streaming', stale: false, value: settle(value) });
      });
      const result = await opened.result;
      if (mounted && current === ticket) { stream = undefined; update({ status: 'done', result: settle(result) }); }
    } catch (error) {
      if (current === ticket) stream = undefined;
      failed(current, error);
    }
  };
  return {
    get state() {
      if (render.active && rendered && definition && !sameReadQuery(rendered, definition)) {
        return rendered.paused || !rendered.action ? freshIdle : freshPending;
      }
      return snapshot;
    },
    render(next) {
      rendered = next;
      return Boolean(definition && !sameReadQuery(next, definition));
    },
    reload,
    commit(next) {
      const prev = definition;
      const queryChanged = Boolean(prev && !sameReadQuery(prev, next));
      const changed = !prev || queryChanged || prev.paused !== next.paused;
      definition = next; mounted = true; rendered = undefined;
      if (!changed) return;
      ticket++;
      stop();
      if (queryChanged) snapshot = { status: 'idle', stale: false, value: null, result: null, error: null };
      if (next.paused) {
        if (queryChanged || snapshot.status === 'pending' || snapshot.status === 'streaming') update({ status: 'idle', stale: false });
      } else if (next.action) void reload();
      else update({ status: 'idle', stale: false, value: null, result: null, error: null });
    },
    dispose() { mounted = false; ticket++; stop(); },
  };
}

// Unmounting is a cancel, so a late `run` is too.
const unmounted = report => Object.freeze({ ok: false, error: resourceError(bridgeError('E_ABORT', 'The component is no longer mounted'), report) });

// One action run from handlers: the latest run owns the state, and `run` never rejects. A stream's
// run settles with its return value; `onData` takes its items instead of `value`.
export function actionResource(state, report) {
  let definition, mounted = false, ticket = 0, stream, call, snapshot = state.value;
  const update = patch => { snapshot = { ...snapshot, ...patch }; state.set(snapshot); };
  // Cancels what is in flight; false when nothing was.
  const stop = () => {
    const old = stream, calling = call; stream = call = undefined;
    old?.cancel();
    calling?.abort(abortReason('The call was canceled'));
    return old !== undefined || calling !== undefined;
  };
  // A cancel by the caller's signal, or by `cancel()`, is `E_ABORT`; a signal that timed out
  // (`AbortSignal.timeout`) is a failure, `E_TIMEOUT`, so the page can say so.
  const failureOf = (error, signal) => {
    if (!signal?.aborted) return resourceError(error, report);
    if (signal.reason?.name === 'TimeoutError') return resourceError(bridgeError('E_TIMEOUT', 'The call timed out'), report);
    return resourceError(aborted(error) ? error : abortReason('The call was canceled'), report);
  };
  const runStream = async (current, params, signal) => {
    update({ status: 'pending', value: null, result: null, error: null });
    // `onData` throwing fails this run; the cancel it sends only stops the stream upstream, so
    // the run settles with that failure, not with the cancel.
    let local;
    try {
      const opened = stream = definition.action(params, { signal });
      onStreamData(opened, value => {
        if (!mounted || current !== ticket) return;
        if (definition.onData) {
          if (snapshot.status !== 'streaming') update({ status: 'streaming' });
          try { definition.onData(value); }
          catch (error) {
            local = resourceError(error, report);
            stop(); ticket++; update({ status: 'failed', error: local });
          }
        } else update({ status: 'streaming', value: settle(value) });
      });
      const result = settle(await opened.result);
      if (local) return Object.freeze({ ok: false, error: local });
      if (mounted && current === ticket) { stream = undefined; update({ status: 'done', result }); }
      return Object.freeze({ ok: true, value: result });
    } catch (error) {
      if (local) return Object.freeze({ ok: false, error: local });
      const failure = failureOf(error, signal);
      if (mounted && current === ticket) {
        stream = undefined;
        update(aborted(failure) ? { status: 'canceled' } : { status: 'failed', error: failure });
      }
      return Object.freeze({ ok: false, error: failure });
    }
  };
  return {
    get state() { return snapshot; },
    async run(...args) {
      if (!mounted || !definition.action) return unmounted(report);
      // Invalid arguments never start a run or supersede the current one.
      let input;
      try {
        input = callArguments(args);
      } catch (cause) {
        const error = resourceError(cause, report);
        return Object.freeze({ ok: false, error });
      }
      stop();
      const current = ++ticket;
      const { params, signal: given } = input;
      const controller = new AbortController();
      const signal = controller.signal;
      // Forwarded for this run only: a signal that outlives many runs (a component's) keeps nothing.
      const forward = () => controller.abort(given.reason);
      if (given?.aborted) forward();
      else given?.addEventListener('abort', forward, { once: true });
      try {
        if (definition.stream) return await runStream(current, params, signal);
        call = controller;
        update({ status: 'pending', value: null, error: null });
        try {
          const value = settle(await definition.action(params, { signal }));
          if (call === controller) call = undefined;
          if (mounted && current === ticket) update({ status: 'done', value });
          return Object.freeze({ ok: true, value });
        } catch (error) {
          if (call === controller) call = undefined;
          const failure = failureOf(error, signal);
          if (mounted && current === ticket) update(aborted(failure) ? { status: 'canceled' } : { status: 'failed', error: failure });
          return Object.freeze({ ok: false, error: failure });
        }
      } finally {
        given?.removeEventListener('abort', forward);
      }
    },
    cancel() {
      if (!stop()) return;
      ticket++;
      update({ status: 'canceled' });
    },
    commit(next) {
      if (definition && definition.action !== next.action) {
        ticket++;
        stop();
        update({ status: 'idle', value: null, result: null, error: null });
      }
      definition = next; mounted = true;
    },
    dispose() { mounted = false; ticket++; stop(); },
  };
}
