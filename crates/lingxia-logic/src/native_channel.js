// The `NativeChannel` Logic gets from `native.<route>()`, over the host's send, close and pull.
(function (doSend, doClose, pullNext, reported, heldLimit) {
  const LxError = globalThis[Symbol.for('lingxia.LxError')];
  // Built as the host builds its errors: the fields are set after, so no code check runs.
  const lxError = (failure) => {
    const error = new LxError(String(failure.message || failure.code));
    error.code = failure.code;
    if (failure.code === 'E_ABORT') error.name = 'AbortError';
    else if (failure.code === 'E_TIMEOUT') error.name = 'TimeoutError';
    if (failure.reason != null) error.reason = failure.reason;
    if (failure.data !== undefined) error.data = failure.data;
    return Object.freeze(error);
  };

  /** Each listener as passed, and as it is called: a throw is reported and goes no further. */
  const listeners = new Map();
  const offs = new Set();
  // What arrived before the first listener; null once that is delivered.
  let held = [];
  let draining = false, warned = false, ended = false, settle;
  const closed = new Promise((resolve) => { settle = resolve; });

  const deliver = (value) => {
    for (const listener of [...listeners.values()]) listener(value);
  };
  const dropListeners = () => { for (const off of [...offs]) off(); };
  const receive = (value) => {
    if (held === null) deliver(value);
    else if (held.length < heldLimit) held.push(value);
    else if (!warned) {
      warned = true;
      console.warn(`a native channel holds ${heldLimit} messages nobody has subscribed to; dropping newer ones`);
    }
  };
  // One at a time, so a message arriving meanwhile queues behind. With nobody left to receive
  // them, the rest wait for the next listener.
  const drain = () => {
    draining = false;
    while (held !== null && held.length > 0) {
      if (listeners.size === 0) return;
      deliver(held.shift());
    }
    held = null;
    if (ended) dropListeners();
  };
  const finish = (failure) => {
    ended = true;
    // The other side's last messages came before its close: their listener keeps until it has them.
    if (held === null || held.length === 0) dropListeners();
    settle(Object.freeze(failure == null ? {} : { error: lxError(failure) }));
  };

  (async () => {
    while (!ended) {
      const item = await pullNext();
      if (ended) break;
      if (item.kind === 'data') receive(item.value);
      else finish(item.error);
    }
  })();

  return Object.freeze({
    closed,
    send(payload) {
      if (ended) throw lxError({ code: 'BRIDGE_STREAM_CLOSED', message: 'Channel is closed' });
      doSend(payload);
    },
    onData(listener, options) {
      const signal = options && options.signal;
      const nothingLeft = ended && (held === null || held.length === 0);
      if (nothingLeft || (signal && signal.aborted)) return () => {};
      const off = () => {
        listeners.delete(listener);
        offs.delete(off);
        signal?.removeEventListener?.('abort', off);
      };
      listeners.set(listener, reported(listener));
      offs.add(off);
      if (signal) signal.addEventListener('abort', off, { once: true });
      if (held !== null && !draining) {
        if (held.length === 0) held = null;
        else {
          // After onData returns, so the listener can already hold its unsubscribe.
          draining = true;
          Promise.resolve().then(drain);
        }
      }
      return off;
    },
    close(error) {
      held = null;
      if (ended) {
        dropListeners();
        return;
      }
      const wire = error == null ? undefined : {
        code: String(error.code ?? 'E_INTERNAL'), message: String(error.message ?? ''),
        reason: error.reason, data: error.data,
      };
      finish(wire);
      doClose(wire === undefined ? undefined : JSON.stringify(wire));
    },
  });
})
