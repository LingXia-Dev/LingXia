import { resourceError } from './errors.js';

const aborted = error => error?.code === 'E_ABORT';
const settle = value => value ?? null;

// Only committed definitions start work; tickets invalidate late results. A reload keeps the
// previous value visible and marks it stale until the new one lands.
export function requestResource(state, report) {
  let definition, mounted = false, ticket = 0, stream, snapshot = state.value;
  const update = patch => { snapshot = { ...snapshot, ...patch }; state.set(snapshot); };
  const stop = () => { const old = stream; stream = undefined; old?.cancel(); };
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
      try {
        const value = await definition.action(...params);
        if (mounted && current === ticket) update({ status: 'done', stale: false, value: settle(value), error: null });
      } catch (error) { failed(current, error); }
      return;
    }
    try {
      const opened = stream = definition.action(...params);
      opened.on('data', value => {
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
    get state() { return snapshot; },
    reload,
    commit(next) {
      const changed = !definition || definition.action !== next.action || definition.key !== next.key || definition.paused !== next.paused;
      definition = next; mounted = true;
      if (!changed) return;
      ticket++;
      stop();
      if (next.paused) {
        if (snapshot.status === 'pending' || snapshot.status === 'streaming') update({ status: 'idle', stale: false });
      } else if (next.action) void reload();
      else update({ status: 'idle', stale: false, value: null, result: null, error: null });
    },
    dispose() { mounted = false; ticket++; stop(); },
  };
}

const unmounted = report => Object.freeze({ ok: false, error: resourceError(Error('VIEW_ACTION: the component is no longer mounted'), report) });

// One action run from handlers: the latest run owns the state, and `run` never rejects. A stream's
// run settles with its return value; `onData` takes its items instead of `value`.
export function actionResource(state, report) {
  let definition, mounted = false, ticket = 0, stream, snapshot = state.value;
  const update = patch => { snapshot = { ...snapshot, ...patch }; state.set(snapshot); };
  const stop = () => {
    const old = stream; stream = undefined;
    if (!old) return false;
    old.cancel();
    return true;
  };
  const runStream = async (current, params) => {
    update({ status: 'pending', value: null, result: null, error: null });
    try {
      const opened = stream = definition.action(...params);
      opened.on('data', value => {
        if (!mounted || current !== ticket) return;
        if (definition.onData) {
          if (snapshot.status !== 'streaming') update({ status: 'streaming' });
          try { definition.onData(value); }
          catch (error) { stop(); ticket++; update({ status: 'failed', error: resourceError(error, report) }); }
        } else update({ status: 'streaming', value: settle(value) });
      });
      const result = settle(await opened.result);
      if (mounted && current === ticket) { stream = undefined; update({ status: 'done', result }); }
      return Object.freeze({ ok: true, value: result });
    } catch (error) {
      const failure = resourceError(error, report);
      if (mounted && current === ticket) {
        stream = undefined;
        update(aborted(error) ? { status: 'canceled' } : { status: 'failed', error: failure });
      }
      return Object.freeze({ ok: false, error: failure });
    }
  };
  return {
    get state() { return snapshot; },
    async run(...params) {
      if (params.length > 1) throw Error('VIEW_ACTION: expected at most one JSON payload');
      if (!mounted || !definition.action) return unmounted(report);
      stop();
      const current = ++ticket;
      if (definition.stream) return runStream(current, params);
      update({ status: 'pending', value: null, error: null });
      try {
        const value = settle(await definition.action(...params));
        if (mounted && current === ticket) update({ status: 'done', value });
        return Object.freeze({ ok: true, value });
      } catch (error) {
        const failure = resourceError(error, report);
        if (mounted && current === ticket) update({ status: 'failed', error: failure });
        return Object.freeze({ ok: false, error: failure });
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
