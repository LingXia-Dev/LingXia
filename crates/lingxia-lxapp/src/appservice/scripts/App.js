let __APP_INSTANCE__ = null;

// Unhandled failures reach `App.onError`, one call at a time, after the failing stack has unwound.
// The same failure (page instance, source, message) within 1 s is counted, not delivered, and the
// whole app gets at most 20 calls per 10 s; what was held back rides on the next call's `repeated`.
const failures = (() => {
  const MERGE_MS = 1000;
  const CAP = 20;
  const CAP_MS = 10000;
  const recent = new Map();
  let windowStart = 0;
  let windowCalls = 0;
  let heldBack = 0;
  let chain = Promise.resolve();

  function asError(value) {
    if (value instanceof Error) return value;
    return new Error(typeof value === "string" ? value : String(value), { cause: value });
  }

  function sourceKey(source) {
    return [source.kind, source.hook, source.action, source.prop, source.api].join(":");
  }

  function deliver(failure) {
    const onError = __APP_INSTANCE__ && __APP_INSTANCE__.onError;
    if (typeof onError !== "function") {
      console.error("Unhandled failure:", failure.error, failure.source);
      return;
    }
    chain = chain.then(() => Promise.resolve()
      .then(() => onError(failure))
      .catch((error) => console.error("App.onError threw; its own failure is not reported again:", error)));
  }

  return function report(raw, page) {
    // Work the app's close cut short failed because of the close, not on its own.
    if (globalThis.__LX_SESSION_ENDED__?.()) return;
    const failure = {
      error: asError(raw.error),
      page: page ? { name: page.name, instance: page.instance } : null,
      source: raw.source,
      repeated: 0,
    };
    const now = Date.now();
    const key = `${failure.page ? failure.page.instance : ""}|${sourceKey(failure.source)}|${failure.error.message}`;
    const seen = recent.get(key);
    if (seen && now - seen.at < MERGE_MS) {
      seen.count += 1;
      return;
    }
    failure.repeated = seen ? seen.count : 0;
    recent.set(key, { at: now, count: 0 });
    if (now - windowStart >= CAP_MS) {
      windowStart = now;
      windowCalls = 0;
    }
    if (windowCalls >= CAP) {
      heldBack += 1 + failure.repeated;
      return;
    }
    windowCalls += 1;
    failure.repeated += heldBack;
    heldBack = 0;
    deliver(Object.freeze(failure));
  };
})();
// The host reports here too a promise rejection nothing handled, where the engine tracks them,
// as `{ kind: "app", hook: null }`: the engine's event names no page or action.
globalThis.__LX_REPORT_FAILURE__ = failures;

// A callback the framework calls (a listener, an `onSelect`): a throw or a rejection reaches
// `App.onError` as `{ kind: "callback", api }` and goes no further, so callers need no `.catch`.
globalThis.__LX_CALLBACK__ = function (api, callback) {
  return function (...args) {
    const failed = (error) => failures({ error, source: { kind: "callback", api } }, null);
    let result;
    try {
      result = callback.apply(this, args);
    } catch (error) {
      failed(error);
      return undefined;
    }
    if (result && typeof result.then === "function") return Promise.resolve(result).then(undefined, failed);
    return result;
  };
};

// A thrown or rejected App hook is reported, then fails as before.
function reportingHook(appInstance, name) {
  const hook = appInstance[name];
  if (typeof hook !== "function") return;
  appInstance[name] = function (...args) {
    const failed = (error) => failures({ error, source: { kind: "app", hook: name } }, null);
    let result;
    try {
      result = hook(...args);
    } catch (error) {
      failed(error);
      throw error;
    }
    if (result && typeof result.then === "function") {
      return result.then(undefined, (error) => {
        failed(error);
        throw error;
      });
    }
    return result;
  };
}

const APP_HOOKS = ["onLaunch", "onOpen", "onShow", "onHide", "onScreenshot", "onError"];

function registerApp(appConfig) {
  if (!appConfig || typeof appConfig !== "object") {
    throw new Error("App registration requires a configuration object");
  }

  for (const key of Object.keys(appConfig)) {
    if (!APP_HOOKS.includes(key)) {
      throw new TypeError(`App: '${key}' is not an App hook; keep app state in a module the pages import`);
    }
  }
  const appInstance = {};
  for (const [key, value] of Object.entries(appConfig)) {
    appInstance[key] = value;
  }

  if ("onError" in appConfig && typeof appConfig.onError !== "function") {
    throw new TypeError("App: onError is a function: onError(failure) { … }");
  }
  for (const name of ["onShow", "onHide", "onScreenshot"]) reportingHook(appInstance, name);
  followAfterFirstShow(appInstance);
  answerOpens(appInstance);

  new LxAppSvc(appInstance);
  __APP_INSTANCE__ = appInstance;
  return appInstance;
}

// What an open asks is `{ request, asked, gate }`: hooks read `request`; the host opens the page
// at `asked` when they answer nothing, and waits for the answer to `gate`.
function readRequest(wire) {
  const { request } = typeof wire === "string" ? JSON.parse(wire) : wire;
  return request && Object.freeze(request);
}

// `onOpen` answers a target, "handled", or nothing, which opens what was asked. One that fails
// opens nothing of it. `onLaunch` goes first: with a page of its own `onOpen` is not asked.
function answerOpens(appInstance) {
  const { onLaunch, onOpen } = appInstance;
  const report = (hook) => (error) => failures({ error, source: { kind: "app", hook } }, null);
  const ask = (request) => Promise.resolve()
    .then(() => onOpen(request))
    .then((answer) => answer || null, (error) => {
      report("onOpen")(error);
      return "handled";
    });
  if (typeof onOpen === "function") appInstance.onOpen = (wire) => ask(readRequest(wire));
  appInstance.onLaunch = (wire) => {
    const request = readRequest(wire);
    return Promise.resolve()
      .then(() => (onLaunch ? onLaunch(Object.freeze({ link: request ? request.link : null })) : null))
      .catch(report("onLaunch"))
      .then((target) => target || (request && typeof onOpen === "function" ? ask(request) : null));
  };
}

// The host calls `__lxFollow` with a target it did not open itself; `afterShow` is for one chosen
// before the lxapp had a page.
function followAfterFirstShow(appInstance) {
  let shown;
  const firstShown = new Promise((resolve) => (shown = resolve));
  const onShow = appInstance.onShow;
  appInstance.onShow = function (...args) {
    shown();
    return onShow ? onShow(...args) : undefined;
  };
  globalThis.__lxFollow = (target, hook, afterShow) => {
    const { reuse, ...to } = target;
    const go = () => Promise.resolve()
      .then(() => (reuse ? lx.nav.go(to, { reuse }) : lx.nav.go(to)))
      .catch((error) => console.error(`App.${hook} target failed:`, error));
    if (afterShow) firstShown.then(go);
    else go();
  };
}

const APP_BRAND = Symbol.for("lingxia.app");

globalThis.__registerApp = registerApp;
globalThis.__registerDefinedApp = function (definition) {
  if (!definition || definition[APP_BRAND] !== true) {
    throw new TypeError(
      "lxapp.ts must default-export defineApp({ onLaunch }) from '@lingxia/logic'",
    );
  }
  return registerApp(definition);
};
