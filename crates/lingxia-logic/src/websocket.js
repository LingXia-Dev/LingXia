((host) => async function webSocket(url, options) {
  'use strict';
  const { invalid } = host;
  const DONE = { done: true, value: undefined };
  const address = typeof url === 'string' ? url.trim() : url?.href;
  if (typeof address !== 'string') invalid('url must be a string or a URL');
  options ??= {};
  if (typeof options !== 'object' || Array.isArray(options)) invalid('options must be an object');
  const headers = options.headers ?? {};
  if (typeof headers !== 'object' || Array.isArray(headers)) invalid('headers must be an object of strings');
  const fields = Object.entries(headers).filter(([, value]) => value !== undefined && value !== null);
  for (const [name, value] of fields) if (typeof value !== 'string') invalid(`headers.${name} must be a string`);
  const protocols = options.protocols ?? [];
  if (!Array.isArray(protocols) || protocols.some((name) => typeof name !== 'string')) {
    invalid('protocols must be an array of strings');
  }
  const ms = (field, fallback) => {
    const value = options[field] ?? fallback;
    if (!Number.isFinite(value) || value <= 0) invalid(`${field} must be a positive number of milliseconds`);
    return value;
  };
  const startTimeoutMs = ms('startTimeoutMs', 15000);
  const idleTimeoutMs = ms('idleTimeoutMs', 60000);
  const signal = options.signal ?? undefined;
  if (signal !== undefined && (typeof signal.aborted !== 'boolean' ||
      typeof signal.addEventListener !== 'function' || typeof signal.removeEventListener !== 'function')) {
    invalid('signal must be an AbortSignal');
  }
  if (signal?.aborted) host.aborted(signal);

  const caught = (fail) => { try { fail(); } catch (error) { return error; } };
  const socket = host.open(address, JSON.stringify(fields), JSON.stringify(protocols), startTimeoutMs, idleTimeoutMs);
  // `aborted`: why the signal ended it. `lost`: what `messages` and `send` report once it has ended.
  let aborted, lost, phase = 'open', leaving = false;
  const stop = () => {
    aborted = caught(() => host.aborted(signal));
    socket.abort();
  };
  signal?.addEventListener('abort', stop);
  let protocol;
  try {
    protocol = await socket.ready;
    if (aborted) throw aborted;
  } catch (error) {
    signal?.removeEventListener('abort', stop);
    throw aborted ?? error;
  }

  const watchers = new Set();
  const enter = (next) => {
    phase = next;
    for (const tell of [...watchers]) tell(next);
    if (next === 'closed') watchers.clear();
  };
  const closed = socket.closed.then(({ info, cause, silent = false }) => {
    signal?.removeEventListener('abort', stop);
    lost = caught(() => host.lost(info.code, info.reason, info.wasClean, cause, silent));
    enter('closed');
    return Object.freeze(info);
  });

  function close(code = 1000, reason = '') {
    if (code !== 1000 && !(Number.isInteger(code) && code >= 3000 && code <= 4999)) {
      invalid('close code must be 1000 or 3000–4999');
    }
    if (typeof reason !== 'string') invalid('close reason must be a string');
    socket.close(code, reason, phase === 'open' && !aborted);
    if (phase !== 'open' || aborted) return;
    leaving = true;
    enter('closing');
  }

  let taken = false, finished = false, chain = Promise.resolve();
  const step = async () => {
    if (finished) return DONE;
    const data = aborted ? undefined : await socket.read();
    if (finished) return DONE;
    if (!aborted && data !== undefined) {
      return { done: false, value: typeof data === 'string' ? data : new Uint8Array(data) };
    }
    finished = true;
    if (aborted) throw aborted;
    if (leaving) return DONE;
    const { code } = await closed;
    if (aborted) throw aborted;
    if (code === 1000 || code === 1005) return DONE;
    throw lost;
  };
  const reader = {
    next() {
      const run = chain.then(step);
      chain = run.then(() => {}, () => {});
      return run;
    },
    async return(value) {
      finished = true;
      socket.discard();
      close();
      return { done: true, value };
    },
    [Symbol.asyncIterator]() { return this; },
  };

  return {
    url: address,
    protocol,
    closed,
    close,
    state: {
      get: () => phase,
      watch: (callback, options) => host.watch(callback, options, (tell) => {
        // Its own function, so the same callback can watch twice.
        const watcher = (next) => { try { tell(next); } catch (_) {} };
        if (phase !== 'closed') watchers.add(watcher);
        watcher(phase);
        return () => { watchers.delete(watcher); };
      }),
    },
    messages: {
      [Symbol.asyncIterator]() {
        if (taken) host.taken();
        taken = true;
        return reader;
      },
    },
    async send(data) {
      if (aborted) throw aborted;
      if (leaving) host.left();
      if (lost) throw lost;
      if (ArrayBuffer.isView(data) && !(data instanceof Uint8Array)) {
        data = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      }
      if (await socket.send(data)) return;
      if (!aborted) await closed;
      throw aborted ?? lost;
    },
  };
})
