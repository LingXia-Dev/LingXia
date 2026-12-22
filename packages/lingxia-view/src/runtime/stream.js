// A page reads a stream with `for await` and `result`; the runtime's own resources follow its
// items without taking the one iterator.
const taps = new WeakMap();
export const onStreamData = (stream, fn) => taps.get(stream)(fn);

// Streams share the page endpoint; no timers or independent transport live here.
export function createStream(id, cancel, report, error) {
  let done = false, failure, finalValue, iterator = false, bytes = 0;
  const queue = [], reads = [];
  const listeners = new Set();
  let resolve, reject;
  const result = new Promise((yes, no) => { resolve = yes; reject = no; });
  result.catch(() => {});
  const finish = (ok, value) => {
    if (done) return;
    done = true;
    if (ok) { finalValue = value; resolve(value); }
    else { failure = value; queue.length = 0; bytes = 0; reject(value); }
    for (const read of reads.splice(0)) {
      if (ok) read.resolve({ done: true, value }); else read.reject(value);
    }
    listeners.clear();
  };
  const handle = Object.freeze({
    id, result,
    cancel() { if (!done) cancel(); },
    [Symbol.asyncIterator]() {
      if (iterator) throw Error('VIEW_STREAM: only one iterator is allowed');
      iterator = true;
      return {
        next() {
          if (queue.length) {
            const item = queue.shift(); bytes -= item.bytes;
            return Promise.resolve({ done: false, value: item.value });
          }
          if (done) return failure ? Promise.reject(failure) : Promise.resolve({ done: true, value: finalValue });
          if (reads.length >= 256) return Promise.reject(error('VIEW_LIMIT', 'Too many pending stream reads'));
          return new Promise((resolve, reject) => reads.push({ resolve, reject }));
        },
        return() {
          queue.length = 0; bytes = 0;
          handle.cancel();
          return Promise.resolve({ done: true, value: undefined });
        },
      };
    },
  });
  taps.set(handle, fn => {
    if (!done) listeners.add(fn);
    return () => { listeners.delete(fn); };
  });
  return {
    handle,
    resolve: value => finish(true, value),
    reject: cause => finish(false, cause),
    push(value) {
      if (done) return;
      if (reads.length) reads.shift().resolve({ done: false, value });
      else if (iterator) {
        const size = JSON.stringify(value).length * 2;
        if (queue.length >= 256 || bytes + size > 1048576) {
          cancel(error('E_QUOTA', 'The page read the stream too slowly: 256 items or 1 MiB were waiting', undefined, 'messageBacklogFull'));
          return;
        }
        queue.push({ value, bytes: size }); bytes += size;
      }
      for (const fn of [...listeners]) {
        try { fn(value); } catch (cause) { report(cause); }
      }
    },
  };
}
