(function () {
  const pageDefinitions = new Map();
  let hostWindowFocused = true;
  const hostFocusListeners = new Set();
  Object.defineProperty(globalThis, "__lxSetHostFocus", {
    value: (focused) => {
      const next = Boolean(focused);
      if (hostWindowFocused === next) return;
      hostWindowFocused = next;
      for (const listener of [...hostFocusListeners]) listener(next);
    },
    configurable: true,
  });
  function createSensors(service, clock, report) {
    const streams = new Set();
    let visible = false, focused = false, retired = false;
    const kinds = ["motion", "compass", "accelerometer", "gyroscope", "shake"];
    const backlog = 256;
    function failure(code) {
      const error = new globalThis[Symbol.for("lingxia.LxError")]("Sensor operation failed: " + code);
      error.code = code;
      if (code === "E_ABORT") error.name = "AbortError";
      if (code === "E_TIMEOUT") error.name = "TimeoutError";
      return error;
    }
    const range = (min, max) => [v => Number.isInteger(v) && v >= min && v <= max, `a whole number from ${min} to ${max}`];
    const takes = {
      signal: [v => v instanceof AbortSignal, "an AbortSignal"],
      axes: [v => v === "screen" || v === "device", "'screen' or 'device'"],
      intervalMs: range(10, 1000),
      buffered: [v => typeof v === "boolean", "a boolean"],
      smoothingMs: range(0, 2000),
      cooldownMs: range(0, 60000),
    };
    function check(call, kind, options) {
      const offered = call === "read" ? kinds.filter(k => k !== "shake") : kinds;
      if (!offered.includes(kind)) {
        throw new TypeError(`page.sensors.${call} takes ${offered.map(k => `'${k}'`).join(", ")}; got ${typeof kind === "string" ? `'${kind}'` : typeof kind}`);
      }
      const where = `page.sensors.${call}('${kind}')`;
      if (!options || typeof options !== "object" || Array.isArray(options)) throw new TypeError(`${where}: options must be an object`);
      const names = ["signal"];
      if (kind === "shake") names.push("cooldownMs");
      else names.push("axes");
      if (call === "open" && kind !== "shake") names.push("intervalMs", "buffered");
      if (call === "open" && (kind === "motion" || kind === "compass")) names.push("smoothingMs");
      for (const name of Object.keys(options)) {
        if (!names.includes(name)) throw new TypeError(`${where} has no option '${name}'; it takes ${names.join(", ")}`);
        const [valid, wanted] = takes[name];
        if (options[name] !== undefined && !valid(options[name])) throw new TypeError(`${where}: ${name} must be ${wanted}`);
      }
    }
    function freeze(value) {
      if (value && typeof value === "object") {
        for (const child of Object.values(value)) freeze(child);
        Object.freeze(value);
      }
      return value;
    }
    function notify(listeners, value) {
      for (const entry of [...listeners]) {
        if (!listeners.has(entry)) continue;
        try { Promise.resolve(entry.fn(value)).catch(report); } catch (error) { report(error); }
      }
    }
    function start(kind, options, once) {
      const listeners = new Set(), watchers = new Set(), failures = new Set(), queue = [];
      const { signal, ...params } = options;
      const request = JSON.stringify({ kind, ...params, ...(once ? { once } : {}) });
      const keepsAll = params.buffered || kind === "shake";
      const interval = once ? 20 : keepsAll ? Math.max(params.intervalMs ?? 0, 50) : params.intervalMs ?? 100;
      let key = 0, suspended = 0, retry = 100, settle = 20, timer, timeout, terminal = false, iterated = false, watched = false, waiter, rejected;
      let state = Object.freeze({ status: "pending", error: null });
      function change(status, error = null) {
        if (state.status === status) return;
        state = Object.freeze({ status, error });
        notify(watchers, state);
      }
      function listen(name, set, fn, opts) {
        if (typeof fn !== "function") throw new TypeError(`page.sensors: ${name} takes a function`);
        const abort = opts?.signal;
        if (abort?.aborted) return () => {};
        const entry = { fn, stop() {
          set.delete(entry);
          abort?.removeEventListener("abort", entry.stop);
        } };
        if (set !== listeners) watched = true;
        set.add(entry);
        abort?.addEventListener("abort", entry.stop, { once: true });
        if (set === watchers) notify(new Set([entry]), state);
        if (set === failures && state.error) Promise.resolve().then(tell);
        else if (terminal) entry.stop();
        return entry.stop;
      }
      // Each listener hears of the failure once, those that come too late included.
      function tell() {
        for (const entry of [...failures]) {
          if (!failures.has(entry)) continue;
          entry.stop();
          notify(new Set([entry]), state.error);
        }
      }
      function native(op) {
        const svc = service();
        if (!svc?._sensor) return { error: "E_NOT_SUPPORTED" };
        try { return JSON.parse(svc._sensor(op, key || suspended, request)); }
        catch { return { error: "E_IO" }; }
      }
      function release() {
        clock().clearTimeout(timer);
        if (!terminal && kind === "shake" && key) {
          native("suspend");
          suspended = key;
        } else if (key || (terminal && suspended)) {
          native("close");
          suspended = 0;
        }
        key = 0;
        settle = 20;
        if (!params.buffered) queue.length = 0;
      }
      function finish(code) {
        if (terminal) return;
        terminal = true;
        streams.delete(sync);
        release();
        queue.length = 0;
        clock().clearTimeout(timeout);
        signal?.removeEventListener("abort", abort);
        if (code) rejected = failure(code);
        change(code ? "failed" : "closed", code ? Object.freeze({ code, message: rejected.message }) : null);
        if (code && !once) {
          // Whoever opened it may still be attaching its listeners.
          Promise.resolve().then(() => {
            if (!watched && !iterated) {
              console.warn(`page.sensors.open('${kind}') failed with ${code} and nobody listens; use onError`);
            }
            tell();
          });
        }
        if (waiter) {
          if (rejected) waiter.reject(rejected);
          else waiter.resolve({ done: true });
          rejected = waiter = null;
        }
        for (const entry of [...listeners, ...watchers, ...(code ? [] : failures)]) entry.stop();
      }
      function abort() {
        if (!once) return finish();
        finish(signal.reason?.name === "TimeoutError" || signal.reason?.code === "E_TIMEOUT" ? "E_TIMEOUT" : "E_ABORT");
      }
      // Native refuses until the page and its app are on screen. A JS show or focus
      // change retries at once. The timer covers a native show that sends neither.
      function wait() {
        release();
        if (terminal || !visible) return;
        timer = clock().setTimeout(sync, retry);
        if (!once) retry = Math.min(retry * 2, 1000);
      }
      function pause() {
        release();
        retry = 100;
        change("paused");
        wait();
      }
      // The page left before its JS teardown ran.
      function leave() { finish(once ? "E_ABORT" : undefined); }
      function deliver(sample) {
        if (waiter) {
          waiter.resolve({ done: false, value: sample });
          waiter = null;
        } else if (iterated) {
          if (!keepsAll) queue.length = 0;
          else if (queue.length === backlog) queue.shift();
          queue.push(sample);
        }
        notify(listeners, sample);
      }
      function poll() {
        if (terminal || !key) return;
        const result = native("poll");
        if (result.error === "E_ABORT" && !once) return pause();
        if (result.error === "E_INVALID_STATE") return leave();
        if (result.error) return finish(result.error);
        // A value nobody has taken yet is no longer true once the source went silent.
        if (result.pending && !keepsAll) queue.length = 0;
        change(result.pending ? "pending" : "active");
        for (const sample of result.samples ?? []) {
          if (terminal || !key) return;
          deliver(freeze(sample));
          if (once) return finish();
        }
        if (terminal || !key) return;
        // Look often for the first value, then ever less: a silent sensor may stay silent.
        timer = clock().setTimeout(poll, result.pending ? Math.min(settle, interval) : interval);
        settle = result.pending ? settle * 2 : 20;
      }
      function sync() {
        if (terminal) return;
        if (retired) return leave();
        if (!visible || (kind === "shake" && !focused)) {
          if (once) return finish("E_ABORT");
          release();
          return change("paused");
        }
        if (!service() || key) return;
        clock().clearTimeout(timer);
        const result = native("open");
        if (result.error === "E_ABORT") return wait();
        if (result.error === "E_INVALID_STATE") return leave();
        if (result.error) return finish(result.error);
        suspended = 0;
        retry = 100;
        key = result.key;
        change("pending");
        if (key) timer = clock().setTimeout(poll, 0);
      }
      const stream = Object.freeze({
        state: Object.freeze({ get: () => state, watch: (fn, opts) => listen("state.watch", watchers, fn, opts) }),
        onSample: (fn, opts) => listen("onSample", listeners, fn, opts),
        onError: (fn, opts) => listen("onError", failures, fn, opts),
        close() { finish(); },
        [Symbol.asyncIterator]() {
          if (iterated) throw failure("E_INVALID_STATE");
          iterated = true;
          return {
            next() {
              if (waiter) return Promise.reject(failure("E_INVALID_STATE"));
              if (rejected) { const error = rejected; rejected = null; return Promise.reject(error); }
              if (terminal) return Promise.resolve({ done: true });
              if (queue.length) return Promise.resolve({ done: false, value: queue.shift() });
              return new Promise((resolve, reject) => { waiter = { resolve, reject }; });
            },
            async return() { finish(); return { done: true }; },
          };
        },
      });

      if (retired || (once && !visible)) finish("E_INVALID_STATE");
      else if (signal?.aborted) abort();
      // setup may run before PageSvc exists. The frozen host snapshot is already available.
      else if (globalThis.lx?.supports?.("device.sensors." + kind) === false) finish("E_NOT_SUPPORTED");
      else if (streams.size >= 32) finish("E_QUOTA");
      else {
        streams.add(sync);
        signal?.addEventListener("abort", abort, { once: true });
        if (once) timeout = clock().setTimeout(() => finish("E_TIMEOUT"), 5000);
        sync();
      }
      return stream;
    }
    return {
      update(show, focus, end = false) {
        visible = show;
        focused = focus;
        retired = retired || end;
        for (const sync of [...streams]) sync();
      },
      api: Object.freeze({
        open(kind, options = {}) {
          check("open", kind, options);
          return start(kind, options, false);
        },
        async read(kind, options = {}) {
          check("read", kind, options);
          const stream = start(kind, options, true);
          try { return (await stream[Symbol.asyncIterator]().next()).value; }
          finally { stream.close(); }
        },
      }),
    };
  }

  // A page used at the wrong time fails as any `lx` call does: an LxError a caller branches on.
  function invalidState(message, reason) {
    const LxError = globalThis[Symbol.for("lingxia.LxError")];
    const error = new LxError(message);
    error.code = "E_INVALID_STATE";
    if (reason) error.reason = reason;
    return error;
  }
  // setData batching keeps real time. The timer globals are installed after
  // this script runs, so the Logic worker calls the hidden capture hook right
  // after the timer module is initialised — before app code, and so before a
  // test clock, can replace them. A faked clock then never holds View updates.
  let realTimers = null;
  function captureTimers() {
    const set = globalThis.setTimeout;
    const clear = globalThis.clearTimeout;
    if (typeof set !== "function" || typeof clear !== "function") {
      throw new Error("setData: timers are not available to capture");
    }
    realTimers = { set, clear };
  }
  // The `lx` a page's View requests run against: a plugin page's own scope.
  function lxOf(svc) {
    const pluginId = svc && svc._pluginId;
    const scopes = globalThis.__LX_PLUGIN_SCOPES__;
    return pluginId && scopes && scopes[pluginId] ? scopes[pluginId] : lx;
  }
  // A View `<link to>`: `{ back: n }` or a target of `lx.nav.go`, settled
  // once the destination is on screen. A link to where its page already is does nothing,
  // unless it replaces: a replace reloads the page.
  Object.defineProperty(globalThis, "__lxNavForView", {
    value: async (target, svc) => {
      const scopedLx = lxOf(svc);
      if (target.back !== undefined) return scopedLx.nav.back(target.back);
      const here = svc && svc.page;
      if (here && target.app === undefined && target.replace !== true && (target.tab !== undefined
        ? target.tab === here.name
        : target.page === here.name && isDeepEqual(target.params || {}, here.params || {}))) return;
      const { replace, ...to } = target;
      const went = replace === true ? scopedLx.nav.go(to, { replace: true }) : scopedLx.nav.go(to);
      await (went && went.opened ? went.opened : went);
    },
    configurable: true,
  });
  Object.defineProperty(globalThis, "__lxCaptureTimers", {
    value: captureTimers,
    enumerable: false,
    writable: false,
    configurable: true,
  });
  function timers() {
    if (!realTimers) {
      throw new Error("setData: timers were not captured when the Logic worker started");
    }
    return realTimers;
  }
  function setTimer(fn, delay) {
    return timers().set(fn, delay);
  }
  function clearTimer(id) {
    return timers().clear(id);
  }

  function createPageInstance(definition, pagePath, pageInstanceId, gpu, lifetime = new AbortController()) {
    const pageConfig = definition && definition.config;
    if (!pageConfig || typeof pageConfig !== "object") {
      throw new Error("Invalid page configuration");
    }
    assertPageData(pageConfig.data || {});
    // Only hooks and the `actions` object reach the service, so a page's own
    // names never shadow the runtime's members.
    const svcConfig = { actions: {} };
    const refreshes = Symbol.for("lingxia.pageRefreshes");
    if (refreshes in pageConfig) Object.defineProperty(svcConfig, refreshes, { value: pageConfig[refreshes] });
    for (const [key, value] of Object.entries(pageConfig)) {
      if (key === "data" || key === "route") continue;
      if (key === "actions") {
        Object.assign(svcConfig.actions, value);
      } else if (PAGE_HOOKS.includes(key) && typeof value === "function") {
        svcConfig[key] = value;
      } else {
        throw new TypeError(`Page config: '${key}' is not a lifecycle hook; put View-callable functions under actions`);
      }
    }
    const pageSvc = new PageSvc(
      svcConfig,
      pagePath,
      pageInstanceId || "",
    );

    pageSvc.data = cloneJsonValue(pageConfig.data || {});
    pageSvc.route = pageConfig.route;

    // Aborted as the page unloads — just before `onUnload` runs, or when the
    // page is retired without one — so work the page started (a fetch, a
    // subscription) stops with it instead of resolving into a page that is gone.
    Object.defineProperty(pageSvc, "signal", {
      value: lifetime.signal,
      enumerable: false,
      writable: false,
      configurable: false,
    });

    let updateTimer = null;
    const pendingBaseState = new Map();
    const pendingOps = new Map();
    let pendingCallbacks = [];
    let disposed = false;
    let submitted = Promise.resolve();
    const flushWaiters = new Set();
    const rejectFlushes = (error) => {
      for (const waiter of flushWaiters) waiter.reject(error);
      flushWaiters.clear();
    };
    // Writes of one Logic task go together. A GPU View paces its own frames and keeps only
    // the newest state, so they leave when the task ends; a WebView applies each batch to its
    // DOM, so writes within 16 ms of the first unsent one wait and leave together.
    const BATCH_DELAY = gpu ? 0 : 16;

    // A listener that throws is the page's bug: report it, never let it cut
    // the runtime's own teardown short. Aborting twice is a no-op.
    pageSvc._abortLifetime = function () {
      try {
        lifetime.abort();
      } catch (error) {
        console.error("A page's signal abort listener threw:", error);
      }
    };

    pageSvc._cancelPendingSetData = function () {
      disposed = true;
      rejectFlushes(invalidState("Page unloaded before its state was flushed", "pageUnloaded"));
      clearTimer(updateTimer);
      updateTimer = null;
      pendingBaseState.clear();
      pendingOps.clear();
      pendingCallbacks = [];
      pageSvc._abortLifetime();
    };

    pageSvc.setData = function (updates) {
      if (disposed) {
        return;
      }
      if (!updates || typeof updates !== "object") {
        throw new Error("setData: Invalid updates");
      }

      assertPageData(updates);
      const self = this;

      try {
        for (const [path, value] of Object.entries(updates)) {
          applyUpdate(self.data, pendingBaseState, pendingOps, path, value);
        }
      } catch (err) {
        throw err;
      }

      if (updateTimer === null) {
        updateTimer = setTimer(submitPending, BATCH_DELAY);
      }
    };

    function submitPending() {
      updateTimer = null;
      if (disposed) {
        return;
      }
      const ops = Array.from(pendingOps.values()).map(toJsonPatchOp);
      const callbacks = pendingCallbacks;

      pendingBaseState.clear();
      pendingOps.clear();
      pendingCallbacks = [];

      // Every flush includes earlier batches, including batches already in flight.
      // A failed batch has already rejected its waiters; later batches stand alone.
      const previous = submitted.catch(() => {});
      // Native reports one of "acked" | "deferred" | "dropped". It calls back on
      // every terminal path, so only the status tells an acknowledgement apart
      // from a write the View will never see.
      const current = ops.length === 0 ? Promise.resolve("acked") : new Promise((resolve, reject) => {
        try {
          // A GPU View walks the ops in place; a WebView takes them as frame text.
          Promise.resolve(pageSvc._setData(gpu ? ops : JSON.stringify(ops), resolve)).catch(reject);
        } catch (error) {
          reject(error);
        }
      });
      submitted = Promise.all([previous, current]).then(([, status]) => {
        callbacks.forEach((cb) => cb(status));
      });
      submitted.catch((error) => {
        rejectFlushes(error);
        console.error("Error in setData:", error);
      });
    }

    pageSvc.flush = function () {
      if (disposed) return Promise.reject(invalidState("Cannot flush an unloaded page", "pageUnloaded"));
      return new Promise((resolve, reject) => {
        const waiter = { reject };
        flushWaiters.add(waiter);
        pendingCallbacks.push((status) => {
          flushWaiters.delete(waiter);
          // "deferred" still reaches the View, through the bridge-ready
          // snapshot rather than this patch. "dropped" never does.
          if (status === "dropped") {
            reject(invalidState("Page state was discarded before the View received it", "pageUnloaded"));
            return;
          }
          resolve();
        });
        // Submit now rather than when the batch would leave.
        clearTimer(updateTimer);
        submitPending();
      });
    };

    // What the opener's `result` resolves with. It settles once, when the page is closed (before
    // its `onUnload` runs): `{ status: 'ok', value }` when a result was set, otherwise
    // `{ status: 'canceled', reason }`. `setResult` answers whether it still counts.
    let result = null;
    let settleOpener = null;
    let closed = false;

    pageSvc.setResult = function (value) {
      assertPageData(value);
      if (closed) return false;
      result = { value: cloneJsonValue(value) };
      return true;
    };

    pageSvc.close = function (value) {
      if (arguments.length > 0) pageSvc.setResult(value);
      if (pageSvc.surface) return pageSvc.surface.close();
      pageSvc._leave();
      return Promise.resolve();
    };

    pageSvc._bindResult = function () {
      if (settleOpener) settleOpener({ status: "canceled", reason: "opener" });
      result = null;
      closed = false;
      return new Promise((resolve) => {
        settleOpener = resolve;
      });
    };

    // A replacing page takes over the opener and the result it is owed.
    pageSvc._handOver = function (target) {
      const settle = settleOpener;
      settleOpener = null;
      const opener = pageSvc.opener;
      delete pageSvc.opener;
      target._adopt(opener, settle);
    };

    pageSvc._adopt = function (opener, settle) {
      if (settleOpener) settleOpener({ status: "canceled", reason: "opener" });
      result = null;
      closed = false;
      settleOpener = settle;
      if (opener) pageSvc.opener = opener;
      else delete pageSvc.opener;
    };

    pageSvc._settleResult = function (reason) {
      closed = true;
      const settle = settleOpener;
      settleOpener = null;
      if (!settle) return;
      settle(result ? { status: "ok", value: result.value } : { status: "canceled", reason });
    };

    // `page.update`: the writes its recipe made join the batch.
    pageSvc._applyChanges = function (changes) {
      if (disposed) return;
      for (const [segments, value] of changes) {
        applyUpdateSegments(pageSvc.data, pendingBaseState, pendingOps, segments, value);
      }
      if (changes.length > 0 && updateTimer === null) {
        updateTimer = setTimer(submitPending, BATCH_DELAY);
      }
    };

    pageSvc.setPath = function (path, value) {
      return pageSvc.setData({ [pathSegmentsToKey(path)]: value });
    };

    pageSvc.setDataPath = function (path, value) {
      if (typeof path !== "string" || !path) {
        throw new Error("setDataPath: Invalid path");
      }
      return pageSvc.setData({ [path]: value });
    };

    return pageSvc;
  }

  const PAGE_BRAND = Symbol.for("lingxia.page");
  const PAGE_HOOKS = ["onLoad", "onParams", "onShow", "onReady", "onHide", "onUnload", "onRefresh"];
  const DEFINITION_KEYS = new Set(["params", "result", "messages", "errors", "data", "follow", "setup", "actions", "opens"]);

  // `definePage({ data, setup(page) { return { onLoad, actions } } })`, or
  // `definePage({ data, actions: page => ({ … }) })`. The hooks and actions
  // become the config a `PageSvc` runs, so dispatch is the same as for any
  // page; `page` is what they close over.
  function instantiateDefinedPage(definition, pagePath, pageInstanceId, gpu, identityJson) {
    const def = definition.config;
    for (const key of Object.keys(def)) {
      if (!DEFINITION_KEYS.has(key)) {
        throw new TypeError(`definePage: unknown key '${key}'; a page declares params, result, messages, errors, data, follow, and setup or actions`);
      }
    }
    if (def.setup !== undefined && typeof def.setup !== "function") {
      throw new TypeError("definePage: setup must be a function");
    }
    if (def.setup !== undefined && def.actions !== undefined) {
      throw new TypeError("definePage: give setup or actions, not both; with setup, return actions from it");
    }
    assertPageData(def.data || {});
    const followed = followEntries(def.follow, def.data || {});
    const identity = identityJson ? JSON.parse(identityJson) : {};
    const lifetime = new AbortController();
    let svc = null;
    let initial = cloneJsonValue(def.data || {});
    let params = identity.params || {};
    let updating = false;
    let warnedUnloaded = false;
    let pageNative = null;
    // `page.refresh()` callers, settled by the next `onRefresh` to finish.
    let refreshWaiters = [];
    const settleRefresh = (error) => {
      const waiters = refreshWaiters;
      refreshWaiters = [];
      for (const waiter of waiters) {
        if (error === undefined) waiter.resolve();
        else waiter.reject(error);
      }
    };
    lifetime.signal.addEventListener("abort", () => {
      if (refreshWaiters.length > 0) {
        settleRefresh(invalidState("Page unloaded before its refresh finished", "pageUnloaded"));
      }
    }, { once: true });

    function live() {
      if (!svc) throw invalidState("page: not available until setup has returned");
      return svc;
    }

    function native() {
      return globalThis.__LX_PAGE_NATIVE__;
    }

    const navigationBar = Object.freeze({
      update(patch) {
        return native().navigationBarUpdate(pageInstanceId, patch);
      },
    });

    // The lock holds while this page is current and ends when it unloads.
    const orientation = Object.freeze({
      lock(value) {
        native().orientationLock(pageInstanceId, value);
      },
      unlock() {
        native().orientationLock(pageInstanceId);
      },
    });

    // Size class only. A watcher starts with the current value and goes with the page.
    const env = Object.freeze({
      get() {
        const current = native().env();
        return { sizeClass: current.sizeClass, canDock: current.canDock };
      },
      watch(callback, options) {
        if (typeof callback !== "function") {
          throw new TypeError("page.env.watch takes a callback");
        }
        const signal = subscriptionSignal(options);
        if (lifetime.signal.aborted || (signal && signal.aborted)) return () => {};
        let stopped = false;
        const off = native().envWatch((context) => {
          const parsed = typeof context === "string" ? JSON.parse(context) : context;
          if (!stopped) callback({ sizeClass: parsed.sizeClass, canDock: parsed.canDock });
        });
        const stop = () => {
          if (stopped) return;
          stopped = true;
          lifetime.signal.removeEventListener("abort", stop);
          if (signal) signal.removeEventListener("abort", stop);
          off();
        };
        lifetime.signal.addEventListener("abort", stop, { once: true });
        if (signal) signal.addEventListener("abort", stop, { once: true });
        const current = native().env();
        callback({ sizeClass: current.sizeClass, canDock: current.canDock });
        return stop;
      },
    });

    // Page timers run on the page's clock: the runtime's timers, or a test's own through `mount`.
    // `page.visible`: on screen as setup runs when a navigation is bringing the page in.
    let shown = identity.visible !== false;
    let isFocused = shown && hostWindowFocused;
    const sensors = createSensors(() => svc, clock, error => reportHookFailure("sensors", error));
    sensors.update(shown, isFocused);
    const resumers = new Set();
    const visibleWatchers = new Set();
    const focusedWatchers = new Set();
    function syncFocused() {
      const next = shown && hostWindowFocused;
      if (isFocused === next) return;
      isFocused = next;
      sensors.update(shown, isFocused);
      for (const watcher of [...focusedWatchers]) watcher(next);
    }
    const onHostFocus = () => syncFocused();
    hostFocusListeners.add(onHostFocus);
    lifetime.signal.addEventListener("abort", () => {
      hostFocusListeners.delete(onHostFocus);
    }, { once: true });
    function setShown(value) {
      if (shown === value) return;
      shown = value;
      sensors.update(shown, shown && hostWindowFocused);
      for (const watcher of [...visibleWatchers]) watcher(value);
      syncFocused();
    }
    const visible = Object.freeze({
      get() {
        return shown;
      },
      watch(callback, options) {
        if (typeof callback !== "function") {
          throw new TypeError("page.visible.watch takes a callback");
        }
        const signal = subscriptionSignal(options);
        if (lifetime.signal.aborted || (signal && signal.aborted)) return () => {};
        const watcher = (value) => callback(value);
        const stop = () => {
          if (!visibleWatchers.delete(watcher)) return;
          lifetime.signal.removeEventListener("abort", stop);
          if (signal) signal.removeEventListener("abort", stop);
        };
        visibleWatchers.add(watcher);
        lifetime.signal.addEventListener("abort", stop, { once: true });
        if (signal) signal.addEventListener("abort", stop, { once: true });
        callback(shown);
        return stop;
      },
    });
    const focused = Object.freeze({
      get() {
        return isFocused;
      },
      watch(callback, options) {
        if (typeof callback !== "function") {
          throw new TypeError("page.focused.watch takes a callback");
        }
        const signal = subscriptionSignal(options);
        if (lifetime.signal.aborted || (signal && signal.aborted)) return () => {};
        const watcher = (value) => callback(value);
        const stop = () => {
          if (!focusedWatchers.delete(watcher)) return;
          lifetime.signal.removeEventListener("abort", stop);
          if (signal) signal.removeEventListener("abort", stop);
        };
        focusedWatchers.add(watcher);
        lifetime.signal.addEventListener("abort", stop, { once: true });
        if (signal) signal.addEventListener("abort", stop, { once: true });
        callback(isFocused);
        return stop;
      },
    });
    function clock() {
      return globalThis.__LX_PAGE_CLOCK__ || { setTimeout, clearTimeout };
    }
    function reportTimerFailure(hook, error) {
      reportHookFailure(hook, error);
    }
    function reportHookFailure(hook, error) {
      const report = globalThis.__LX_REPORT_FAILURE__;
      if (typeof report === "function") {
        report({ error, source: { kind: "hook", hook } }, { name: page.name, instance: pageInstanceId });
      } else {
        console.error(`page.${hook} in '${page.name}' failed:`, error);
      }
    }
    function runTimerFn(hook, fn) {
      try {
        return Promise.resolve(fn()).catch((error) => reportTimerFailure(hook, error));
      } catch (error) {
        reportTimerFailure(hook, error);
        return Promise.resolve();
      }
    }
    function timerDelay(method, ms, fn) {
      if (typeof ms !== "number" || !(ms >= 0) || !Number.isFinite(ms)) {
        throw new TypeError(`page.${method} takes a delay in ms: page.${method}(1000, () => { … })`);
      }
      if (typeof fn !== "function") throw new TypeError(`page.${method} takes a function: page.${method}(1000, () => { … })`);
    }

    const idleTimer = Object.freeze({ cancel() {} });
    const timers = Object.freeze({
      after(ms, fn) {
        timerDelay("after", ms, fn);
        if (lifetime.signal.aborted) return idleTimer;
        const id = clock().setTimeout(() => {
          lifetime.signal.removeEventListener("abort", stop);
          runTimerFn("after", fn);
        }, ms);
        function stop() {
          clock().clearTimeout(id);
          lifetime.signal.removeEventListener("abort", stop);
        }
        lifetime.signal.addEventListener("abort", stop, { once: true });
        return Object.freeze({ cancel: stop });
      },
      every(ms, fn, options) {
        timerDelay("every", ms, fn);
        const whenHidden = options && options.whenHidden !== undefined ? options.whenHidden : "pause";
        if (whenHidden !== "pause" && whenHidden !== "run") {
          throw new TypeError("page.every: whenHidden is 'pause' or 'run'");
        }
        if (lifetime.signal.aborted) return idleTimer;
        let id = null;
        let stopped = false;
        let missed = false;
        const schedule = () => {
          if (!stopped) id = clock().setTimeout(due, ms);
        };
        // Each run ends before the next wait starts, so a slow run never overlaps the next.
        function due() {
          id = null;
          if (!shown && whenHidden === "pause") {
            missed = true;
            return;
          }
          runTimerFn("every", fn).then(schedule);
        }
        const resume = () => {
          if (!missed || stopped) return;
          missed = false;
          due();
        };
        function stop() {
          if (stopped) return;
          stopped = true;
          if (id !== null) clock().clearTimeout(id);
          resumers.delete(resume);
          lifetime.signal.removeEventListener("abort", stop);
        }
        resumers.add(resume);
        lifetime.signal.addEventListener("abort", stop, { once: true });
        schedule();
        return Object.freeze({ cancel: stop });
      },
    });

    const page = Object.freeze({
      get data() {
        return svc ? svc.data : initial;
      },
      update(recipe) {
        if (typeof recipe !== "function") {
          throw new TypeError("page.update takes a recipe: page.update(d => { d.n += 1; })");
        }
        if (updating) throw new Error("page.update cannot be called inside page.update");
        if (lifetime.signal.aborted) {
          if (!warnedUnloaded) {
            warnedUnloaded = true;
            console.warn(`page.update after '${page.name}' unloaded is ignored`);
          }
          return;
        }
        const draft = createDraft(svc ? svc.data : initial);
        updating = true;
        // Shared with stores: a store write inside this recipe is refused.
        const depth = Symbol.for("lingxia.recipeDepth");
        globalThis[depth] = (globalThis[depth] || 0) + 1;
        let returned;
        try {
          returned = recipe(draft.root);
        } finally {
          updating = false;
          globalThis[depth] -= 1;
          draft.close();
        }
        // What a recipe returns is ignored (`d => d.list.push(x)`, `d => d.list.pop()`),
        // except a promise (an await that came too late) and a new plain object (a
        // replacement that would be lost). Data is an object, so an array never replaces it.
        if (returned !== null && typeof returned === "object") {
          if (typeof returned.then === "function") {
            throw new TypeError("page.update: the recipe must be synchronous; await first, then update");
          }
          if (!Array.isArray(returned) && !draft.owns(returned)) {
            throw new TypeError("page.update: change the draft in place; a returned object is not applied");
          }
        }
        const changes = draft.changes();
        for (const [segments] of changes) {
          if (followed.has(segments[0])) {
            throw new TypeError(`page.update: '${segments[0]}' follows a Live; change its source (store.set or store.update) instead`);
          }
        }
        if (svc) {
          svc._applyChanges(changes);
        } else {
          for (const [segments, value] of changes) setValueBySegments(initial, segments, value);
        }
      },
      // Shorthand for an update that assigns whole keys.
      set(patch) {
        if (patch === null || typeof patch !== "object" || Array.isArray(patch)) {
          throw new TypeError("page.set takes an object of data keys: page.set({ n: 1 })");
        }
        if (updating) throw new Error("page.set cannot be called inside page.update");
        page.update((d) => {
          for (const key of Object.keys(patch)) d[key] = patch[key];
        });
      },
      flush() {
        return live().flush();
      },
      get params() {
        return params;
      },
      get name() {
        return identity.name || pagePath.replace(/\.[^./]+$/, "");
      },
      signal: lifetime.signal,
      close(value) {
        return arguments.length > 0 ? live().close(value) : live().close();
      },
      setResult(value) {
        if (!live().setResult(value) && identity.dev) {
          console.warn(`${identity.name || pagePath}: setResult after the page closed is ignored; its result settled when it was closed`);
        }
      },
      get opener() {
        return svc ? svc.opener : undefined;
      },
      get surface() {
        return svc ? svc.surface : undefined;
      },
      navigationBar,
      refresh() {
        return new Promise((resolve, reject) => {
          const waiter = { resolve, reject };
          // Queued first: a host may run onRefresh before startRefresh returns.
          refreshWaiters.push(waiter);
          try {
            native().startRefresh(pageInstanceId);
          } catch (error) {
            refreshWaiters = refreshWaiters.filter((entry) => entry !== waiter);
            reject(error);
          }
        });
      },
      videoStream(options) {
        if (!options || typeof options !== "object" || Array.isArray(options)) {
          throw new TypeError("page.videoStream: options must be an object");
        }
        if (typeof options.provider !== "string" || options.provider.length === 0) {
          throw new TypeError("page.videoStream: provider must be a non-empty string");
        }
        const checkJson = (val, label) => {
          if (val === null || typeof val === "boolean" || typeof val === "string") return val;
          if (typeof val === "number") {
            if (!Number.isFinite(val)) throw new TypeError(`page.videoStream: ${label} must not contain NaN or Infinity`);
            return val;
          }
          if (Array.isArray(val)) {
            return val.map((item) => {
              if (item === undefined) throw new TypeError(`page.videoStream: ${label} array must not contain undefined`);
              return checkJson(item, label);
            });
          }
          if (typeof val === "object") {
            const proto = Object.getPrototypeOf(val);
            if (proto !== Object.prototype && proto !== null) {
              throw new TypeError(`page.videoStream: ${label} must be a plain JSON object`);
            }
            const out = {};
            for (const key of Object.keys(val)) {
              if (val[key] !== undefined) out[key] = checkJson(val[key], label);
            }
            return out;
          }
          throw new TypeError(`page.videoStream: ${label} contains a non-JSON value (${typeof val})`);
        };
        const paramsObj = options.params === undefined ? {} : checkJson(options.params, "params");
        if (typeof paramsObj !== "object" || paramsObj === null || Array.isArray(paramsObj)) {
          throw new TypeError("page.videoStream: params must be a plain object");
        }
        let credsJson;
        if (options.credentials !== undefined) {
          const credsObj = checkJson(options.credentials, "credentials");
          if (typeof credsObj !== "object" || credsObj === null || Array.isArray(credsObj)) {
            throw new TypeError("page.videoStream: credentials must be a plain object");
          }
          credsJson = JSON.stringify(credsObj);
        }
        return native().videoStream(pageInstanceId, options.provider, JSON.stringify(paramsObj), credsJson);
      },
      orientation,
      env,
      visible,
      focused,
      sensors: sensors.api,
      after: timers.after,
      every: timers.every,
      get native() {
        if (!pageNative) {
          const factory = globalThis.__lingxiaCreatePageNative;
          // The CLI bundles the generated client, which installs the factory, whenever it made one.
          if (typeof factory !== "function") {
            throw new Error("page.native: this lxapp has no native client; no Rust crate serves it");
          }
          pageNative = factory(pageInstanceId);
        }
        return pageNative;
      },
    });

    // The first callback runs now, so the followed keys are in the first snapshot.
    for (const [key, source] of followed) {
      source.watch((value) => {
        const copy = cloneJsonValue(value);
        if (svc) svc._applyChanges([[[key], copy]]);
        else initial[key] = copy;
      }, { signal: lifetime.signal });
    }

    let returned;
    try {
      returned = def.setup ? def.setup(page)
        : { actions: typeof def.actions === "function" ? def.actions(page) : def.actions };
    } catch (setupError) {
      if (globalThis.__lingxiaNative && typeof globalThis.__lingxiaNative.clearPageState === "function") {
        globalThis.__lingxiaNative.clearPageState(pageInstanceId);
      }
      throw setupError;
    }
    if (!def.setup && returned.actions && typeof returned.actions.then === "function") {
      throw new TypeError("definePage: actions(page) returns the actions synchronously; start async work in an action");
    }
    if (returned && typeof returned.then === "function") {
      throw new TypeError("definePage: setup must be synchronous; start async work in onLoad");
    }
    if (returned !== undefined && (returned === null || typeof returned !== "object")) {
      throw new TypeError("definePage: setup returns { onLoad?, …, actions? }");
    }
    const config = { data: initial };
    for (const [key, value] of Object.entries(returned || {})) {
      if (key === "actions") continue;
      if (!PAGE_HOOKS.includes(key)) {
        throw new TypeError(typeof value === "function"
          ? `definePage: '${key}' is not a lifecycle hook; put View-callable functions under actions`
          : `definePage: setup returned an unknown key '${key}'`);
      }
      if (typeof value !== "function") throw new TypeError(`definePage: ${key} must be a function`);
      config[key] = value;
    }
    // The indicator goes away when the hook settles; a page without one
    // still gets it put away.
    const userRefresh = config.onRefresh;
    // Read by `@lingxia/logic/testing`, which has no View config: a page refreshes only with `onRefresh`.
    Object.defineProperty(config, Symbol.for("lingxia.pageRefreshes"), { value: Boolean(userRefresh) });
    if (typeof identity.pullToRefresh === "boolean" && identity.pullToRefresh !== Boolean(userRefresh)) {
      const page = identity.name || pagePath;
      const message = identity.pullToRefresh
        ? `${page}: its View's config sets pullToRefresh, but setup returns no onRefresh for a pull to run`
        : `${page}: setup returns onRefresh, but its View's config does not set pullToRefresh: true, so nothing runs it`;
      if (identity.dev) throw new TypeError(message);
      console.error(message);
    }
    config.onRefresh = function () {
      const stop = () => {
        try {
          native().stopRefresh(pageInstanceId);
        } catch (error) {
          console.warn("Could not stop the refresh indicator:", error);
        }
      };
      let result;
      try {
        result = userRefresh ? userRefresh() : undefined;
      } catch (error) {
        stop();
        settleRefresh(error);
        throw error;
      }
      Promise.resolve(result).then(
        () => { stop(); settleRefresh(); },
        (error) => { stop(); settleRefresh(error); },
      );
      return result;
    };
    const userOnLoad = config.onLoad;
    config.onLoad = function (options) {
      params = options || {};
      return userOnLoad ? userOnLoad(params) : undefined;
    };
    const userOnParams = config.onParams;
    let warned = false;
    config.onParams = function (given) {
      params = given;
      if (userOnParams) return userOnParams(params);
      if (identity.dev && !warned) {
        warned = true;
        console.warn(`${identity.name || pagePath}: given params while it is open, but it has no onParams to hear them`);
      }
      return undefined;
    };
    const userOnShow = config.onShow;
    config.onShow = function () {
      setShown(true);
      // A page that opened as visible changes nothing above, yet native admits it only now.
      sensors.update(shown, isFocused);
      for (const resume of [...resumers]) resume();
      return userOnShow ? userOnShow() : undefined;
    };
    const userOnHide = config.onHide;
    config.onHide = function () {
      setShown(false);
      return userOnHide ? userOnHide() : undefined;
    };
    // A hook has no caller to catch for it: report its failure, then fail as before.
    for (const key of PAGE_HOOKS) {
      const hook = config[key];
      if (typeof hook !== "function") continue;
      config[key] = function (...args) {
        let result;
        try {
          result = hook.apply(this, args);
        } catch (error) {
          reportHookFailure(key, error);
          throw error;
        }
        if (result && typeof result.then === "function") {
          return result.then(undefined, (error) => {
            reportHookFailure(key, error);
            throw error;
          });
        }
        return result;
      };
    }
    const actions = (returned && returned.actions) || {};
    if (typeof actions !== "object") {
      throw new TypeError("definePage: actions must be an object of functions");
    }
    config.actions = {};
    for (const [name, fn] of Object.entries(actions)) {
      if (typeof fn !== "function") throw new TypeError(`definePage: action '${name}' must be a function`);
      config.actions[name] = fn;
    }
    config.route = pagePath.replace(/\.[^./]+$/, "");
    svc = createPageInstance(
      { config },
      pagePath,
      pageInstanceId,
      gpu,
      lifetime,
    );
    const abortLifetime = svc._abortLifetime;
    svc._abortLifetime = () => {
      sensors.update(false, false, true);
      abortLifetime();
    };
    sensors.update(shown, isFocused);
    // What a test's getPage(id) reaches the page-scoped members through.
    Object.defineProperty(svc, "page", { value: page, enumerable: false });
    // A View event handler of this page threw or rejected; the host hands it over to report.
    Object.defineProperty(svc, "_reportViewFailure", {
      value(failure) {
        const report = globalThis.__LX_REPORT_FAILURE__;
        const error = new Error(String(failure && failure.message));
        if (failure && typeof failure.name === "string" && failure.name) error.name = failure.name;
        const source = {
          kind: "viewHandler",
          prop: String((failure && failure.prop) || ""),
          testId: failure && typeof failure.testId === "string" ? failure.testId : null,
          action: failure && typeof failure.action === "string" ? failure.action : null,
        };
        if (typeof report === "function") report({ error, source }, { name: page.name, instance: pageInstanceId });
        else console.error(`A View handler of '${page.name}' failed:`, error);
      },
      enumerable: false,
    });
    if (identity.pluginId) {
      Object.defineProperty(svc, "_pluginId", { value: identity.pluginId, enumerable: false });
    }
    return svc;
  }

  function followEntries(follow, data) {
    if (follow === undefined) return new Map();
    if (follow === null || typeof follow !== "object" || Array.isArray(follow)) {
      throw new TypeError("definePage: follow is an object of data key to Live: follow: { plan: session.pick(s => s.plan) }");
    }
    const entries = new Map();
    for (const [key, source] of Object.entries(follow)) {
      if (!source || typeof source.get !== "function" || typeof source.watch !== "function") {
        throw new TypeError(`definePage: follow.${key} is not a Live (a store, store.pick(…), or a host Live)`);
      }
      if (Object.prototype.hasOwnProperty.call(data, key)) {
        throw new TypeError(`definePage: '${key}' is in both data and follow`);
      }
      entries.set(key, source);
    }
    return entries;
  }

  // Registers a raw config; runtime tests drive PageSvc through it.
  globalThis.__registerPage = function (
    pagePath,
    pageConfig,
  ) {
    if (!pagePath) {
      throw new Error(
        "__registerPage() called without page path. This indicates a build configuration issue.",
      );
    }
    pageDefinitions.set(pagePath, { config: pageConfig });
  };

  globalThis.__registerDefinedPage = function (pagePath, definition) {
    if (!definition || definition[PAGE_BRAND] !== true) {
      throw new TypeError(
        `Page '${pagePath}' must default-export definePage({ ... }) from '@lingxia/logic'`,
      );
    }
    pageDefinitions.set(pagePath, { config: definition });
  };

  globalThis.__LX_CREATE_PAGE__ = function (
    pagePath,
    definitionPath,
    pageInstanceId,
    gpu,
    identityJson,
    logicFailure,
  ) {
    const resolvedDefinitionPath = definitionPath || pagePath;
    const definition = pageDefinitions.get(resolvedDefinitionPath);
    if (!definition) {
      throw new Error(logicFailure || `PageInstance not found: ${resolvedDefinitionPath}`);
    }
    // The route is the configured page path, not the renderer's file.
    if (definition.config[PAGE_BRAND] === true) {
      return instantiateDefinedPage(definition, pagePath, pageInstanceId, gpu === true, identityJson);
    }
    definition.config.route = pagePath.replace(/\.[^./]+$/, "");
    return createPageInstance(definition, pagePath, pageInstanceId, gpu === true);
  };
})();

function applyUpdate(root, pendingBaseState, pendingOps, path, nextValue) {
  applyUpdateSegments(root, pendingBaseState, pendingOps, parseDataPath(path), nextValue);
}

function applyUpdateSegments(root, pendingBaseState, pendingOps, segments, nextValue) {
  captureBaseState(root, pendingBaseState, segments);

  const previous = getValueAtPath(root, segments);
  const pointer = segmentsToJsonPointer(segments);
  const pendingBaseEntry = pendingBaseState.get(pointer);
  const existedBefore =
    pendingBaseEntry && typeof pendingBaseEntry.exists === "boolean"
      ? pendingBaseEntry.exists
      : previous.exists;

  if (nextValue === undefined) {
    if (!previous.exists && !existedBefore) {
      return;
    }
  } else if (previous.exists && isDeepEqual(previous.value, nextValue)) {
    return;
  }

  setValueBySegments(root, segments, nextValue);
  enqueuePendingPatch(root, pendingOps, segments, existedBefore);
}

// `page.update`'s draft reads through to `base`; a write copies only the object it lands in, so
// an update costs what it touches, not the size of the page's data.
function createDraft(base) {
  const states = new WeakMap();
  let closed = false;

  function make(value, parent) {
    const state = { base: value, copy: null, children: new Map(), modified: false, parent, proxy: null };
    const current = () => state.copy || state.base;
    const write = () => {
      if (closed) throw new TypeError("page.update: the draft is only usable inside the recipe");
      if (!state.copy) state.copy = Array.isArray(value) ? value.slice() : Object.assign({}, value);
      for (let s = state; s && !s.modified; s = s.parent) s.modified = true;
      return state.copy;
    };
    const assign = (key, next) => {
      if (next === undefined && !Array.isArray(value)) {
        throw new TypeError(`page.set/page.update: "${String(key)}" is undefined. Omit the key or delete an optional key in page.update.`);
      }
      write()[key] = next;
      state.children.delete(key);
      return true;
    };
    const proxy = new Proxy(Array.isArray(value) ? [] : {}, {
      get(_, key) {
        const child = current()[key];
        if (typeof key === "symbol" || child === null || typeof child !== "object" || states.has(child)) return child;
        if (!Object.prototype.hasOwnProperty.call(current(), key)) return child;
        const cached = state.children.get(key);
        if (cached && cached.state.base === child) return cached.proxy;
        const made = make(child, state);
        state.children.set(key, made);
        return made.proxy;
      },
      set(_, key, next) {
        return assign(key, next);
      },
      deleteProperty(_, key) {
        delete write()[key];
        state.children.delete(key);
        return true;
      },
      defineProperty(_, key, descriptor) {
        if (!("value" in descriptor)) throw new TypeError("Page data cannot contain accessors");
        return assign(key, descriptor.value);
      },
      has: (_, key) => key in current(),
      ownKeys: () => Reflect.ownKeys(current()),
      getOwnPropertyDescriptor(_, key) {
        const descriptor = Reflect.getOwnPropertyDescriptor(current(), key);
        // An array's `length` is the one property the stand-in target also has.
        if (descriptor && key !== "length") descriptor.configurable = true;
        return descriptor;
      },
    });
    state.proxy = proxy;
    states.set(proxy, state);
    return { state, proxy };
  }

  // A value written into the draft, as page data: drafts inside it read out, nothing shared.
  function plain(value) {
    if (value === null || typeof value !== "object") return value;
    const draftState = states.get(value);
    const src = draftState ? (draftState.copy || draftState.base) : value;
    const children = draftState && draftState.modified && draftState.children.size > 0 ? draftState.children : null;
    if (Array.isArray(src)) {
      const len = src.length;
      const arr = new Array(len);
      for (let i = 0; i < len; i++) {
        const raw = src[i];
        const child = children ? children.get(String(i)) : undefined;
        arr[i] = plain(child && child.state.base === raw ? child.proxy : raw);
      }
      return arr;
    }
    const out = {};
    const keys = Object.keys(src);
    for (let i = 0; i < keys.length; i++) {
      const key = keys[i];
      const raw = src[key];
      const child = children ? children.get(key) : undefined;
      const item = child && child.state.base === raw ? child.proxy : raw;
      if (item === undefined) continue;
      if (key === "__proto__") {
        Object.defineProperty(out, key, { value: plain(item), writable: true, enumerable: true, configurable: true });
      } else {
        out[key] = plain(item);
      }
    }
    return out;
  }

  function collect(state, segments, out) {
    if (!state.modified) return;
    const { base, copy } = state;
    if (!copy) {
      for (const [key, child] of state.children) {
        if (child.state.modified) collect(child.state, [...segments, key], out);
      }
      return;
    }
    if (Array.isArray(base)) {
      // A resized array goes whole, read through the draft so its edited items come along.
      if (copy.length !== base.length) {
        out.push([segments, state.proxy]);
        return;
      }
      for (let i = 0; i < copy.length; i++) {
        if (copy[i] === undefined) {
          throw new TypeError("Page data arrays cannot contain undefined");
        }
      }
    }
    const has = (key) => Object.prototype.hasOwnProperty.call(base, key);
    for (const key of Object.keys(base)) {
      if (!Object.prototype.hasOwnProperty.call(copy, key)) out.push([[...segments, key], undefined]);
    }
    for (const key of Object.keys(copy)) {
      const next = copy[key];
      const cached = state.children.get(key);
      const child = cached && cached.state.base === next ? cached : null;
      if (child && has(key) && next === base[key]) {
        collect(child.state, [...segments, key], out);
      } else if (!has(key) || next !== base[key] || (child && child.state.modified)) {
        out.push([[...segments, key], child ? child.proxy : next]);
      }
    }
  }

  const root = make(base, null);
  return {
    root: root.proxy,
    owns: (value) => states.has(value),
    close() {
      closed = true;
    },
    changes() {
      const out = [];
      collect(root.state, [], out);
      for (const change of out) {
        assertPageData(change[1]);
        change[1] = plain(change[1]);
      }
      return out;
    },
  };
}

function pathSegmentsToKey(path) {
  if (!Array.isArray(path) || path.length === 0) {
    throw new Error("setPath: Invalid path");
  }
  let key = "";
  for (const segment of path) {
    if (typeof segment === "number") {
      if (!Number.isInteger(segment) || segment < 0) {
        throw new Error("setPath: Invalid path");
      }
      key += `[${segment}]`;
      continue;
    }
    if (typeof segment !== "string" || segment === "") {
      throw new Error("setPath: Invalid path");
    }
    key = key === "" ? segment : `${key}.${segment}`;
  }
  return key;
}

function parseDataPath(path) {
  if (!path) {
    throw new Error("setData: Invalid path");
  }

  return path.replace(/\[(\d+)\]/g, ".$1").split(".");
}

function getValueAtPath(root, segments) {
  let current = root;

  for (let i = 0; i < segments.length; i++) {
    const key = segments[i];
    if (!current || typeof current !== "object") {
      return { exists: false, value: undefined };
    }

    if (Array.isArray(current)) {
      const index = parseInt(key, 10);
      if (Number.isNaN(index) || index < 0 || index >= current.length) {
        return { exists: false, value: undefined };
      }
      current = current[index];
      continue;
    }

    if (!Object.prototype.hasOwnProperty.call(current, key)) {
      return { exists: false, value: undefined };
    }
    current = current[key];
  }

  return { exists: true, value: current };
}

// The container decides how a key applies; a numeric-looking key in an object is a plain key.
function setValueBySegments(root, segments, value) {
  let current = root;

  for (let i = 0; i < segments.length - 1; i++) {
    const key = segments[i];
    if (current[key] === undefined || current[key] === null) {
      current[key] = /^\d+$/.test(segments[i + 1]) ? [] : {};
    } else if (typeof current[key] !== "object") {
      throw new Error(`Cannot set "${segments.slice(0, i + 2).join(".")}": "${key}" is not an object`);
    }
    current = current[key];
  }

  const finalKey = segments[segments.length - 1];
  if (value === undefined) {
    if (Array.isArray(current)) {
      const index = parseInt(finalKey, 10);
      if (!(index >= 0 && index < current.length)) {
        throw new Error(`Cannot remove item "${finalKey}": the array has ${current.length} items`);
      }
      current.splice(index, 1);
      return;
    }
    delete current[finalKey];
    return;
  }

  current[finalKey] = value;
}

function captureBaseState(root, pendingBaseState, segments) {
  for (let depth = 1; depth <= segments.length; depth++) {
    const partialSegments = segments.slice(0, depth);
    const pointer = segmentsToJsonPointer(partialSegments);
    if (pendingBaseState.has(pointer)) {
      continue;
    }

    const snapshot = getValueAtPath(root, partialSegments);
    pendingBaseState.set(pointer, {
      exists: snapshot.exists,
    });
  }
}

function jsonPointerEscape(seg) {
  return String(seg).replace(/~/g, "~0").replace(/\//g, "~1");
}

function joinJsonPointer(base, seg) {
  const escaped = jsonPointerEscape(seg);
  if (!base) return `/${escaped}`;
  return `${base}/${escaped}`;
}

function segmentsToJsonPointer(segments) {
  let pointer = "";
  for (const seg of segments) {
    pointer = joinJsonPointer(pointer, seg);
  }
  return pointer;
}

function enqueuePendingPatch(root, pendingOps, segments, existedBefore) {
  const existingEntry = pendingOps.get(segmentsToJsonPointer(segments));
  const hadExisted =
    existingEntry && typeof existingEntry.hadExisted === "boolean"
      ? existingEntry.hadExisted
      : existedBefore;

  for (let i = segments.length - 1; i > 0; i--) {
    const ancestorPointer = segmentsToJsonPointer(segments.slice(0, i));
    const ancestorEntry = pendingOps.get(ancestorPointer);
    if (!ancestorEntry) {
      continue;
    }

    const refreshedAncestor = buildPendingPatchEntry(
      root,
      ancestorEntry.segments,
      ancestorEntry.hadExisted,
    );
    if (refreshedAncestor) {
      pendingOps.set(ancestorPointer, refreshedAncestor);
    } else {
      pendingOps.delete(ancestorPointer);
    }
    return;
  }

  for (const pointer of pendingOps.keys()) {
    if (
      pointer !== segmentsToJsonPointer(segments) &&
      isDescendantPointer(pointer, segments)
    ) {
      pendingOps.delete(pointer);
    }
  }

  const nextEntry = buildPendingPatchEntry(root, segments, hadExisted);
  if (!nextEntry) {
    pendingOps.delete(segmentsToJsonPointer(segments));
    return;
  }
  pendingOps.set(nextEntry.path, nextEntry);
}

function buildPendingPatchEntry(root, segments, hadExisted) {
  const current = getValueAtPath(root, segments);
  if (!current.exists) {
    if (!hadExisted) {
      return null;
    }
    return {
      path: segmentsToJsonPointer(segments),
      segments: [...segments],
      hadExisted,
      op: "remove",
    };
  }

  return {
    path: segmentsToJsonPointer(segments),
    segments: [...segments],
    hadExisted,
    op: hadExisted ? "replace" : "add",
    value: cloneJsonValue(current.value),
  };
}

function isDescendantPointer(candidatePointer, ancestorSegments) {
  const ancestorPointer = segmentsToJsonPointer(ancestorSegments);
  return candidatePointer.startsWith(`${ancestorPointer}/`);
}

function toJsonPatchOp(entry) {
  if (entry.op === "remove") {
    return {
      op: entry.op,
      path: entry.path,
    };
  }

  return {
    op: entry.op,
    path: entry.path,
    value: entry.value,
  };
}

function cloneJsonValue(value) {
  if (value === null || value === undefined || typeof value !== "object") return value;
  if (Array.isArray(value)) {
    const len = value.length;
    const arr = new Array(len);
    for (let i = 0; i < len; i++) arr[i] = cloneJsonValue(value[i]);
    return arr;
  }
  const out = {};
  const keys = Object.keys(value);
  for (let i = 0; i < keys.length; i++) {
    const key = keys[i];
    const item = value[key];
    if (item === undefined) continue;
    if (key === "__proto__") {
      Object.defineProperty(out, key, { value: cloneJsonValue(item), writable: true, enumerable: true, configurable: true });
    } else {
      out[key] = cloneJsonValue(item);
    }
  }
  return out;
}

function isPlainObject(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

function isDeepEqual(a, b) {
  if (a === b) {
    return true;
  }

  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) {
      return false;
    }
    for (let i = 0; i < a.length; i++) {
      if (!isDeepEqual(a[i], b[i])) {
        return false;
      }
    }
    return true;
  }

  if (!isPlainObject(a) || !isPlainObject(b)) {
    return false;
  }

  const keysA = Object.keys(a);
  const keysB = Object.keys(b);
  if (keysA.length !== keysB.length) {
    return false;
  }

  for (const key of keysA) {
    if (!Object.prototype.hasOwnProperty.call(b, key)) {
      return false;
    }
    if (!isDeepEqual(a[key], b[key])) {
      return false;
    }
  }

  return true;
}

// Undefined remains the explicit remove operation on object keys; arrays must hold JSON elements.
function assertPageData(value, seen = new Set(), inArray = false) {
  if (value === undefined) {
    if (inArray) throw new TypeError('Page data arrays cannot contain undefined');
    return;
  }
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return;
  if (typeof value === 'number' && Number.isFinite(value)) return;
  if (typeof value !== 'object' || seen.has(value)) throw new TypeError('Page data must be acyclic JSON values');
  const isArr = Array.isArray(value);
  const proto = Object.getPrototypeOf(value);
  if (!isArr && proto !== Object.prototype && proto !== null) {
    throw new TypeError('Page data cannot contain class instances');
  }
  if (Object.getOwnPropertySymbols(value).length) throw new TypeError('Page data cannot contain symbol keys');
  seen.add(value);
  if (isArr) {
    for (let i = 0; i < value.length; i++) assertPageData(value[i], seen, true);
  } else {
    for (const item of Object.values(value)) assertPageData(item, seen, false);
  }
  seen.delete(value);
}

// The `{ signal }` every subscription takes; anything else is refused.
function subscriptionSignal(options) {
  if (options === undefined) return undefined;
  const signal = options !== null && typeof options === "object" ? options.signal : null;
  if (signal === undefined) return undefined;
  if (!signal || typeof signal.addEventListener !== "function") {
    throw new TypeError("a subscription takes { signal } as its options");
  }
  return signal;
}
