((begin, aborted, taken, invalid, watch) => function record(options) {
  const isSignal = value => value && typeof value.aborted === 'boolean' &&
    typeof value.addEventListener === 'function' && typeof value.removeEventListener === 'function';
  options ??= {};
  if (typeof options !== 'object' || Array.isArray(options)) invalid('options must be an object');
  const sampleRate = options.sampleRate ?? 16000;
  const maxDurationMs = options.maxDurationMs ?? 60000;
  const signal = options.signal ?? undefined;
  if (sampleRate !== 16000 && sampleRate !== 24000) invalid('sampleRate must be 16000 or 24000');
  if (!Number.isInteger(maxDurationMs) || maxDurationMs < 1 || maxDurationMs > 600000) {
    invalid('maxDurationMs must be a whole number from 1 to 600000');
  }
  if (signal !== undefined && !isSignal(signal)) invalid('signal must be an AbortSignal');
  const source = begin(sampleRate, maxDurationMs, !signal?.aborted);

  const listeners = new Set();
  let current = Object.freeze({phase: 'opening', durationMs: 0, level: 0});
  let available = 0, done = false, failure, consumed = false, wake, resolve, reject;
  const result = new Promise((yes, no) => { resolve = yes; reject = no; });
  const duration = bytes => Math.floor(bytes * 500 / sampleRate);

  function publish(phase, durationMs, level) {
    const next = current = Object.freeze({phase, durationMs, level});
    for (const tell of [...listeners]) {
      // A listener may end the recording: the rest have heard of that already.
      if (current !== next) return;
      tell(next);
    }
  }
  const state = {
    get: () => current,
    watch: (callback, options) => watch(callback, options, tell => {
      // Its own function, so the same callback can watch twice.
      const listener = value => { try { tell(value); } catch (_) {} };
      if (!done) listeners.add(listener);
      listener(current);
      return () => { listeners.delete(listener); };
    })
  };

  function settle(error, clip) {
    if (done) return;
    done = true;
    failure = error;
    signal?.removeEventListener('abort', abort);
    if (error) {
      reject(error);
      // The caller asked for this one; any other failure nobody handles is reported.
      if (error.code === 'E_ABORT') result.catch(() => {});
    } else resolve(clip);
    publish('ended', clip ? clip.durationMs : current.durationMs, 0);
    listeners.clear();
    wake?.();
  }
  function discard(signal) {
    if (done) return;
    source?.end(true);
    try { signal ? aborted(signal) : aborted(); } catch (error) { settle(error); }
  }
  const abort = () => discard(signal);

  const chunks = {
    [Symbol.asyncIterator]() {
      if (consumed) taken();
      consumed = true;
      // The loop throws what `result` rejects with, so that failure is not an unhandled one.
      result.catch(() => {});
      return (async function* () {
        // 100 ms of 16-bit samples.
        const size = sampleRate / 5;
        let offset = 0;
        while (true) {
          if (failure) throw failure;
          if (done && offset === available) return;
          if (!done && available - offset < size) {
            await new Promise(next => { wake = next; });
            continue;
          }
          const data = await source.read(offset, Math.min(size, available - offset))
            .catch(error => { throw failure ?? error; });
          if (failure) throw failure;
          offset += data.byteLength;
          yield new Uint8Array(data);
        }
      })();
    }
  };

  async function follow() {
    try {
      while (!done) {
        const event = await source.next();
        if (done) return;
        available = event.bytes;
        if (event.path) {
          settle(undefined, {path: event.path, type: 'audio/wav', size: available + 44,
            durationMs: duration(available), sampleRate, endedBy: event.endedBy});
          return;
        }
        if (event.metered) publish('recording', duration(event.metered), event.level);
        else if (available && current.phase === 'opening') publish('recording', 0, 0);
        wake?.();
      }
    } catch (error) { settle(error); }
  }
  if (signal?.aborted) abort();
  else {
    signal?.addEventListener('abort', abort);
    follow();
  }
  return {
    sampleRate, state, chunks, result,
    stop() { if (!done) source.end(false); },
    cancel() { discard(); },
  };
})
