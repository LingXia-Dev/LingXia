const TINY_PNG =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

function testIdFromCss(css) {
  const match = String(css).match(/\[data-testid=["']?([^"'\]]+)/);
  return match ? match[1].replace(/\\/g, "") : undefined;
}

/**
 * Mirrors the host's dialog watch: `driver` is `lxapp().dialogs`, and
 * `logic` is what the app's Logic does when it calls `lx.ui.toast`,
 * `lx.ui.alert` / `confirm` or `lx.ui.actionSheet`. Watched, a dialog is recorded and
 * drawn until the spec queued an answer of its kind, then answered or
 * refused. A drawn modal or sheet returns `{ drawn, close(choice) }`: the
 * user's tap. Unwatched, `"presented"`.
 */
function createDialogs() {
  let watch;
  const end = () => {
    for (const wake of watch?.waiters ?? []) wake(null);
    watch = undefined;
  };
  const watched = () => {
    if (!watch) throw new Error("dialogs of demo-app are not watched");
    return watch;
  };
  const fail = (message) => {
    if (watch.failure !== undefined) return;
    watch.failure = message;
    for (const wake of watch.waiters.splice(0)) wake(message);
  };
  const driver = {
    watch() {
      end();
      watch = { toasts: [], modals: [], sheets: [], modalAnswers: [], sheetAnswers: [], strictModals: false, strictSheets: false, waiters: [], failure: undefined };
    },
    unwatch() {
      const left = { modalAnswers: watch?.modalAnswers.length ?? 0, actionSheetAnswers: watch?.sheetAnswers.length ?? 0 };
      end();
      return left;
    },
    async unanswered() {
      const current = watched();
      if (current.failure !== undefined) return current.failure;
      return new Promise((resolve) => current.waiters.push(resolve));
    },
    toasts: () => structuredClone(watched().toasts),
    modals: () => structuredClone(watched().modals),
    actionSheets: () => structuredClone(watched().sheets),
    answerNextModal(answer) {
      if (typeof answer?.confirm !== "boolean" || Object.keys(answer).length !== 1) throw new Error("answerNextModal takes { confirm: true | false }");
      watched().modalAnswers.push(answer.confirm);
    },
    answerNextActionSheet(answer) {
      const valid = answer && Object.keys(answer).length === 1 &&
        (answer.cancel === true || (Number.isInteger(answer.index) && answer.index >= 0));
      if (!valid) throw new Error("answerNextActionSheet takes { index } or { cancel: true }");
      watched().sheetAnswers.push(answer);
    },
    setAnswerMode(mode) {
      const current = watched();
      for (const [key, value] of Object.entries(mode ?? {})) {
        if (!["modals", "actionSheets"].includes(key) || !["draw", "strict"].includes(value)) {
          throw new Error(`setAnswerMode: ${key} must be 'draw' or 'strict'`);
        }
      }
      const previous = { modals: current.strictModals ? "strict" : "draw", actionSheets: current.strictSheets ? "strict" : "draw" };
      if (mode.modals !== undefined) current.strictModals = mode.modals === "strict";
      if (mode.actionSheets !== undefined) current.strictSheets = mode.actionSheets === "strict";
      return previous;
    },
  };
  const logic = {
    showToast(message, { tone = "default", loading = false, modal = false, durationMs = 1500 } = {}) {
      watch?.toasts.push({ message, tone, loading, modal, durationMs, at: Date.now() });
      return "presented";
    },
    showModal({ title = "", content = "", confirmText, cancelText, showCancel = true }) {
      if (!watch) return "presented";
      const confirm = watch.modalAnswers.shift();
      const record = { title, message: content, answer: confirm === undefined ? null : { confirm } };
      if (confirmText !== undefined) record.confirmText = confirmText;
      if (cancelText !== undefined && showCancel) record.cancelText = cancelText;
      watch.modals.push(record);
      if (confirm === undefined && !watch.strictModals) {
        record.drawn = true;
        return { drawn: true, close: (choice) => { record.answer = { confirm: choice }; } };
      }
      if (confirm !== undefined) return { confirm };
      const message = `a modal appeared with no answer queued: title ${JSON.stringify(title)}, message ${JSON.stringify(content)}`;
      fail(message);
      throw new Error(message);
    },
    showActionSheet(items) {
      if (!watch) return "presented";
      const answer = watch.sheetAnswers.shift();
      const record = { items, answer: answer ?? null };
      watch.sheets.push(record);
      if (answer === undefined && !watch.strictSheets) {
        record.drawn = true;
        return { drawn: true, close: (choice) => { record.answer = choice; } };
      }
      if (answer?.cancel) return { cancel: true };
      if (answer && answer.index < items.length) return { index: answer.index };
      const message = answer ? `the queued action sheet answer { index: ${answer.index} } is outside its ${items.length} items`
        : `an action sheet appeared with no answer queued: items ${JSON.stringify(items)}`;
      fail(message);
      throw new Error(message);
    },
  };
  return { driver, logic, get watching() { return watch !== undefined; } };
}

/**
 * `calls` with each relaunch's `timeoutMs` checked to be what a spec of `timeout` had left
 * (a little under it), then written `"left"`.
 */
export function startWaits(calls, timeout) {
  return calls.map(([name, options]) => {
    if (name !== "reset" || options.timeoutMs === undefined) return [name, options];
    if (!(options.timeoutMs <= timeout && options.timeoutMs > timeout - 5_000)) {
      throw new Error(`a relaunch waited ${options.timeoutMs}ms, not the ${timeout}ms spec's time left`);
    }
    return [name, { ...options, timeoutMs: "left" }];
  });
}

export function createWorld(options = {}) {
  const worldFrames = options.frames;
  const worldOwed = options.owed;
  const elements = options.elements ? [...options.elements] : [];
  const evalResults = new Map();
  const evalCalls = new Map();
  let instances = 0;
  let hudOn = false;
  let webgpu = null;
  /** What `page.environment` was sent, in order. */
  const environments = [];
  // Every landing is a new page instance, as navigation is on a real host.
  const landedPage = (name) =>
    ({ name, path: `pages/${name}/index`, instanceId: `p${++instances}`, current: true, inStack: true, ready: true, webviewAttached: true });
  let currentPage = landedPage("home");
  const stack = [currentPage];
  /** Every nav action as `[method, options]`, to check what the fixture sent. */
  const navCalls = [];
  let relaunchError;
  let blocked = false;
  /** Globals a script sees in Logic / the WebView; unset, scripts echo back. */
  let logicGlobals;
  let pageGlobals;
  const evaluated = [];
  // The `page` each page eval named (`undefined`: the current page).
  const evaluatedPages = [];
  // The `timeoutMs` each eval (Logic or page) was sent with.
  const evalTimeouts = [];
  /** Every page-driver call as `[method, page]` (`page`: the target it named, if any). */
  const pageTargets = [];
  /** Public page actions by name: `(payload, pageEntry) => result`. */
  const pageActions = new Map();
  /** Every `page.action` call as sent. */
  const actionCalls = [];
  /** Logic `data` of page instances, by instance id or page name. */
  const pageData = new Map();
  const keyFor = (map, script) => map.has(script) ? script : [...map.keys()].find((key) => script.includes(key));

  // Mirror the targets: a script is evaluated as JS against the given
  // globals, and a thrown error reaches the test context as a plain Error
  // whose message carries the remote name, as the host's eval error does.
  async function evaluate(globals, script) {
    evaluated.push(script);
    const names = Object.keys(globals);
    try {
      const run = new Function(...names, `return eval(${JSON.stringify(script)});`);
      return await run(...names.map((name) => globals[name]));
    } catch (error) {
      const remote = new Error(`${error?.name ?? "Error"}: ${error?.message ?? error}`);
      remote.code = "E_EVAL";
      throw remote;
    }
  }

  function matches(element, css) {
    // Role selectors are comma lists of `tag`, `tag[attr="v"]` and `[role="v"]`.
    if (css.includes(", ")) return css.split(", ").some((part) => matchesChain(element, part));
    return matchesChain(element, css);
  }

  // `A B`: B with an ancestor (`element.parent`) matching A.
  function matchesChain(element, css) {
    const chain = css.split(/\s+(?=(?:[^"]*"[^"]*")*[^"]*$)/);
    if (!matchesOne(element, chain.pop())) return false;
    for (let node = element.parent; node && chain.length; node = node.parent) {
      if (matchesOne(node, chain[chain.length - 1])) chain.pop();
    }
    return chain.length === 0;
  }

  function matchesOne(element, css) {
    const attribute = css.match(/^([a-z0-9]*)\[(role|type|href)(?:="([^"]*)")?\]$/);
    if (attribute) {
      const [, tag, name, value] = attribute;
      if (tag && element.tag !== tag) return false;
      if (name === "role") return element.role === value;
      if (name === "type") return element.type === value;
      return element.href !== undefined;
    }
    if (css === "[data-testid]") return element.testId !== undefined;
    const testId = testIdFromCss(css);
    if (testId) return element.testId === testId;
    if (css.startsWith("#")) return element.id === css.slice(1);
    if (element.css && element.css === css) return true;
    return element.tag === css;
  }

  /**
   * The live page a page-driver call targets: the current one, or the stack
   * entry `target` names (an instance id or a page name). A page no longer
   * live rejects as the host does.
   */
  function pageEntry(method, target) {
    pageTargets.push([method, target]);
    if (target === undefined) return currentPage;
    const entry = stack.find((item) => item.instanceId === target || item.name === target);
    if (!entry) {
      throw Object.assign(new Error(`E_PAGE_NOT_ACTIVE: page ${target} is not active`), { code: "E_PAGE_NOT_ACTIVE" });
    }
    return entry;
  }

  /** Elements with a `page` (name or instance id) exist on that page only. */
  function onPage(element, entry) {
    return element.page === undefined || element.page === entry.name || element.page === entry.instanceId;
  }

  function queryAll(css, entry = currentPage) {
    return elements.filter((element) => element.attached !== false && onPage(element, entry) && matches(element, css));
  }

  /** `getPage(instanceId)` as Logic answers it: a live instance, or undefined. */
  function getPage(instanceId) {
    const entry = stack.find((item) => item.instanceId === instanceId);
    if (!entry) return undefined;
    return { route: entry.path, data: pageData.get(entry.instanceId) ?? pageData.get(entry.name) ?? {} };
  }

  /** Gestures as sent; `gestureHost` shapes the fake host's answers. */
  const gestureCalls = [];
  const gestureHost = { inputs: [], capabilities: ["chrome", "refreshIndicator", "hostInput"], delivered: "window", indicator: undefined, nextFinger: 1, pointer: "coarse" };
  const gesture = {
    inputs() { return [...gestureHost.inputs]; },
    capabilities() { return [...gestureHost.capabilities]; },
    async perform(options) {
      if (gestureHost.inputs.length === 0) throw Object.assign(new Error("E_NOT_SUPPORTED: no gestures"), { code: "E_NOT_SUPPORTED" });
      gestureCalls.push(structuredClone(options));
      gestureHost.onPerform?.(options);
      // `gestureHost.lost` drops the touch before it reaches the page.
      if (!gestureHost.lost) gestureHost.pointerSeq = (gestureHost.pointerSeq ?? 0) + 1;
      // A tap lands on the element under its point, as a finger's would.
      const presses = options.shape?.kind === "tap" ? options.shape.count ?? 1
        : options.shape?.kind === "hold" && options.shape.durationMs === 0 ? 1 : 0;
      if (presses > 0) {
        const [x, y] = options.shape.at;
        const under = elements.filter((element) => {
          const r = element.targetRect ?? element.rect;
          return r && element.visible !== false && x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height;
        }).at(-1);
        if (under) {
          under.tapped = (under.tapped ?? 0) + presses;
          if (typeof under.onClick === "function") under.onClick(under);
        }
      }
      const finger = options.end === "hold" ? (options.finger ?? gestureHost.nextFinger++) : undefined;
      return { input: options.input ?? gestureHost.inputs[0], delivered: gestureHost.delivered, events: 3, durationMs: 10,
        ...(finger !== undefined ? { finger } : {}) };
    },
    // `gestureHost.receiver(options)` answers who takes a touch; unset, the host cannot tell.
    async receiver(options) {
      if (!gestureHost.receiver) throw Object.assign(new Error("E_NOT_SUPPORTED: no receiver"), { code: "E_NOT_SUPPORTED" });
      return gestureHost.receiver(options);
    },
    async viewport() { return { left: 0, top: 0, width: 400, height: 800 }; },
    async chrome({ scope } = {}) {
      // A function stands for chrome that changes between reads (a sheet sliding in).
      const chrome = typeof gestureHost.chrome === "function" ? gestureHost.chrome() : gestureHost.chrome;
      return (chrome ?? []).filter((e) => !scope || e.scope === scope);
    },
    async refreshIndicator() {
      if (!gestureHost.indicator) throw Object.assign(new Error("E_NOT_SUPPORTED: no indicator"), { code: "E_NOT_SUPPORTED" });
      return gestureHost.indicator();
    },
    async edgeBack() { throw Object.assign(new Error("E_NOT_SUPPORTED: edge back is a system gesture"), { code: "E_NOT_SUPPORTED" }); },
  };

  /** `pointer.move` points, and `pinState` calls, in order. */
  const pointerMoves = [];
  const pins = [];
  const page = {
    gesture,
    pointer: {
      async move({ at }) {
        // Desktop hosts inject into the window; others have no app mouse.
        if (options.mouse === false) throw new Error("not supported: app mouse input is not implemented for this platform");
        pointerMoves.push(at);
        return {};
      },
    },
    async pinState(pin) {
      pageEntry("pinState", pin.page);
      pins.push(pin);
    },
    async query({ css, within, all, index = 0, page: pageName }) {
      const entry = pageEntry("query", pageName);
      const found = queryAll(css, entry);
      let pairs = found.map((element, i) => [element, i]);
      if (within) {
        const scope = queryAll(within.css, entry)[within.index];
        const isDescendant = (el, ancestor) => {
          for (let cur = el.parent; cur; cur = cur.parent) {
            if (cur === ancestor) return true;
          }
          return false;
        };
        pairs = scope ? pairs.filter(([el]) => isDescendant(el, scope)) : [];
      }
      if (all) {
        return {
          total: pairs.length,
          items: pairs.map(([element, globalIndex]) => serialize(element, globalIndex, pairs.length)),
        };
      }
      const pair = pairs[index];
      if (!pair) {
        return { exists: false, index, total: pairs.length, visible: false, enabled: false, editable: false };
      }
      return serialize(pair[0], pair[1], pairs.length);
    },
    // An element's `coveredBy` test id stands for a node over it in the presented frame.
    async hit({ css, index = 0, page: pageName }) {
      const target = queryAll(css, pageEntry("hit", pageName))[index];
      if (!target) throw Object.assign(new Error(`Element not found: ${css}`), { code: "E_NOT_FOUND", reason: "elementNotFound" });
      if (target.coveredBy) return { node: { identity: "cover", testId: target.coveredBy, tag: "view" }, inside: false };
      return { node: { identity: `node-${target.testId ?? "x"}`, ...(target.testId ? { testId: target.testId } : {}), tag: "button" }, inside: true };
    },
    async inputSeq() {
      return gestureHost.pointerSeq ?? 0;
    },
    async settle({ after }) {
      if ((gestureHost.pointerSeq ?? 0) <= after) {
        throw Object.assign(new Error("E_TIMEOUT: the press never reached the page"), { code: "E_TIMEOUT" });
      }
      gestureHost.settles = (gestureHost.settles ?? 0) + 1;
    },
    async semanticAction({ css, index = 0, name, page: pageName }) {
      const target = queryAll(css, pageEntry("semanticAction", pageName))[index];
      if (!target) throw new Error(`semanticAction missed ${css}`);
      (target.actions ??= []).push(name);
    },
    async click({ css, index, force, page: pageName }) {
      if (blocked) throw new Error("fixture should not reach the app after abort");
      const found = queryAll(css, pageEntry("click", pageName));
      const target = typeof index === "number" ? found[index] : found.find((element) => element.visible !== false);
      if (!target || (target.visible === false && !force)) throw new Error(`click missed ${css}`);
      target.clicked = (target.clicked ?? 0) + 1;
      target.forced = force === true;
      if (typeof target.onClick === "function") target.onClick(target);
    },
    async fill({ css, text, index, force, page: pageName }, method = "fill") {
      if (blocked) throw new Error("fixture should not reach the app after abort");
      const found = queryAll(css, pageEntry(method, pageName));
      const target = typeof index === "number" ? found[index] : found.find((element) => element.visible !== false);
      if (!target || (target.visible === false && !force)) throw new Error(`fill missed ${css}`);
      target.value = text;
      target.forced = force === true;
    },
    async type({ css, text, index, page: pageName }) {
      return page.fill({ css, text, index, page: pageName }, "type");
    },
    async press({ css, key, index, page: pageName }) {
      const found = queryAll(css, pageEntry("press", pageName));
      const element = typeof index === "number" ? found[index] : found[0];
      if (!element) throw new Error(`press missed ${css}`);
      (element.pressed ??= []).push(key);
    },
    async scroll(options = {}) {
      pageEntry("scroll", options.page);
    },
    async scrollTo({ css, index = 0, page: pageName }) {
      const target = queryAll(css, pageEntry("scrollTo", pageName))[index];
      if (!target) throw new Error(`Element not found: ${css}`);
      target.inViewport = true;
      target.scrolledTo = (target.scrolledTo ?? 0) + 1;
      if (target.revealedRect) target.visibleRect = target.revealedRect;
    },
    async uiFrame(...args) {
      if (args.length > 0 && args[0] === undefined) throw new TypeError("Not JS Object");
      const [options] = args;
      pageEntry("uiFrame", options?.page);
      const windowMs = options?.windowMs ?? 5000;
      const stats = { p50: 16.67, p95: 18.2, p99: 33.3, max: 40 };
      return {
        renderer: "gpu", page: "1", commit: 3, firstPresentAt: 42, lastPresentAt: 900, frames: worldFrames?.() ?? 120,
        profile: "release", firstPresentEpochMs: null, lastPresentEpochMs: null, content: null,
        owed: worldOwed ? worldOwed() : false, chromeSnapshot: 0, transition: null,
        budget: { overruns: 0 }, composite: null, backdropCache: null, stagesMs: null, webgpu,
        workerQueueUs: { last: 0, p50: 0, max: 0 }, evalMs: { last: 0, max: 0 }, imageCacheBytes: 0,
        imageCacheEntries: 0, animationFrames: 0, wakeups: 0, hud: hudOn, nodes: 42,
        pointer: gestureHost.pointer ?? null,
        reveal: {
          deadlines: 0, watchdogs: 0, windowCovered: false, covers: 0, snapshotShown: false, lastCoverMs: null,
          blanks: 0, lastBlankMs: null, lastReveal: { reason: "frame", atMs: 40 },
        },
        pacing: {
          windowMs, frames: 60, samples: 59, refreshMs: 16.67, frameTimeMs: stats, fps: 59.9, dropped: 1, jank: 1,
          late: 0, cpuMs: stats, queueMs: stats, gpuMs: null,
          inputToPresent: { count: 0, lastMs: null, ms: null },
          firstPresentMs: 40, firstPresentReason: "frame", reveals: 1, revealMs: null,
        },
      };
    },
    async hud({ page: pageName, on }) {
      pageEntry("hud", pageName);
      hudOn = on;
      return { hud: on };
    },
    async environment(options) {
      pageEntry("environment", options.page);
      if (options.read) return { appearance: null, still: false, textScale: [[0, 0], [17, 20]], language: "en-US" };
      environments.push(options);
      return options.clear ? { appearance: null, still: false } : { appearance: options.appearance ?? null, still: options.still };
    },
    async screenshot(...args) {
      // The host binding's options are optional but not nullable.
      if (args.length > 0 && args[0] === undefined) throw new TypeError("Not JS Object");
      const [options] = args;
      pageEntry("screenshot", options?.page);
      return { format: "png", base64: TINY_PNG, width: 1, height: 1 };
    },
    /** A page's public action, as the host invokes it through the page's bridge. */
    async action(options) {
      const { page: target, name, payload } = options;
      actionCalls.push({ ...options });
      if (blocked) throw new Error("fixture should not reach the app after abort");
      const entry = pageEntry("action", target);
      const handler = pageActions.get(name);
      const refused = (cause) => Object.assign(new Error(`page action ${name} rejected: ${cause}`),
        { code: "E_PAGE_ACTION", data: { action: name, cause } });
      if (!handler) throw refused(`page ${entry.name} has no public action ${JSON.stringify(name)}`);
      try {
        return await handler(payload, entry);
      } catch (error) {
        // An action's own code passes through; anything else is E_PAGE_ACTION.
        if (error?.code) throw error;
        throw refused(String(error));
      }
    },
    async eval({ script, page: target, timeoutMs }) {
      evaluatedPages.push(target);
      evalTimeouts.push(timeoutMs);
      const entry = pageEntry("eval", target);
      if (pageGlobals) return evaluate(pageGlobals, script);
      // The locator's read-only attribute probe.
      const probe = script.match(/querySelectorAll\((".*?")\)\[(\d+)\][\s\S]*for \(const name of (\[.*?\])\)/);
      if (probe) {
        const element = queryAll(JSON.parse(probe[1]), entry)[Number(probe[2])];
        const out = {};
        for (const name of JSON.parse(probe[3])) out[name] = element?.attributes?.[name] ?? null;
        return out;
      }
      // The locator's actionability probe: an element outside the viewport
      // fails the hit test, as a real page would.
      const actionability = script.match(/querySelectorAll\((".*?")\)\[(\d+)\][\s\S]*elementFromPoint/);
      if (actionability) {
        const element = queryAll(JSON.parse(actionability[1]), entry)[Number(actionability[2])];
        if (element?.inViewport === false) return "element is obscured";
      }
      return true;
    },
  };

  const nav = {
    async reset(target, options) {
      navCalls.push(["reset", { ...target, ...options }]);
      if (blocked) throw new Error("fixture should not reach the app after abort");
      if (relaunchError) throw relaunchError;
      currentPage = landedPage(target.page ?? target.tab);
      stack.splice(0, stack.length, currentPage);
      return currentPage;
    },
    async current() {
      return currentPage;
    },
    async stack() {
      return stack.map(entry => ({ ...entry }));
    },
    async info(options) {
      const name = options?.page;
      if (name === undefined) return currentPage;
      return stack.find((entry) => entry.name === name || entry.instanceId === name)
        ?? { name, path: `pages/${name}/index`, instanceId: null, current: false, inStack: false, ready: false, webviewAttached: false };
    },
    async go(target, options) {
      navCalls.push(["go", { ...target, ...options }]);
      currentPage = landedPage(target.page ?? target.tab);
      if (target.tab) stack.splice(0, stack.length, currentPage);
      else if (options?.replace) stack.splice(stack.length - 1, 1, currentPage);
      else stack.push(currentPage);
      return currentPage;
    },
    async back(n, options) {
      navCalls.push(["back", { ...options, ...(n === undefined ? {} : { n }) }]);
      for (let popped = 0; popped < (n ?? 1) && stack.length > 1; popped++) stack.pop();
      currentPage = stack[stack.length - 1];
      return currentPage;
    },
  };

  const dialogs = createDialogs();
  const app = {
    page,
    nav,
    // The window feedback layer reads the same elements: press specs only need its locators.
    feedback: page,
    dialogs: dialogs.driver,
    mock: { async reset() { return { generation: 0, function: null }; } },
    async info() {
      return {
        appId: options.appId ?? "demo-app",
        appName: "Demo",
        version: "0.0.0",
        releaseType: "developer",
        sessionId: 1,
        status: "running",
        home: true,
        inStack: true,
        currentPage: currentPage.path,
        initialRoute: "pages/home/index",
        pagesCount: 1,
        pageEntries: [{ name: "home", path: "pages/home/index" }],
        pageStack: stack.map((item) => item.path),
        tabBar: null,
        navigationBar: null,
        logicFeatures: {},
        lxappDir: "",
        dataDir: "",
        cacheDir: "",
      };
    },
    async pages() {
      return [{ name: "home", path: "pages/home/index" }];
    },
    async surfaceLayout() {
      return { sizeClass: "compact", mains: ["main"] };
    },
    async eval({ script, captureCalls, timeoutMs }) {
      evalTimeouts.push(timeoutMs);
      if (blocked) throw new Error("fixture should not reach the app after abort");
      let value = script;
      // A seeded key names the script, or text inside the function a spec
      // passed to `t.app.logic.eval`.
      const seeded = keyFor(evalResults, script);
      // Logic answers `getPage` for the live stack unless a test says otherwise.
      if (seeded === undefined && (logicGlobals || script.includes("__lxGetPage"))) {
        value = await evaluate({ __lxGetPage: getPage, ...logicGlobals }, script);
      }
      if (seeded !== undefined) {
        value = evalResults.get(seeded);
        // A seeded function answers as the host would, given the eval's budget.
        if (typeof value === "function") value = await value({ timeoutMs });
        if (value instanceof Error) throw value;
      }
      // Mirror the runtime: with `captureCalls` the result is wrapped and
      // carries what the script reached. Tests seed that through `setCalls`.
      if (captureCalls) {
        // Mirror the runtime: `value` is absent when the script returns undefined.
        const calls = keyFor(evalCalls, script);
        const envelope = { __lxEval: 1, calls: calls === undefined ? [] : evalCalls.get(calls) };
        if (value !== undefined) envelope.value = value;
        return envelope;
      }
      return value;
    },
  };

  function serialize(element, index, total) {
    return {
      exists: true,
      index,
      total,
      tag: element.tag ?? "div",
      type: element.type ?? null,
      id: element.id ?? null,
      name: element.name ?? null,
      role: element.role ?? null,
      ariaLabel: element.ariaLabel ?? null,
      placeholder: null,
      visible: element.visible !== false,
      inViewport: element.visible !== false && element.inViewport !== false,
      enabled: element.enabled !== false,
      editable: element.editable !== false,
      ...Object.fromEntries(["checked", "pressed", "selected", "expanded", "busy"]
        .filter((state) => element[state] !== undefined).map((state) => [state, element[state]])),
      text: element.text ?? "",
      textTruncated: false,
      value: element.value ?? null,
      valueTruncated: false,
      rect: element.rect ?? { left: 0, top: 0, width: 10, height: 10, right: 10, bottom: 10, centerX: 5, centerY: 5, viewportWidth: 100, viewportHeight: 100 },
      ...(element.renderer ? { renderer: element.renderer } : {}),
      ...(element.visibleRect !== undefined ? { visibleRect: element.visibleRect } : {}),
      ...(element.selection !== undefined ? { selection: element.selection } : {}),
      // A GPU page answers its data-* attributes in the query; it has no DOM to eval.
      ...(element.renderer === "gpu" ? { attributes: element.attributes ?? {} } : {}),
    };
  }

  return {
    TINY_PNG,
    elements,
    app,
    get hud() { return hudOn; },
    get webgpu() { return webgpu; },
    set webgpu(value) { webgpu = value; },
    environments,
    pointerMoves,
    pins,
    /** The app's Logic opening dialogs (`logic`), and whether the runner watches them. */
    dialogs,
    navCalls,
    /** Make the next relaunches reject with `error` (undefined restores). */
    failRelaunch(error) {
      relaunchError = error;
    },
    add(element) {
      elements.push({ attached: true, visible: true, ...element });
      return elements[elements.length - 1];
    },
    /** Register a public page action: `handler(payload, pageEntry)` answers it. */
    setAction(name, handler) {
      pageActions.set(name, handler);
    },
    /** Set a page instance's Logic data, by instance id or page name. */
    setPageData(key, data) {
      pageData.set(key, data);
    },
    /** The live page stack, bottom first. */
    stack,
    get currentPage() {
      return currentPage;
    },
    pageTargets,
    actionCalls,
    gestureCalls,
    gestureHost,
    setEval(script, value) {
      evalResults.set(script, value);
    },
    /** What the runtime should report the script reached. */
    setCalls(script, calls) {
      evalCalls.set(script, calls);
    },
    block() {
      blocked = true;
    },
    /** Evaluate Logic scripts against these globals (`lx`, `__lxPageStack`, …). */
    useLogic(globals) {
      logicGlobals = globals;
    },
    /** Evaluate page scripts against these globals (`document`, `window`). */
    usePage(globals) {
      pageGlobals = globals;
    },
    /** Every script actually evaluated, in order. */
    evaluated,
    evaluatedPages,
    evalTimeouts,
    unblock() {
      blocked = false;
    },
  };
}

/** Methods that install something the host scopes to the open attempt. */
const INSTALLS = new Set(["route", "use", "install"]);

/**
 * Mirrors the host's spec attempts and revoke: with `options.attempts`, what
 * a driver installs while an attempt is open belongs to it and is removed
 * when it ends; installs between attempts are refused; after `revoke` every
 * driver call of the context rejects with `E_AUTOMATION_PRIVILEGE`.
 */
function attemptHost(options) {
  const state = {
    next: 0,
    open: undefined,
    opened: false,
    revoked: undefined,
    /** Every install, `{ attempt, what, handle }`. */
    installs: [],
    /** `endAttempt` rejects with this once (a host that cannot remove). */
    failSweep: undefined,
    /** Driver calls the host refused, as `path`. */
    refused: [],
  };
  const refuse = (path) => {
    state.refused.push(path);
    return Object.assign(new Error(`E_AUTOMATION_PRIVILEGE: automation access of this run was revoked: ${state.revoked}`), {
      code: "E_AUTOMATION_PRIVILEGE",
    });
  };
  const sweep = async (token) => {
    const mine = state.installs.filter((entry) => entry.attempt === token);
    state.installs = state.installs.filter((entry) => entry.attempt !== token);
    const counts = { routes: 0, scenarios: 0, clocks: 0, droppedTimers: 0 };
    for (const entry of mine) {
      if (entry.what === "route") { await entry.handle?.unroute?.(); counts.routes += 1; }
      else if (entry.what === "use") { await entry.handle?.unroute?.(); counts.scenarios += 1; }
      else { await entry.driver?.uninstall?.(); counts.clocks += 1; }
    }
    return counts;
  };
  const gate = (target, path) => new Proxy(target, {
    get(object, prop) {
      const value = Reflect.get(object, prop, object);
      if (typeof prop !== "string") return value;
      if (typeof value === "function") {
        return (...args) => {
          if (state.revoked !== undefined) throw refuse(`${path}${prop}`);
          const install = options.attempts && INSTALLS.has(prop);
          if (install && state.opened && state.open === undefined) {
            throw new Error("no spec is running: the run refuses installs between specs");
          }
          const result = value.apply(object, args);
          if (install) {
            const entry = { attempt: state.open, what: prop, driver: object };
            state.installs.push(entry);
            if (result && typeof result.then === "function") return result.then((handle) => { entry.handle = handle; return handle; });
            entry.handle = result;
          }
          return result && typeof result === "object" && typeof result.then !== "function" ? gate(result, `${path}${prop}().`) : result;
        };
      }
      return value && typeof value === "object" ? gate(value, `${path}${prop}.`) : value;
    },
  });
  const functions = options.attempts ? {
    beginAttempt() {
      if (state.revoked !== undefined) throw new Error(`revoked: ${state.revoked}`);
      if (state.open !== undefined) throw new Error("an attempt is already open");
      state.next += 1;
      state.open = state.next;
      state.opened = true;
      return state.open;
    },
    async endAttempt(token) {
      if (state.open !== token) throw new Error(`attempt ${token} is not open`);
      state.open = undefined;
      if (state.failSweep) {
        const error = state.failSweep;
        state.failSweep = undefined;
        throw error;
      }
      return sweep(token);
    },
    async revoke(reason) {
      state.revoked = reason;
      const token = state.open;
      state.open = undefined;
      return token === undefined ? { routes: 0, scenarios: 0, clocks: 0, droppedTimers: 0 } : sweep(token);
    },
  } : {};
  return { state, gate, functions };
}

export function installFakeHost(world, options = {}) {
  const events = [];
  const attachments = new Map();
  const args = { ...(options.args ?? {}) };
  // lxdev's run controls (grep, ids, shard, retries, …), apart from args.
  const control = { ...(options.control ?? {}) };
  const logs = options.logs;
  const attempts = attemptHost(options);
  // `false`: the host has not registered its current lxapp yet (a runtime
  // that just reconnected); `lxapp()` without an id rejects as the host does.
  const current = { registered: options.current ?? true };

  globalThis.__LINGXIA_AUTOMATION_HOST__ = {
    args,
    control,
    async attach(name, artifact) {
      attachments.set(name, artifact);
    },
    emit(event) {
      events.push(event);
    },
    logs: logs === undefined
      ? undefined
      : async () => logs,
    ...(options.networkLog ? { networkLog: options.networkLog } : {}),
    ...attempts.functions,
    // Further host functions, e.g. `systemDialogs` and `systemAnswersEnd`.
    ...(options.host ?? {}),
  };

  globalThis.lx = {
    automation() {
      if (attempts.state.revoked !== undefined) {
        throw Object.assign(new Error(`E_AUTOMATION_PRIVILEGE: automation access of this run was revoked: ${attempts.state.revoked}`), {
          code: "E_AUTOMATION_PRIVILEGE",
        });
      }
      const root = {
        lxapp(appId) {
          if (!appId && !current.registered) throw new Error("no current lxapp");
          if (appId && options.apps?.[appId]) return options.apps[appId];
          return world.app;
        },
        ...(options.lxapps ? { lxapps: options.lxapps } : {}),
        ...(options.pageEvents ? { pageEvents: options.pageEvents } : {}),
        ...(options.plugin ? { plugin: options.plugin } : {}),
      };
      // `hostTiers`: the host's own shape — tiers are getters on the root's
      // prototype returning callable objects whose methods live on their
      // prototypes, as Rong host objects on JavaScriptCore are.
      if (options.hostTiers) {
        const proto = { lxapp: root.lxapp };
        for (const [name, tier] of Object.entries(options.hostTiers)) {
          Object.defineProperty(proto, name, { get() { return tier; }, enumerable: true, configurable: true });
        }
        return Object.create(proto);
      }
      if (!options.attempts) return root;
      return {
        lxapp: (appId) => attempts.gate(root.lxapp(appId), `lxapp(${appId ? JSON.stringify(appId) : ""}).`),
        ...(options.lxapps ? { lxapps: attempts.gate(options.lxapps, "lxapps.") } : {}),
      };
    },
  };

  return {
    events,
    attachments,
    args,
    control,
    /** The host's attempts: open token, installs, refused calls, revoke reason. */
    attempts: attempts.state,
    /** Register (or drop) the host's current lxapp. */
    setCurrent(registered) {
      current.registered = registered;
    },
  };
}
