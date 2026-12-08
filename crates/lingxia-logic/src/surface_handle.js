// The surface handle lxapp code holds. It is returned before its surface opens and stands in
// front of the runtime's own handle (the backing) once there is one: `opened` is the latest
// open request's, and the backing's events drive `alive`, `visible` and the close.
(function (raise, report) {
  "use strict";
  const states = new WeakMap();
  const handles = new WeakMap();
  // `lx.nav.surface(key)`: this lxapp's live keyed pages and tabs.
  const keyed = new Map();
  // Another lxapp has one handle however often it is opened.
  const identities = new Map();

  const quiet = (promise) => {
    promise.catch(() => {});
    return promise;
  };
  const capture = (kind, detail) => {
    try {
      raise(kind, detail);
    } catch (error) {
      return error;
    }
    return new Error(detail);
  };
  const isAbort = (error) => error != null && error.code === "E_ABORT";

  function signalOf(options) {
    if (options === undefined) return undefined;
    const signal = options !== null && typeof options === "object" ? options.signal : null;
    if (signal === undefined) return undefined;
    if (!signal || typeof signal.addEventListener !== "function") {
      throw capture("invalid", "a subscription takes { signal } as its options");
    }
    return signal;
  }

  function listen(set, handler, options) {
    if (typeof handler !== "function") throw capture("invalid", "a subscription takes a callback");
    const signal = signalOf(options);
    if (signal && signal.aborted) return () => {};
    const entry = (value) => handler(value);
    const off = () => {
      if (set.delete(entry) && signal) signal.removeEventListener("abort", off);
    };
    set.add(entry);
    if (signal) signal.addEventListener("abort", off, { once: true });
    return off;
  }

  function emit(set, value) {
    for (const entry of [...set]) {
      try {
        entry(value);
      } catch (error) {
        report("a surface handler threw", error);
      }
    }
  }

  function setShown(state, shown) {
    if (state.shown === shown) return;
    state.shown = shown;
    emit(shown ? state.onShow : state.onHide, {});
  }

  function end(state, reason) {
    if (state.ended) return;
    state.ended = true;
    setShown(state, false);
    const { key, identity } = state.spec;
    if (key !== undefined && keyed.get(key) === state.handle) keyed.delete(key);
    if (identity !== undefined && identities.get(identity) === state.handle) identities.delete(identity);
    emit(state.onClose, { reason });
    state.onClose.clear();
  }

  function placementOf(state) {
    return (state.backing && state.backing.placement) || state.spec.placement;
  }

  // `show`, `hide`, `focus` and `activate`: on the backing, after the open when it is pending.
  function call(state, name) {
    if (state.ended) return Promise.reject(capture("closed", "surface handle is closed"));
    if (state.backing) return state.backing[name]();
    return state.opened.then(
      () => {
        if (state.ended || !state.backing) throw capture("closed", "surface handle is closed");
        return state.backing[name]();
      },
      () => {
        throw capture("closed", "the surface did not open");
      },
    );
  }

  function close(state) {
    if (state.ended) return Promise.resolve();
    const backing = state.backing;
    if (backing) {
      return Promise.resolve(backing.close()).then(() => {
        if (backing.alive === false) end(state, "programmatic");
      });
    }
    state.canceled = true;
    return state.opened.then(
      () => {},
      () => {},
    );
  }

  // Each open request's promise becomes `opened`. Only a surface that never opened ends with
  // its request: a refused reopen leaves the live surface as it was.
  function track(state, request) {
    state.opened = request;
    quiet(
      request.then(
        () => {
          state.everOpened = true;
        },
        (error) => {
          if (state.everOpened || state.opened !== request) return;
          end(state, isAbort(error) ? "programmatic" : "failed");
          if (!isAbort(error)) report("the surface did not open", error);
        },
      ),
    );
  }

  function bind(state, backing) {
    if (state.backing === backing) return;
    state.backing = backing;
    handles.set(backing, state.handle);
    setShown(state, backing.visible === true);
    const on = (method, handler) => {
      if (typeof backing[method] !== "function") return;
      backing[method]((event) => {
        if (state.backing === backing) handler(event);
      });
    };
    on("onShow", () => setShown(state, true));
    on("onHide", () => setShown(state, false));
    on("onClose", (event) => end(state, (event && event.reason) || "unknown"));
    if (backing.alive === false) end(state, "unknown");
  }

  function create(spec) {
    const handle = {};
    const state = {
      spec,
      handle,
      backing: null,
      ended: false,
      everOpened: false,
      canceled: false,
      shown: false,
      opened: Promise.resolve(),
      onShow: new Set(),
      onHide: new Set(),
      onClose: new Set(),
    };
    states.set(handle, state);
    const define = (name, get) => Object.defineProperty(handle, name, { get, enumerable: true });
    define("kind", () => (state.backing && state.backing.kind) || spec.kind);
    if (spec.key !== undefined) define("key", () => spec.key);
    define("placement", () => placementOf(state));
    define("alive", () => !state.ended);
    define("visible", () => state.shown);
    const pageSide = spec.side === "page";
    if (!pageSide) define("opened", () => state.opened);
    if (spec.scope !== undefined) define("scope", () => (state.backing && state.backing.scope) || spec.scope);
    if (spec.scope !== "group") {
      handle.close = () => close(state);
      handle.onClose = (handler, options) => listen(state.onClose, handler, options);
    }
    if (spec.scope === "tab") handle.activate = () => call(state, "activate");
    if (spec.kind !== "tab") {
      for (const name of ["show", "hide", "focus"]) handle[name] = () => call(state, name);
      handle.onShow = (handler, options) => listen(state.onShow, handler, options);
      handle.onHide = (handler, options) => listen(state.onHide, handler, options);
    }
    if (spec.kind === "page" && !pageSide) {
      define("result", () => state.backing.result);
      handle.send = (message) => state.backing.send(message);
      handle.onMessage = (handler, options) => state.backing.onMessage(handler, options);
    }
    if (spec.key !== undefined && !pageSide) keyed.set(spec.key, handle);
    if (spec.identity !== undefined) identities.set(spec.identity, handle);
    return state;
  }

  return {
    // A surface opening now: `opening` resolves with its backing. Opening an lxapp that already
    // has a handle hands that handle back with this request as its `opened`.
    open(spec, opening) {
      const live = spec.identity !== undefined ? identities.get(spec.identity) : undefined;
      const state = live ? states.get(live) : create(spec);
      const request = opening.then((backing) => {
        if (state.canceled && !state.everOpened) {
          quiet(Promise.resolve().then(() => backing.close()));
          throw capture("abort", "the surface did not open: close() was called first");
        }
        bind(state, backing);
      });
      track(state, request);
      return state.handle;
    },
    // A backing that exists. `opened` is this request's promise; without one it has opened.
    wrap(spec, backing, opened) {
      const existing = handles.get(backing);
      const state = existing && !states.get(existing).ended ? states.get(existing) : create(spec);
      bind(state, backing);
      if (opened) track(state, opened);
      else state.everOpened = true;
      return state.handle;
    },
    keyed(key) {
      return keyed.get(key);
    },
    // A live keyed surface opened again comes forward; `opened` follows that.
    reopen(handle) {
      const state = states.get(handle);
      const method = typeof handle.activate === "function" ? "activate" : typeof handle.show === "function" ? "show" : undefined;
      if (method) track(state, call(state, method));
      return handle;
    },
  };
})
