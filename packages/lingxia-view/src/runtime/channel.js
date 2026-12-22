export function createChannel(id, send, close, report, error) {
  let closed = false, failure, iterator = false, bytes = 0, settle;
  const queue = [], reads = [], listeners = new Set(), offs = new Set();
  const ended = new Promise(resolve => { settle = resolve; });
  const invoke = (fn, ...values) => { try { fn(...values); } catch (cause) { report(cause); } };
  // `failed` rejects the iterator, sticky, once the messages already accepted are read;
  // `event` is the `error` that `closed` carries.
  const finish = (event, failed, discard) => {
    if (closed) return;
    closed = true; failure = failed;
    if (discard) { queue.length = 0; bytes = 0; }
    for (const read of reads.splice(0)) {
      if (failed) read.reject(failed); else read.resolve({ done: true, value: undefined });
    }
    for (const off of [...offs]) off();
    settle(Object.freeze(event === undefined ? {} : { error: event }));
  };
  // `onData` returns its unsubscribe, which `options.signal` aborting and the close also run.
  const subscribe = (fn, options) => {
    if (typeof fn !== 'function') throw Error('VIEW_CHANNEL: invalid listener');
    const signal = options?.signal;
    if (closed || signal?.aborted) return () => {};
    if (listeners.size >= 256) throw Error('VIEW_LIMIT: too many channel listeners');
    const off = () => { listeners.delete(fn); offs.delete(off); signal?.removeEventListener('abort', off); };
    listeners.add(fn); offs.add(off);
    signal?.addEventListener('abort', off, { once: true });
    // Logic may push its initial message before the open promise's consumer attaches.
    if (!iterator && queue.length) {
      const buffered = queue.splice(0); bytes = 0;
      for (const item of buffered) { if (closed) break; invoke(fn, item.value); }
    }
    return off;
  };
  const handle = Object.freeze({
    id,
    closed: ended,
    send(payload) {
      if (closed) throw error('BRIDGE_STREAM_CLOSED', 'Channel is closed');
      send(payload);
    },
    close(failed) { if (!closed) close(failed); },
    onData(fn, options) { return subscribe(fn, options); },
    [Symbol.asyncIterator]() {
      if (iterator) throw Error('VIEW_CHANNEL: only one iterator is allowed');
      iterator = true;
      return {
        next() {
          if (queue.length) {
            const item = queue.shift(); bytes -= item.bytes;
            return Promise.resolve({ done: false, value: item.value });
          }
          if (closed) return failure ? Promise.reject(failure) : Promise.resolve({ done: true, value: undefined });
          if (reads.length >= 256) return Promise.reject(error('VIEW_LIMIT', 'Too many pending channel reads'));
          return new Promise((resolve, reject) => reads.push({ resolve, reject }));
        },
        return() { handle.close(); return Promise.resolve({ done: true, value: undefined }); },
      };
    },
  });
  return {
    handle,
    /** This end closed it: the iterator ends, and `closed` carries `failed`. */
    closedHere: failed => finish(failed, undefined, true),
    /** Logic closed it; a failure rejects the iterator after the messages already received. */
    finish: failed => finish(failed, failed, false),
    /** The transport failed: what is queued is dropped. */
    reject: cause => finish(cause, cause, true),
    push(value) {
      if (closed) return;
      if (reads.length) reads.shift().resolve({ done: false, value });
      else if (iterator || !listeners.size) {
        const size = JSON.stringify(value).length * 2;
        if (queue.length >= 256 || bytes + size > 1048576) {
          const limit = error('E_QUOTA', 'The page read the channel too slowly: 256 messages or 1 MiB were waiting', undefined, 'messageBacklogFull');
          close(limit, limit);
          return;
        }
        queue.push({ value, bytes: size }); bytes += size;
      }
      for (const fn of [...listeners]) { if (closed) break; invoke(fn, value); }
    },
  };
}
