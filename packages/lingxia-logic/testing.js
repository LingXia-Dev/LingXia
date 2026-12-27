import { readFileSync } from "node:fs";
import { LxError } from "@lingxia/logic/error";
import { lx as importedLx } from "./index.node.js";

// Read right after index.node.js ran, so they are this copy's even if another copy loads later.
const {
  setLx,
  setPluginMock,
  clearPluginMocks,
  buildPluginProxy,
  mountScope: owner,
  enterMount,
  leaveMount,
} = globalThis[Symbol.for("lingxia.logic.testHooks")];
export { setLx, setPluginMock, clearPluginMocks };
import { liveValue } from "./dist/testing/mock.js";

export { createChannelMock, createLxMock, liveValue } from "./dist/testing/mock.js";

// The page runtime the Logic worker runs, copied in by `npm run build`.
let runtimeSource;
function pageRuntime() {
  runtimeSource ??= readFileSync(new URL("./page-runtime.js", import.meta.url), "utf8");
  return runtimeSource;
}

function unsupported(member) {
  return new LxError(`${member} is not available in mount()`, { code: "E_NOT_SUPPORTED" });
}

const live = new Set();

// A timer belongs to the page whose setup, hook or action started it, followed through `await`
// by async context; one started from the test body or another page is not this page's.
const realTimers = { setTimeout, clearTimeout, setInterval, clearInterval };
const forget = (id) => {
  for (const token of live) token.timers.delete(id);
};
function trackTimers() {
  if (globalThis.setTimeout !== realTimers.setTimeout) return;
  globalThis.setTimeout = (fn, ...rest) => {
    const token = owner.getStore();
    if (!token || typeof fn !== "function") return realTimers.setTimeout(fn, ...rest);
    const id = realTimers.setTimeout((...args) => {
      token.timers.delete(id);
      owner.run(token, () => fn(...args));
    }, ...rest);
    token.timers.set(id, { kind: "timeout", at: startedAt() });
    return id;
  };
  globalThis.setInterval = (fn, ...rest) => {
    const token = owner.getStore();
    if (!token || typeof fn !== "function") return realTimers.setInterval(fn, ...rest);
    const id = realTimers.setInterval((...args) => owner.run(token, () => fn(...args)), ...rest);
    token.timers.set(id, { kind: "interval", at: startedAt() });
    return id;
  };
  globalThis.clearTimeout = (id) => {
    forget(id);
    realTimers.clearTimeout(id);
  };
  globalThis.clearInterval = (id) => {
    forget(id);
    realTimers.clearInterval(id);
  };
}
// The first stack frame in the author's code: not this file, the page runtime or Node.
const here = import.meta.url;
function startedAt() {
  const frames = (new Error().stack ?? "").split("\n").slice(1);
  const frame = frames.find(line => !line.includes(here) && !line.includes("node:") && !line.includes("<anonymous>"));
  return frame ? frame.trim().replace(/^at /, "") : "an unknown place";
}

function leakError(path, leaked) {
  const count = (kind, word) => {
    const n = leaked.filter(timer => timer.kind === kind).length;
    return n ? [`${n} ${word}${n === 1 ? "" : "s"}`] : [];
  };
  const what = [...count("timeout", "timeout"), ...count("interval", "interval")].join(" and ");
  const where = leaked.map(timer => `\n  ${timer.kind} started at ${timer.at}`).join("");
  return new Error(
    `${path} left ${what} running at unmount; use \`page.every\`/\`page.after\`, or stop it when \`page.signal\` aborts.${where}`,
  );
}

function unhandledError(path, failures) {
  const lines = failures.map((failure) => {
    const where = failure.source.hook || failure.source.action || failure.source.prop || failure.source.kind;
    const frame = (failure.error.stack || "").split("\n").find((line) => /^\s+at /.test(line));
    return `\n  ${failure.source.kind} ${where}: ${failure.error.message}${frame ? ` (${frame.trim()})` : ""}`;
  }).join("");
  return new Error(
    `${path} had ${failures.length} unhandled failure${failures.length === 1 ? "" : "s"}; read \`failures\` and pass \`unhandled: 'allow'\` to test one.${lines}`,
  );
}

function untrackTimers() {
  if (live.size > 0) return;
  Object.assign(globalThis, realTimers);
}

// An async generator's body runs on each `next`, in the caller's context; run it in the page's.
function owned(token, value) {
  if (!value || typeof value.next !== "function" || typeof value[Symbol.asyncIterator] !== "function") {
    return value;
  }
  const step = (method) => (...args) => owner.run(token, () => value[method](...args));
  return { next: step("next"), return: step("return"), throw: step("throw"), [Symbol.asyncIterator]() { return this; } };
}

let mounted = 0;

// `page.after`/`page.every` run on this clock in `mount`; `advance` moves it and lets each run settle.
function manualClock(getToken) {
  let now = 0;
  let next = 0;
  const due = new Map();
  const settle = () => new Promise((resolve) => realTimers.setTimeout(resolve, 0));
  return {
    setTimeout(fn, ms) {
      const id = ++next;
      due.set(id, { at: now + ms, fn });
      return id;
    },
    clearTimeout(id) {
      due.delete(id);
    },
    async advance(ms) {
      if (typeof ms !== "number" || !(ms >= 0)) throw new TypeError("advance takes a number of ms");
      const token = getToken();
      // Work already under way (a run that just ended) schedules before the clock moves.
      await settle();
      const end = now + ms;
      for (;;) {
        let first;
        for (const [id, timer] of due) {
          if (timer.at <= end && (!first || timer.at < first[1].at)) first = [id, timer];
        }
        if (!first) break;
        due.delete(first[0]);
        now = first[1].at;
        owner.run(token, () => first[1].fn());
        await settle();
      }
      now = end;
      await settle();
    },
  };
}

export async function mount(definition, options = {}) {
  const hasExplicitLx = Object.prototype.hasOwnProperty.call(options, "lx") && options.lx !== undefined;
  const {
    params = {}, plugins, name = "page", leakedTimers = "fail", unhandled = "fail", opener, surface,
    visible = true, focused = true,
  } = options;
  const lx = hasExplicitLx ? options.lx : importedLx;
  if (unhandled !== "fail" && unhandled !== "allow") throw new TypeError("mount: unhandled is 'fail' or 'allow'");
  if (options.env !== undefined && (options.env === null || typeof options.env !== "object")) {
    throw new TypeError("mount: env is an object of the fields to change");
  }
  if (typeof visible !== "boolean") throw new TypeError("mount: visible is a boolean");
  if (typeof focused !== "boolean") throw new TypeError("mount: focused is a boolean");
  if (opener !== undefined && (opener === null || typeof opener !== "object")) {
    throw new TypeError("mount: opener must be an object ({ send?, onMessage? })");
  }
  if (surface !== undefined && (surface === null || typeof surface !== "object")) {
    throw new TypeError("mount: surface must be an object");
  }
  const scopedPlugins = new Map();
  if (plugins && typeof plugins === "object") {
    for (const [alias, handlers] of Object.entries(plugins)) {
      scopedPlugins.set(alias, buildPluginProxy(alias, handlers));
    }
  }
  const token = { timers: new Map(), lx, plugins: scopedPlugins };
  // A phone: what a page sees unless the test says otherwise.
  const env = liveValue(Object.freeze({ sizeClass: "compact", canDock: false, ...options.env }));
  const failures = [];
  const navigationBarPatches = [];
  let currentOrientation = null;
  let pageClosed = false;
  let settledResult = null;
  // Page.js runs in this realm, so page data keeps the test's `Object.prototype`,
  // but its globals land on this scope, not on the test's `globalThis`.
  const scope = Object.create(globalThis);
  scope.globalThis = scope;
  Object.defineProperty(scope, "lx", { get: () => token.lx });
  // Stores live on the real global; they must see a page.update recipe in progress.
  const recipeDepth = Symbol.for("lingxia.recipeDepth");
  Object.defineProperty(scope, recipeDepth, { get: () => globalThis[recipeDepth], set: (n) => { globalThis[recipeDepth] = n; } });
  // The runtime's own setData batching keeps the real timers and clears its timer at unload.
  Object.assign(scope, realTimers);
  scope.PageSvc = class {
    constructor(config) {
      this.config = config;
    }
    _setData(_ops, ack) {
      ack();
      return Promise.resolve();
    }
    _leave() {
      pageClosed = true;
      this._settleResult("pageClose");
    }
  };
  scope.__LX_PAGE_NATIVE__ = {
    navigationBarUpdate: async (_id, patch) => {
      navigationBarPatches.push(Object.freeze(structuredClone(patch)));
    },
    // As the host does: the indicator shows, then onRefresh runs; a failure reaches page.refresh().
    startRefresh() {
      refusesRefresh();
      Promise.resolve().then(() => hook("onRefresh")).catch(() => {});
    },
    stopRefresh() {},
    orientationLock(_id, next) {
      if (next !== undefined && next !== "portrait" && next !== "landscape") {
        throw new LxError("orientation.lock takes 'portrait' or 'landscape'", { code: "E_INVALID_ARG" });
      }
      currentOrientation = next ?? null;
    },
    videoStream() {
      throw unsupported("page.videoStream");
    },
    env: () => env.get(),
    // The host reports changes only; the page runtime hands a watcher the current value itself.
    envWatch(callback) {
      let first = true;
      return env.watch((value) => {
        if (first) first = false;
        else owner.run(token, () => callback(value));
      });
    },
  };
  const clock = manualClock(() => token);
  scope.__LX_PAGE_CLOCK__ = clock;
  // The same failures the runtime hands `App.onError`, kept in order and never merged.
  scope.__LX_REPORT_FAILURE__ = (raw, page) => {
    const error = raw.error instanceof Error
      ? raw.error
      : new Error(typeof raw.error === "string" ? raw.error : String(raw.error), { cause: raw.error });
    failures.push(Object.freeze({ error, page, source: raw.source, repeated: 0 }));
  };
  new Function("scope", `with (scope) {\n${pageRuntime()}\n}`)(scope);
  scope.__lxCaptureTimers();

  live.add(token);
  enterMount(token);
  trackTimers();
  let svc;
  let unmounted = false;
  // Returns the timers the page left running, now stopped.
  const release = () => {
    if (unmounted) return [];
    unmounted = true;
    const leaked = [...token.timers.values()];
    try {
      svc?._cancelPendingSetData();
      for (const id of token.timers.keys()) {
        realTimers.clearTimeout(id);
        realTimers.clearInterval(id);
      }
    } finally {
      scopedPlugins.clear();
      token.timers.clear();
      live.delete(token);
      leaveMount(token);
      untrackTimers();
    }
    return leaked;
  };
  // As the host does for a View config without `pullToRefresh`, which a page sets only with `onRefresh`.
  const refusesRefresh = () => {
    if (svc?.config[Symbol.for("lingxia.pageRefreshes")] === false) {
      throw new LxError("page.refresh: this page's View config does not set pullToRefresh: true", { code: "E_INVALID_STATE" });
    }
  };
  const hook = async (key, ...args) => {
    const fn = svc.config[key];
    if (typeof fn === "function") await owner.run(token, () => fn.apply(svc, args));
  };

  // A device's first entry: Load, Show, Ready. A preloaded tab (`visible: false`) ran only `setup`
  // and waits for its first show; params given meanwhile are what it loads with.
  let entered = false;
  let loadsWith = params;
  const enter = async () => {
    entered = true;
    await hook("onLoad", loadsWith);
    await hook("onShow");
    await hook("onReady");
  };

  const path = `pages/${name}/index`;
  try {
    const instanceId = `mount-${++mounted}`;
    scope.__registerDefinedPage(path, definition);
    scope.__lxSetHostFocus(focused);
    svc = owner.run(token, () =>
      scope.__LX_CREATE_PAGE__(path, path, instanceId, false, JSON.stringify({ name, params, visible })),
    );
    svc._bindResult().then((outcome) => {
      settledResult = Object.freeze(outcome);
    });
    if (opener) {
      svc.opener = Object.freeze({
        send: typeof opener.send === "function" ? opener.send : () => {},
        onMessage: typeof opener.onMessage === "function" ? opener.onMessage : () => () => {},
      });
    }
    if (surface) {
      const userClose = surface.close;
      svc.surface = Object.freeze({
        ...surface,
        async close() {
          if (typeof userClose === "function") await userClose();
          pageClosed = true;
          svc._settleResult("surfaceClosed");
        },
      });
    }
    if (visible) await enter({});
  } catch (error) {
    release();
    throw error;
  }

  // Called as the page wrote them, so a sync action stays sync and an async generator streams.
  // As the runtime does, the payload comes with `{ signal }` unless the test passes its own second
  // argument (a context, or a channel for a channel action).
  const actions = {};
  for (const [key, fn] of Object.entries(svc.config.actions || {})) {
    actions[key] = (...args) => {
      const call = args.length >= 2 ? args : [args[0], { signal: new AbortController().signal }];
      return owned(token, owner.run(token, () => fn.apply(undefined, call)));
    };
  }
  const mountedPage = {
    get data() {
      return svc.data;
    },
    actions,
    page: svc.page,
    env,
    get closed() {
      return pageClosed;
    },
    get result() {
      return settledResult;
    },
    get navigationBar() {
      return navigationBarPatches.slice();
    },
    get orientation() {
      return currentOrientation;
    },
    show: () => (entered ? hook("onShow") : enter()),
    giveParams: async (given) => {
      if (entered) await hook("onParams", given);
      else loadsWith = given;
    },
    refresh: async () => {
      refusesRefresh();
      await hook("onRefresh");
    },
    advance: (ms) => clock.advance(ms),
    get failures() {
      return failures.slice();
    },
    hide: () => hook("onHide"),
    setFocused: (focused) => {
      owner.run(token, () => scope.__lxSetHostFocus(Boolean(focused)));
    },
    async unmount() {
      if (unmounted) return;
      let leaked;
      try {
        svc._settleResult("unmount");
        // As the runtime does: the signal aborts just before `onUnload`.
        svc._abortLifetime();
        await hook("onUnload");
      } finally {
        leaked = release();
      }
      // The runtime never stops a page's timers, so one left running here leaks in the app.
      if (leaked.length > 0 && leakedTimers !== "allow") throw leakError(path, leaked);
      if (failures.length > 0 && unhandled !== "allow") throw unhandledError(path, failures);
    },
  };
  // `await using` where the runtime has it (Node 20.4+).
  if (Symbol.asyncDispose) mountedPage[Symbol.asyncDispose] = () => mountedPage.unmount();
  return mountedPage;
}
