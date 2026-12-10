// Generated from contracts/view/schema.json; do not edit.
(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
  var __defProp = Object.defineProperty;
  var __typeError = (msg) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw TypeError(msg);
  };
  var __export = (target, all2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (var name2 in all2)
      {if(__lx_load(__lx_abort,0))throw __lx_abort;__defProp(target, name2, { get: all2[name2], enumerable: true });}
  };
  var __accessCheck = (obj, member, msg) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return member.has(obj) || __typeError("Cannot " + msg)};
  var __privateGet = (obj, member, getter) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (__accessCheck(obj, member, "read from private field"), getter ? getter.call(obj) : member.get(obj))};
  var __privateAdd = (obj, member, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return member.has(obj) ? __typeError("Cannot add the same private member more than once") : member instanceof WeakSet ? member.add(obj) : member.set(obj, value)};
  var __privateSet = (obj, member, value, setter) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (__accessCheck(obj, member, "write to private field"), setter ? setter.call(obj, value) : member.set(obj, value), value)};
  var __privateMethod = (obj, member, method) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (__accessCheck(obj, member, "access private method"), method)};
  var __privateWrapper = (obj, member, setter, getter) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
    set _(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateSet(obj, member, value, setter);
    },
    get _() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(obj, member, getter);
    }
  })};

  // src/internal.js
  var internal_exports = {};
  __export(internal_exports, {
    List: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return List},
    SizeClassScope: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return SizeClassScope},
    childrenToArray: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return childrenToArray},
    cloneElement: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return cloneElement},
    commit: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return commit},
    configureActions: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureActions},
    configureClasses: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureClasses},
    configureFonts: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureFonts},
    configureI18n: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureI18n},
    configureRelease: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureRelease},
    configureSourceMap: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configureSourceMap},
    createView: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return createView},
    describe: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return describe},
    discard: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return discard},
    dispatch: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return dispatch2},
    elementKey: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return elementKey},
    elementType: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return elementType},
    enableHotSwap: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return enableHotSwap},
    envReads: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return envReads},
    h: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h},
    haptics: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return haptics},
    hasLocalUpdates: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hasLocalUpdates},
    hookIn: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hookIn},
    hookOut: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hookOut},
    keyCaps: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keyCaps},
    keyCommand: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keyCommand},
    listTag: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return listTag},
    measureFrames: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return measureFrames},
    prepare: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return prepare},
    prepareWindows: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return prepareWindows},
    receiveActionResponse: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return receiveActionResponse},
    registerCatalogues: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return registerCatalogues},
    registerLanguageCatalogue: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return registerLanguageCatalogue},
    requestLeave: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return requestLeave},
    reset: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reset},
    reveal: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reveal},
    runTimers: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return runTimers},
    seedLowered: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return seedLowered},
    setLoudFailures: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return setLoudFailures},
    takeActionErrors: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeActionErrors},
    takeActionRequests: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeActionRequests},
    takeCanvas: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeCanvas},
    takeHandlerFailure: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeHandlerFailure},
    takeKeyCommands: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeKeyCommands},
    takeLowered: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeLowered},
    takeMovedAnchors: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeMovedAnchors},
    takeThrown: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return takeThrown},
    timerDue: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return timerDue},
    useAbortSignal: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useAbortSignal},
    useAction: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useAction},
    useBackHandler: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useBackHandler},
    useCanvas: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useCanvas},
    useChannel: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useChannel},
    useConfirmLeave: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useConfirmLeave},
    useEditor: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useEditor},
    useElement: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useElement},
    useEnv: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useEnv},
    useEvery: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useEvery},
    useId: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useId},
    useKeyCommand: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useKeyCommand},
    useList: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useList},
    useLocal: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useLocal},
    useNow: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useNow},
    useRead: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useRead},
    useRef: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useRef},
    useTimer: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useTimer},
    useVideo: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useVideo},
    useView: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useView},
    useWebView: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return useWebView}
  });

  // src/runtime/host-words.js
  var words = globalThis.__lingxiaHostWords instanceof Uint32Array ? globalThis.__lingxiaHostWords : new Uint32Array(2);
  var FAILURE = 2;
  var PICKER = 4;
  var HAPTIC = 8;
  var REVEALS = 16;
  var MEASURES = 32;
  var KEYS = 64;
  var REQUESTS = 128;
  var ERRORS = 256;
  var AUTOMATION = 512;
  var TIMERS = 1024;
  var LOCAL = 2048;
  function mark(bits) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    words[0] |= bits;
  }
  function unmark(bits) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    words[0] &= ~bits;
  }
  function setEnvReads(reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    words[1] = reads;
  }

  // src/runtime/state.js
  var render = {
    active: false,
    candidate: null,
    scope: null,
    view: null,
    lookupLocals: null,
    collectors: [],
    site: null,
    thrown: "",
    // The compiled key path of the hook call now running, from the scope's own root.
    hookPath: [],
    // Dev builds: the hook signature of the component now rendering, which new cells record.
    sig: void 0,
    // Memo: committed subtrees to recall, open component frames, and counters subtrees compare.
    recall: null,
    frames: [],
    lists: 0,
    cellReads: 0,
    contextReads: 0,
    // The providers visible to the component or row factory now running.
    contexts: void 0
  };
  var local = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (page.updates.size > 0 || invalidated) mark(LOCAL);
    else unmark(LOCAL);
  };
  var Updates = class extends Map {
    set(cell, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super.set(cell, value);
      mark(LOCAL);
      return this;
    }
    delete(cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const had = super.delete(cell);
      local();
      return had;
    }
    clear() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super.clear();
      local();
    }
  };
  var invalidated = false;
  var page = {
    committed: null,
    locals: /* @__PURE__ */ new Map(),
    pending: /* @__PURE__ */ new Map(),
    callbacks: /* @__PURE__ */ new Map(),
    updates: new Updates(),
    resources: /* @__PURE__ */ new Map(),
    swap: null,
    get invalidated() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return invalidated;
    },
    set invalidated(on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      invalidated = on;
      local();
    }
  };
  function outsideRender(what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (render.active) throw Error(`VIEW_RENDER: ${what} during render`);
  }

  // src/runtime/profile.js
  var spans = null;
  function clock() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const read3 = globalThis.__lingxiaClock;
    return read3 && read3.phases === true ? read3 : null;
  }
  function now() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const read3 = clock();
    if (!read3) return 0;
    spans ?? (spans = {});
    return read3();
  }
  function spent(name2, since) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (spans && since) spans[name2] = (spans[name2] ?? 0) + globalThis.__lingxiaClock() - since;
  }
  function counted(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (spans) spans[name2] = (spans[name2] ?? 0) + 1;
  }
  function takeSpans() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!spans) return "";
    for (const name2 in spans) {if(__lx_load(__lx_abort,0))throw __lx_abort;spans[name2] = Math.round(spans[name2]);}
    const out = JSON.stringify(spans);
    spans = {};
    return out;
  }

  // src/runtime/cx.js
  function cx(...values) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = [];
    const add2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!value) return;
      if (typeof value === "string" || typeof value === "number") out.push(String(value));
      else if (Array.isArray(value)) value.forEach(add2);
      else if (typeof value === "object") {
        for (const key of Object.keys(value)) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (value[key]) out.push(key);}
      }
    };
    values.forEach(add2);
    return out.join(" ");
  }

  // src/runtime/nodes.js
  var arena = [];
  var epoch = 0;
  var brand = Symbol("ui candidate");
  function resetArena() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    arena = [];
    epoch++;
  }
  function clearArena() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    arena = [];
  }
  var currentArena = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return arena};
  function readNode(node) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const ref = node[brand], offset = ref[1];
    if (ref[0] !== epoch || !arena[offset]) throw Error("VIEW_STALE: candidate from another render");
    return arena[offset];
  }
  var isNode = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Boolean(value && typeof value === "object" && brand in value)};
  var nodeKey = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isNode(value) ? readNode(value)[1].key : void 0};
  function push(record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active) throw Error("VIEW_SCOPE: JSX outside render");
    if (arena.length >= 16384) throw Error("VIEW_LIMIT: candidate arena too large");
    counted("h");
    const handle2 = { [brand]: [epoch, arena.length] };
    arena.push(record3);
    return handle2;
  }
  function h(tag, props, ...children) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { children: supplied, __loc: location2, ...attributes } = props ?? {};
    if (typeof attributes.key === "number" && Number.isFinite(attributes.key)) attributes.key = String(attributes.key);
    return push([tag, attributes, children.length ? children : supplied === void 0 ? [] : [supplied], location2]);
  }
  var elementType = (child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isNode(child) ? readNode(child)[0] : void 0};
  var elementKey = (child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = nodeKey(child);
    return key === void 0 || key === null ? void 0 : String(key);
  };
  var tagName = (tag) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof tag === "string" ? `<${tag}>` : `<${tag?.name || "component"}>`};
  function cloneElement(element, props, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!isNode(element)) throw Error("VIEW_PROP: cloneElement takes one element; use childrenToArray first");
    const [tag, own2, children, location2] = readNode(element);
    if (props === null || typeof props !== "object" || Array.isArray(props)) throw Error("VIEW_PROP: cloneElement takes a props object");
    if ("key" in props || "children" in props) throw Error("VIEW_PROP: cloneElement does not change key or children");
    const override = options3?.override ?? [];
    if (!Array.isArray(override)) throw Error("VIEW_PROP: cloneElement override takes an array of handler names");
    const merged = { ...own2 };
    for (const name2 of Object.keys(props)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if ((/^on[A-Z]/.test(name2) || /[a-z]Action$/.test(name2)) && own2[name2] !== void 0 && !override.includes(name2)) {
        throw Error(`VIEW_PROP: cloneElement would replace ${name2} on ${tagName(tag)}; pass { override: ["${name2}"] } to replace it`);
      }
      merged[name2] = name2 === "className" ? cx(own2.className, props.className) : props[name2];
    }
    return push([tag, merged, children, location2]);
  }
  function Fragment() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw Error("VIEW_FRAGMENT: a fragment is not a component");
  }
  var isFragment = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isNode(value) && readNode(value)[0] === Fragment};
  var kept = (child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return child !== null && child !== void 0 && typeof child !== "boolean" && child !== ""};
  function entries(children, prefix = "", scope2, depth = 0, result2 = []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (depth > 128) throw Error("VIEW_LIMIT: children too deep");
    for (let index = 0; index < children.length; index++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!(index in children)) continue;
      const child = children[index];
      if (result2.length >= 16384) throw Error("VIEW_LIMIT: too many children");
      const slot2 = prefix ? `${prefix}.${index}` : String(index);
      if (Array.isArray(child)) {
        entries(child, slot2, scope2, depth + 1, result2);
        continue;
      }
      if (isFragment(child)) {
        const record3 = readNode(child), props = record3[1];
        if (props.key !== void 0 && typeof props.key !== "string") throw Error("VIEW_KEY: a key is a string or a number");
        const named6 = props.key === void 0 ? scope2 : grouped(scope2, slot2, props.key);
        entries(record3[2], props.key === void 0 ? slot2 : "", named6, depth + 1, result2);
        continue;
      }
      if (!kept(child)) continue;
      const key = nodeKey(child);
      if (!scope2) result2.push({ child, slot: slot2, key });
      else result2.push({ child, key: JSON.stringify([scope2, key ?? `#${slot2}`]) });
    }
    return result2;
  }
  var grouped = (scope2, slot2, key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return scope2 === void 0 ? key : JSON.stringify([scope2, key ?? `#${slot2}`])};
  function flatten(children) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return entries(children).map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.child});
  }
  function childrenToArray(children) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return flatten([children]);
  }

  // src/runtime/data.js
  var frozen = /* @__PURE__ */ new WeakSet();
  function freeze(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.freeze(value);
    frozen.add(value);
    return value;
  }
  function isFrozen(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === null || typeof value !== "object") return true;
    if (frozen.has(value)) return true;
    if (Object.isExtensible(value) || !Object.isFrozen(value)) return false;
    frozen.add(value);
    return true;
  }
  var extensions = /* @__PURE__ */ new WeakMap();
  var extended = (items) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return extensions.get(items)};
  var isPlainObject = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!value || typeof value !== "object" || Array.isArray(value)) return false;
    const proto = Object.getPrototypeOf(value);
    return proto === Object.prototype || proto === null;
  };
  function immutable(value, depth = 0, omitUndefined = false, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (depth > 64) throw Error("VIEW_LOCAL: value too deep");
    if (budget && (budget.left -= typeof value === "string" ? jsonStringBytes(value, budget.left) : 8) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
    if (value === null || typeof value === "string" || typeof value === "boolean") return value;
    if (typeof value === "number" && Number.isFinite(value)) return value;
    if (Array.isArray(value)) return freeze(value.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return immutable(v, depth + 1, omitUndefined, budget)}));
    const proto = value && typeof value === "object" ? Object.getPrototypeOf(value) : void 0;
    if (proto === Object.prototype || proto === null) {
      const out = {};
      for (const k of Object.keys(value)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const v = value[k];
        if (omitUndefined && v === void 0) continue;
        if (budget && (budget.left -= jsonStringBytes(k, budget.left) + 1) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
        const item = immutable(v, depth + 1, omitUndefined, budget);
        if (k === "__proto__") define(out, k, item);
        else out[k] = item;
      }
      return freeze(out);
    }
    throw Error("VIEW_LOCAL: expected JSON value");
  }
  function shared(value, previous, depth = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (depth > 64) throw Error("VIEW_LOCAL: value too deep");
    if (previous === void 0 || value === null || typeof value !== "object") return immutable(value, depth);
    if (Array.isArray(value)) {
      const old2 = Array.isArray(previous) ? previous : [];
      let same7 = Array.isArray(previous) && old2.length === value.length;
      const next = value.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const item = shared(v, old2[i], depth + 1);
        same7 && (same7 = item === old2[i]);
        return item;
      });
      return same7 ? previous : freeze(next);
    }
    if (!isPlainObject(value)) return immutable(value, depth);
    const old = isPlainObject(previous) ? previous : null;
    const entries2 = [];
    let same6 = old !== null;
    for (const key of Object.keys(value)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const had = old !== null && Object.prototype.hasOwnProperty.call(old, key);
      const item = shared(value[key], had ? old[key] : void 0, depth + 1);
      entries2.push([key, item]);
      same6 && (same6 = had && item === old[key]);
    }
    return same6 && entries2.length === Object.keys(old).length ? old : freeze(Object.fromEntries(entries2));
  }
  function applyPatch(root, ops) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const fresh2 = /* @__PURE__ */ new Map();
    for (const op of ops) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (op.path === "") {
        root = op.op === "remove" ? freeze({}) : shared(op.value, root);
        continue;
      }
      const tokens2 = op.path.slice(1).split("/");
      if (op.path.includes("~")) for (let i = 0; i < tokens2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;tokens2[i] = tokens2[i].replace(/~1/g, "/").replace(/~0/g, "~");}
      root = patchAt(root, tokens2, 0, op, fresh2);
    }
    for (const [container2, origin2] of fresh2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      freeze(container2);
      if (origin2) extensions.set(container2, origin2);
    }
    return root;
  }
  function patchAt(node, tokens2, i, op, fresh2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = tokens2[i];
    const array = Array.isArray(node);
    if (i === tokens2.length - 1) return patchLeaf(node, array, key, op, fresh2);
    const slot2 = array ? Number(key) : key;
    const had = array || has(node, key);
    let child = had ? node[slot2] : void 0;
    if (child === void 0 && !array) child = /^\d+$/.test(tokens2[i + 1]) ? [] : {};
    const next = patchAt(child, tokens2, i + 1, op, fresh2);
    if (had && next === node[slot2]) return node;
    const copy2 = mutable(node, fresh2);
    if (array) fresh2.set(copy2, null);
    define(copy2, slot2, next);
    if (!had) sortKeys(copy2);
    return copy2;
  }
  function patchLeaf(node, array, key, op, fresh2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (array) {
      const index = key === "-" ? node.length : Number(key);
      if (op.op === "remove" && index >= node.length) return node;
      const copy3 = mutable(node, fresh2);
      if (op.op !== "add" || index < copy3.length) fresh2.set(copy3, null);
      if (op.op === "add" && index >= copy3.length) copy3.push(immutable(op.value));
      else if (op.op === "add") copy3.splice(index, 0, immutable(op.value));
      else if (op.op === "remove") copy3.splice(index, 1);
      else {
        while (copy3.length < index) {if(__lx_load(__lx_abort,0))throw __lx_abort;copy3.push(null);}
        copy3[index] = shared(op.value, node[index]);
      }
      return copy3;
    }
    const had = has(node, key);
    if (op.op === "remove") {
      if (!had) return node;
      const copy3 = mutable(node, fresh2);
      delete copy3[key];
      return copy3;
    }
    const value = shared(op.value, had ? node[key] : void 0);
    if (had && value === node[key]) return node;
    const copy2 = mutable(node, fresh2);
    define(copy2, key, value);
    if (!had) sortKeys(copy2);
    return copy2;
  }
  function sortKeys(object) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entries2 = Object.entries(object).sort(([a], [b]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return compareKeys(a, b)});
    for (const [key] of entries2) {if(__lx_load(__lx_abort,0))throw __lx_abort;delete object[key];}
    for (const [key, value] of entries2) {if(__lx_load(__lx_abort,0))throw __lx_abort;define(object, key, value);}
  }
  function compareKeys(a, b) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (let i = 0; i < a.length && i < b.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const x = a.codePointAt(i), y = b.codePointAt(i);
      if (x !== y) return x - y;
      if (x > 65535) i++;
    }
    return a.length - b.length;
  }
  function mutable(node, fresh2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (fresh2.has(node)) return node;
    const copy2 = Array.isArray(node) ? node.slice() : Object.fromEntries(Object.entries(node));
    fresh2.set(copy2, Array.isArray(node) && frozen.has(node) ? node : null);
    return copy2;
  }
  function define(target, key, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.defineProperty(target, key, { value, writable: true, enumerable: true, configurable: true });
  }
  function jsonStringBytes(value, limit = Infinity) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const len = value.length;
    if (len + 2 > limit) return Infinity;
    let bytes = 2;
    for (let i = 0; i < len; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const c = value.charCodeAt(i);
      if (c >= 32 && c <= 126 && c !== 34 && c !== 92) {
        bytes += 1;
        continue;
      }
      if (c === 34 || c === 92 || c === 8 || c === 12 || c === 10 || c === 13 || c === 9) bytes += 2;
      else if (c < 32) bytes += 6;
      else if (c < 128) bytes += 1;
      else if (c < 2048) bytes += 2;
      else if (c >= 55296 && c <= 56319 && i + 1 < len && (value.charCodeAt(i + 1) & 64512) === 56320) {
        bytes += 4;
        i++;
      } else if (c >= 55296 && c <= 57343) bytes += 6;
      else bytes += 3;
      if (bytes > limit) return Infinity;
    }
    return bytes;
  }
  function utf8Bytes(value, limit) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value.length > limit) return Infinity;
    if (/^[\x00-\x7f]*$/.test(value)) return value.length;
    let bytes = 0;
    for (const char of value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const c = char.codePointAt(0);
      if (c >= 55296 && c <= 57343) return Infinity;
      bytes += c < 128 ? 1 : c < 2048 ? 2 : c < 65536 ? 3 : 4;
      if (bytes > limit) return Infinity;
    }
    return bytes;
  }
  function validInputText(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return typeof value === "string" && utf8Bytes(value, 65536) <= 65536;
  }
  var hostFiles = (files) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze(files.map(({ path, type: type2, name: name2, size }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze({ path, type: type2, ...typeof name2 === "string" ? { name: name2 } : {}, size })}))};
  var has = (object, key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.prototype.hasOwnProperty.call(object, key)};

  // ../node_modules/@lingxia/logic/dist/error.js
  var LX_ERROR_CODES = [
    "E_ABORT",
    "E_ALREADY_EXISTS",
    "E_INTERNAL",
    "E_INVALID_ARG",
    "E_INVALID_DATA",
    "E_INVALID_STATE",
    "E_IO",
    "E_NETWORK",
    "E_NOT_FOUND",
    "E_NOT_SUPPORTED",
    "E_PERMISSION_DENIED",
    "E_QUOTA",
    "E_TIMEOUT"
  ];
  var LxError = globalThis[Symbol.for("lingxia.LxError")] ?? standaloneLxError();
  var FRAMEWORK_CODES = new Set(LX_ERROR_CODES);
  function throwableCode(code) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return FRAMEWORK_CODES.has(code) || typeof code === "string" && /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/.test(code) && !/^(E|BRIDGE|VIEW)_/.test(code);
  }
  function standaloneLxError() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    class LxError2 extends Error {
      // The host builds its errors as `new LxError(message)` and sets the fields after, so the
      // options are optional at run time though the type requires them.
      constructor(message, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        super(message);
        if (!options3)
          return;
        if (!throwableCode(options3.code)) {
          const got = typeof options3.code === "string" ? options3.code : typeof options3.code;
          const refusal2 = new LxError2(`'${got}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_`);
          Object.assign(refusal2, {
            code: "E_INVALID_ARG",
            data: { argument: 2, path: "code", expected: "an LxErrorCode or an AppErrorCode", got }
          });
          throw refusal2;
        }
        const self = this;
        self.code = options3.code;
        if (options3.reason !== void 0)
          self.reason = options3.reason;
        if (options3.data !== void 0)
          self.data = options3.data;
        if ("cause" in options3)
          self.cause = options3.cause;
      }
    }
    Object.defineProperty(LxError2.prototype, "name", { value: "LxError", writable: true, configurable: true });
    Object.defineProperty(globalThis, Symbol.for("lingxia.LxError"), { value: LxError2 });
    return LxError2;
  }

  // src/runtime/errors.js
  function located(error, frame) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const base = error instanceof Error ? error : Error(String(error));
    if (!base.uiFrames) {
      base.uiFrames = [];
      base.uiMessage = base.message;
      const site = authorSite(base.stack);
      if (site) base.uiFrames.push(site);
    }
    if (base.uiFrames.length < 12) base.uiFrames.push(frame);
    base.message = [base.uiMessage, ...base.uiFrames.map((line) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `  at ${line}`})].join("\n");
    return base;
  }
  var errorName = (code) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return code === "E_ABORT" ? "AbortError" : code === "E_TIMEOUT" ? "TimeoutError" : "LxError"};
  function bridgeError(code, message, data, reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const error = new Error(message ?? code);
    error.name = errorName(code);
    error.code = code;
    if (reason !== void 0) error.reason = reason;
    if (data !== void 0) error.data = data;
    return error;
  }
  var hostFailure = ({ code, reason, message }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze(reason ? { name: errorName(code), code, reason, message } : { name: errorName(code), code, message })};
  var GRAMMAR = /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/;
  var FRAMEWORK = new Set(LX_ERROR_CODES);
  var codeShaped = (code) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof code === "string" && GRAMMAR.test(code)};
  var throwableCode2 = (code) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return FRAMEWORK.has(code) || codeShaped(code) && !/^(E|BRIDGE|VIEW)_/.test(code)};
  function resourceError(error, onInternal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof error?.code === "string" && !error.code.startsWith("VIEW_")) return Object.freeze({
      name: errorName(error.code),
      code: error.code,
      message: String(error.message ?? error.code),
      ...typeof error.reason === "string" ? { reason: error.reason } : {},
      ...error.data !== void 0 ? { data: error.data } : {}
    });
    let code = error?.code, message = String(error?.uiMessage ?? error?.message ?? error);
    if (typeof code !== "string") {
      const match = message.match(/^([A-Z][A-Z0-9_]+): ([\s\S]*)$/);
      [code, message] = match ? [match[1], match[2]] : ["VIEW_ERROR", message];
    }
    onInternal?.(`${code}: ${message}`);
    return Object.freeze({ name: "LxError", code: "E_INTERNAL", message, data: Object.freeze({ code, message }) });
  }
  var sourceMap = null;
  var decoded = null;
  function configureSourceMap(map) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    sourceMap = map;
    decoded = null;
  }
  var configuredSourceMap = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sourceMap};
  var base64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  function decode() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const lines = [];
    let source3 = 0, line = 0, column = 0;
    for (const text of sourceMap.mappings.split(";")) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const segments = [];
      let generated = 0;
      for (const segment of text.split(",")) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!segment) continue;
        const values = [];
        let value = 0, shift = 0;
        for (const char of segment) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const digit = base64.indexOf(char);
          value += (digit & 31) << shift;
          if (digit & 32) shift += 5;
          else {
            values.push(value & 1 ? -(value >>> 1) : value >>> 1);
            value = 0;
            shift = 0;
          }
        }
        generated += values[0];
        if (values.length < 4) continue;
        source3 += values[1];
        line += values[2];
        column += values[3];
        segments.push([generated, source3, line, column]);
      }
      lines.push(segments);
    }
    return lines;
  }
  function authorSite(stack) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!sourceMap || typeof stack !== "string") return void 0;
    decoded ?? (decoded = decode());
    for (const match of stack.matchAll(/:(\d+):(\d+)\)?\s*$/gm)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const segments = decoded[Number(match[1]) - 1];
      if (!segments?.length) continue;
      const column = Number(match[2]) - 1;
      let best = segments[0];
      for (const segment of segments) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (segment[0] <= column) best = segment;}
      const file = sourceMap.sources[best[1]];
      if (file) return `${file}:${best[2] + 1}:${best[3] + 1 + Math.max(0, column - best[0])}`;
    }
    return void 0;
  }
  function sited(error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!(error instanceof Error) || error.uiFrames) return error;
    const site = authorSite(error.stack);
    if (!site) return error;
    error.uiFrames = [site];
    error.uiMessage = error.message;
    error.message = `${error.message}
  at ${site}`;
    return error;
  }

  // src/runtime/stream.js
  var taps = /* @__PURE__ */ new WeakMap();
  var onStreamData = (stream, fn) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return taps.get(stream)(fn)};
  function createStream(id, cancel, report2, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let done = false, failure2, finalValue, iterator = false, bytes = 0;
    const queue3 = [], reads = [];
    const listeners = /* @__PURE__ */ new Set();
    let resolve, reject;
    const result2 = new Promise((yes, no) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      resolve = yes;
      reject = no;
    });
    result2.catch(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    });
    const finish3 = (ok, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (done) return;
      done = true;
      if (ok) {
        finalValue = value;
        resolve(value);
      } else {
        failure2 = value;
        queue3.length = 0;
        bytes = 0;
        reject(value);
      }
      for (const read3 of reads.splice(0)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (ok) read3.resolve({ done: true, value });
        else read3.reject(value);
      }
      listeners.clear();
    };
    const handle2 = Object.freeze({
      id,
      result: result2,
      cancel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!done) cancel();
      },
      [Symbol.asyncIterator]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (iterator) throw Error("VIEW_STREAM: only one iterator is allowed");
        iterator = true;
        return {
          next() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (queue3.length) {
              const item = queue3.shift();
              bytes -= item.bytes;
              return Promise.resolve({ done: false, value: item.value });
            }
            if (done) return failure2 ? Promise.reject(failure2) : Promise.resolve({ done: true, value: finalValue });
            if (reads.length >= 256) return Promise.reject(error("VIEW_LIMIT", "Too many pending stream reads"));
            return new Promise((resolve2, reject2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reads.push({ resolve: resolve2, reject: reject2 })});
          },
          return() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            queue3.length = 0;
            bytes = 0;
            handle2.cancel();
            return Promise.resolve({ done: true, value: void 0 });
          }
        };
      }
    });
    taps.set(handle2, (fn) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!done) listeners.add(fn);
      return () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        listeners.delete(fn);
      };
    });
    return {
      handle: handle2,
      resolve: (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finish3(true, value)},
      reject: (cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finish3(false, cause)},
      push(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (done) return;
        if (reads.length) reads.shift().resolve({ done: false, value });
        else if (iterator) {
          const size = JSON.stringify(value).length * 2;
          if (queue3.length >= 256 || bytes + size > 1048576) {
            cancel(error("E_QUOTA", "The page read the stream too slowly: 256 items or 1 MiB were waiting", void 0, "messageBacklogFull"));
            return;
          }
          queue3.push({ value, bytes: size });
          bytes += size;
        }
        for (const fn of [...listeners]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          try {
            fn(value);
          } catch (cause) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            report2(cause);
          }
        }
      }
    };
  }

  // src/runtime/channel.js
  function createChannel(id, send, close2, report2, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let closed2 = false, failure2, iterator = false, bytes = 0, settle5;
    const queue3 = [], reads = [], listeners = /* @__PURE__ */ new Set(), offs = /* @__PURE__ */ new Set();
    const ended = new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      settle5 = resolve;
    });
    const invoke = (fn, ...values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      try {
        fn(...values);
      } catch (cause) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        report2(cause);
      }
    };
    const finish3 = (event, failed2, discard2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (closed2) return;
      closed2 = true;
      failure2 = failed2;
      if (discard2) {
        queue3.length = 0;
        bytes = 0;
      }
      for (const read3 of reads.splice(0)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (failed2) read3.reject(failed2);
        else read3.resolve({ done: true, value: void 0 });
      }
      for (const off of [...offs]) {if(__lx_load(__lx_abort,0))throw __lx_abort;off();}
      settle5(Object.freeze(event === void 0 ? {} : { error: event }));
    };
    const subscribe = (fn, options3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof fn !== "function") throw Error("VIEW_CHANNEL: invalid listener");
      const signal = options3?.signal;
      if (closed2 || signal?.aborted) return () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      };
      if (listeners.size >= 256) throw Error("VIEW_LIMIT: too many channel listeners");
      const off = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        listeners.delete(fn);
        offs.delete(off);
        signal?.removeEventListener("abort", off);
      };
      listeners.add(fn);
      offs.add(off);
      signal?.addEventListener("abort", off, { once: true });
      if (!iterator && queue3.length) {
        const buffered = queue3.splice(0);
        bytes = 0;
        for (const item of buffered) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (closed2) break;
          invoke(fn, item.value);
        }
      }
      return off;
    };
    const handle2 = Object.freeze({
      id,
      closed: ended,
      send(payload2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (closed2) throw error("BRIDGE_STREAM_CLOSED", "Channel is closed");
        send(payload2);
      },
      close(failed2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!closed2) close2(failed2);
      },
      onData(fn, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return subscribe(fn, options3);
      },
      [Symbol.asyncIterator]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (iterator) throw Error("VIEW_CHANNEL: only one iterator is allowed");
        iterator = true;
        return {
          next() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (queue3.length) {
              const item = queue3.shift();
              bytes -= item.bytes;
              return Promise.resolve({ done: false, value: item.value });
            }
            if (closed2) return failure2 ? Promise.reject(failure2) : Promise.resolve({ done: true, value: void 0 });
            if (reads.length >= 256) return Promise.reject(error("VIEW_LIMIT", "Too many pending channel reads"));
            return new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reads.push({ resolve, reject })});
          },
          return() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            handle2.close();
            return Promise.resolve({ done: true, value: void 0 });
          }
        };
      }
    });
    return {
      handle: handle2,
      /** This end closed it: the iterator ends, and `closed` carries `failed`. */
      closedHere: (failed2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finish3(failed2, void 0, true)},
      /** Logic closed it; a failure rejects the iterator after the messages already received. */
      finish: (failed2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finish3(failed2, failed2, false)},
      /** The transport failed: what is queued is dropped. */
      reject: (cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finish3(cause, cause, true)},
      push(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (closed2) return;
        if (reads.length) reads.shift().resolve({ done: false, value });
        else if (iterator || !listeners.size) {
          const size = JSON.stringify(value).length * 2;
          if (queue3.length >= 256 || bytes + size > 1048576) {
            const limit = error("E_QUOTA", "The page read the channel too slowly: 256 messages or 1 MiB were waiting", void 0, "messageBacklogFull");
            close2(limit, limit);
            return;
          }
          queue3.push({ value, bytes: size });
          bytes += size;
        }
        for (const fn of [...listeners]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (closed2) break;
          invoke(fn, value);
        }
      }
    };
  }

  // src/runtime/dropped.js
  var isolatesRefusals = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof globalThis.__lingxiaViewHost?.version === "string"};
  var release = false;
  function configureRelease(value = true) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    release = value === true;
  }
  var marksDropped = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !release};
  var logged = /* @__PURE__ */ new Set();
  var LOGGED = 256;
  function dropValue(message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!isolatesRefusals()) throw Error(message);
    if (logged.size >= LOGGED || logged.has(message)) return;
    logged.add(message);
    globalThis.console?.error(message);
  }
  function resetDropped() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    logged.clear();
  }

  // src/runtime/leave-guard.js
  function createLeaveGuards(callHost, report2, fail4) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const holders2 = /* @__PURE__ */ new Set(), backHolders = /* @__PURE__ */ new Set();
    let epoch3 = 0, sent3 = false, sentBack = false, asking = false, tail = Promise.resolve();
    const sync = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const current3 = epoch3;
      tail = tail.then(async () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (current3 !== epoch3) return;
        const want = holders2.size > 0, wantBack = backHolders.size > 0;
        if (want === sent3 && wantBack === sentBack) return;
        try {
          await callHost("navigation.setLeaveGuard", wantBack ? { enabled: want, back: true } : { enabled: want });
          if (current3 === epoch3) {
            sent3 = want;
            sentBack = wantBack;
          }
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (current3 !== epoch3) return;
          for (const holder2 of holders2) {if(__lx_load(__lx_abort,0))throw __lx_abort;holder2.fail(error);}
          report2(error);
        }
      });
    };
    const request = (reason) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const backOnly = reason === "back:root";
      if (backOnly) reason = "back";
      if (!["back", "home"].includes(reason)) throw Error("VIEW_LEAVE: invalid reason");
      if (asking) return;
      asking = true;
      const source3 = backOnly ? backHolders : holders2;
      const current3 = epoch3, pending3 = [...source3].reverse();
      (async () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        try {
          for (const holder2 of pending3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (current3 !== epoch3 || !source3.has(holder2) || !await holder2.ask(reason)) return;
          }
          if (current3 === epoch3) await callHost("navigation.leave", { reason });
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (current3 === epoch3) report2(error);
        } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (current3 === epoch3) asking = false;
        }
      })();
    };
    return {
      request,
      reset() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        epoch3++;
        for (const holder2 of holders2) {if(__lx_load(__lx_abort,0))throw __lx_abort;holder2.cancel();}
        holders2.clear();
        backHolders.clear();
        sent3 = false;
        sentBack = false;
        asking = false;
        tail = Promise.resolve();
      },
      resource(state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        let snapshot = state2.value, answer, enabled2 = false, mounted = false, warned2 = false, registeredEpoch = epoch3;
        const update = (patch) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          snapshot = { ...snapshot, ...patch };
          state2.set(snapshot);
        };
        const decide = (leave2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const resolve = answer;
          answer = void 0;
          if (!resolve) return;
          update({ leaving: null });
          resolve(leave2);
        };
        const holder2 = {
          cancel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            decide(false);
          },
          ask(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!enabled2) return Promise.resolve(false);
            update({ leaving: reason });
            return new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
              answer = resolve;
            });
          },
          fail(error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            update({ error: resourceError(error) });
          }
        };
        return {
          get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            return snapshot;
          },
          leave() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            decide(true);
          },
          stay() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            decide(false);
          },
          request(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!mounted || registeredEpoch !== epoch3) {
              if (!warned2 && marksDropped()) {
                warned2 = true;
                globalThis.__lingxiaWarn?.("VIEW_LEAVE: request() did nothing: its useConfirmLeave is no longer mounted");
              }
              return;
            }
            request(reason);
          },
          commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            mounted = true;
            if (enabled2 === next.enabled && registeredEpoch === epoch3) return;
            registeredEpoch = epoch3;
            enabled2 = next.enabled;
            if (enabled2) {
              update({ error: null });
              holders2.add(holder2);
            } else {
              decide(false);
              holders2.delete(holder2);
            }
            sync();
          },
          dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            mounted = false;
            enabled2 = false;
            decide(false);
            if (holders2.delete(holder2)) sync();
          }
        };
      },
      backHandler() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        let enabled2 = false, callback = null, registeredEpoch = epoch3;
        const holder2 = {
          cancel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
          },
          ask(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!enabled2 || reason !== "back") return Promise.resolve(true);
            const failed2 = (verb, error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return fail4(`VIEW_HANDLER: onBack ${verb}: ${error instanceof Error ? error.message : String(error)}`)};
            try {
              const result2 = callback?.();
              if (result2 && typeof result2.then === "function") Promise.resolve(result2).catch((error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return failed2("rejected", error)});
            } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
              failed2("threw", error);
            }
            return Promise.resolve(false);
          },
          fail(error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            report2(error);
          }
        };
        return {
          commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            callback = next.onBack;
            if (enabled2 === next.enabled && registeredEpoch === epoch3) return;
            registeredEpoch = epoch3;
            enabled2 = next.enabled;
            if (enabled2) {
              holders2.add(holder2);
              backHolders.add(holder2);
            } else {
              holders2.delete(holder2);
              backHolders.delete(holder2);
            }
            sync();
          },
          dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
            enabled2 = false;
            callback = null;
            backHolders.delete(holder2);
            if (holders2.delete(holder2)) sync();
          }
        };
      }
    };
  }

  // src/generated/wire.js
  var tags = { "view": 0, "canvas": 1, "text": 2, "button": 3, "webview": 4, "scroll": 5, "list": 6, "image": 7, "input": 8, "textarea": 9, "checkbox": 10, "switch": 11, "video": 12, "select": 13, "link": 14, "slider": 15, "span": 16, "page": 17, "vector": 18 };
  var field = { "width": 0, "height": 1, "gap": 2, "padding": 3, "fontSize": 4, "color": 5, "background": 6, "grow": 7, "onClick": 8, "enabled": 9, "radius": 10, "listId": 11, "listCount": 12, "listLeading": 13, "listTrailing": 14, "listRowIndex": 15, "listAnchor": 16, "onWheel": 17, "onPinch": 18, "imageSrc": 19, "imageFit": 20, "inputValue": 21, "placeholder": 22, "secure": 23, "keyboard": 24, "autoFocus": 25, "onInput": 26, "onSubmit": 27, "minWidth": 28, "minHeight": 29, "maxWidth": 30, "maxHeight": 31, "shrink": 32, "align": 33, "justify": 34, "alignSelf": 35, "fontWeight": 36, "lineHeight": 37, "fontFamily": 38, "checked": 39, "onCheckedChange": 40, "ariaLabel": 41, "sliderValue": 42, "sliderMin": 43, "sliderMax": 44, "sliderStep": 45, "onSliderChange": 46, "multiPointer": 47, "fontVariantCaps": 48, "fontStretch": 49, "textLines": 50, "onVisibleChange": 51, "onPaste": 52, "inputFilter": 53, "maxTextScale": 54, "tabIndex": 55, "stateStyles": 56, "canvasDrawing": 57, "opacity": 58, "paddingTop": 59, "paddingRight": 60, "paddingBottom": 61, "paddingLeft": 62, "wordBreak": 63, "overflowWrap": 64, "borderWidth": 65, "borderColor": 66, "borderTopWidth": 67, "borderRightWidth": 68, "borderBottomWidth": 69, "borderLeftWidth": 70, "textAlign": 71, "backgroundGradient": 72, "boxShadow": 73, "widthPercent": 74, "heightPercent": 75, "minWidthPercent": 76, "minHeightPercent": 77, "maxWidthPercent": 78, "maxHeightPercent": 79, "vectorSource": 80, "textDecorationLine": 81, "heightAuto": 82, "submitOnEnter": 83, "fontStyle": 84, "pointerEvents": 85, "inert": 86, "flexWrap": 87, "letterSpacing": 88, "radiusTopLeft": 89, "radiusTopRight": 90, "radiusBottomRight": 91, "radiusBottomLeft": 92, "pointerHold": 93, "backdropBlur": 94, "backdropSaturation": 95, "placeholderColor": 96, "flexBasis": 97, "scrollAxis": 98, "animation": 99, "listItemKeys": 100, "flexDirection": 101, "display": 102, "imageAlt": 103, "imageRetryKey": 104, "onImageLoad": 105, "onImageError": 106, "marginTop": 107, "marginRight": 108, "marginBottom": 109, "marginLeft": 110, "position": 111, "insetTop": 112, "insetRight": 113, "insetBottom": 114, "insetLeft": 115, "zIndex": 116, "overflow": 117, "rowGap": 118, "columnGap": 119, "textTransform": 120, "whiteSpace": 121, "textOverflow": 122, "widthKeyword": 123, "heightKeyword": 124, "borderStyle": 125, "transform": 126, "fontVariantNumeric": 127, "overscroll": 128, "aspectRatio": 129, "maxWidthCh": 130, "gridTemplateColumns": 131, "gridTemplateRows": 132, "gridAutoColumns": 133, "gridAutoRows": 134, "gridAutoFlow": 135, "gridColumn": 136, "gridRow": 137, "justifyItems": 138, "justifySelf": 139, "alignContent": 140, "order": 141, "direction": 142, "marginInlineStart": 143, "marginInlineEnd": 144, "paddingInlineStart": 145, "paddingInlineEnd": 146, "insetInlineStart": 147, "insetInlineEnd": 148, "borderInlineStartWidth": 149, "borderInlineEndWidth": 150, "radiusStartStart": 151, "radiusStartEnd": 152, "radiusEndStart": 153, "radiusEndEnd": 154, "role": 155, "headingLevel": 156, "ariaHidden": 157, "ariaLive": 158, "maxLength": 159, "autoComplete": 160, "enterKeyHint": 161, "autoCapitalize": 162, "spellCheck": 163, "inputMin": 164, "inputMax": 165, "inputStep": 166, "transition": 167, "userSelect": 168, "focusRequest": 169, "ariaPressed": 170, "ariaSelected": 171, "ariaExpanded": 172, "ariaBusy": 173, "selectOptions": 174, "onSelect": 175, "rows": 176, "maxRows": 177, "imagePlaceholder": 178, "imagePosition": 179, "childSlot": 180, "dataAttributes": 181, "backgroundClip": 182, "maskImage": 183, "filterBlur": 184, "anchorTo": 185, "scrollSnap": 186, "snapAlign": 187, "topLayer": 188, "anchorArea": 189, "anchorName": 190, "drag": 191, "onDragEvent": 192, "dragScrim": 193, "elementId": 194, "ariaActions": 195, "snapStop": 196, "snapIndex": 197, "onSnapChange": 198, "videoSrc": 199, "videoPlayer": 200, "videoPoster": 201, "videoPaused": 202, "videoMuted": 203, "videoLoop": 204, "onVideoEvent": 205, "videoSources": 206, "ariaValueNow": 207, "ariaValueMin": 208, "ariaValueMax": 209, "ariaValueText": 210, "ariaInvalid": 211, "ariaRequired": 212, "ariaDescribedBy": 213, "ariaChecked": 214, "trackStyle": 215, "rangeStyle": 216, "secondaryStyle": 217, "thumbStyle": 218, "sliderSecondary": 219, "interestFor": 220, "onPointerEnter": 221, "onPointerLeave": 222, "ring": 223, "hint": 224, "onSliderPress": 225, "closeAfterMs": 226, "touchTarget": 227, "minWidthCh": 228, "widthCh": 229, "displayValue": 230, "sizeText": 231, "alignSafe": 232, "onLayout": 233, "onPointer": 234, "pointerAxis": 235, "onFocus": 236, "onBlur": 237, "readOnly": 238, "keyMap": 239, "onKeyDown": 240, "ariaActiveDescendant": 241, "mixed": 242, "onContextMenu": 243, "onPage": 244, "textDecorationStyle": 245, "textDecorationColor": 246, "sliderOther": 247, "sliderThumb": 248, "webSrc": 249, "webSession": 250, "onWebEvent": 251, "webHandlesDrags": 252, "scrollEdgeAction": 253, "ariaControls": 254, "ariaAutocomplete": 255, "scaleRefs": 256, "minWidthKeyword": 257, "minHeightKeyword": 258, "maxWidthKeyword": 259, "maxHeightKeyword": 260, "defaultValue": 261, "modal": 262, "bleed": 263, "pageTitle": 264, "pickerRequest": 265, "ariaLevel": 266, "ariaCurrent": 267, "keepFocus": 268, "selectionRequest": 269, "onSelectionChange": 270, "ariaSort": 271, "ariaDisabled": 272, "interestDelay": 273, "noAutoFocus": 274, "repeat": 275, "vertical": 276, "trackStart": 277, "disabledDays": 278, "spotlight": 279, "onReorder": 280, "reorderHandle": 281, "onDrop": 282, "onDropOver": 283, "menuTrigger": 284, "listPinnedSpacer": 285, "reorderFixed": 286, "shorthand": 287, "cursor": 288, "cursorActive": 289, "link": 290 };
  var state = { "focus": 0, "focusVisible": 1, "pressed": 2, "hover": 3, "starting": 4, "exit": 5, "focusWithin": 6, "groupPressed": 7, "checked": 8, "hasChecked": 9, "sideTop": 10, "sideBottom": 11, "sideStart": 12, "sideEnd": 13 };
  var fieldOptions = { "keyboard": ["text", "number", "email", "phone", "search", "date", "time", "decimal"], "align": ["start", "center", "end", "stretch", "baseline"], "justify": ["start", "center", "end", "between", "around", "evenly"], "alignSelf": ["start", "center", "end", "stretch", "baseline"], "fontVariantCaps": ["normal", "small-caps", "all-small-caps"], "inputFilter": ["number"], "wordBreak": ["normal", "break-all", "keep-all"], "overflowWrap": ["normal", "break-word", "anywhere"], "textAlign": ["start", "end", "left", "center", "right", "justify"], "textDecorationLine": ["none", "line-through", "underline"], "pointerEvents": ["auto", "none"], "flexWrap": ["nowrap", "wrap", "wrap-reverse"], "scrollAxis": ["horizontal", "vertical"], "flexDirection": ["row", "column", "row-reverse", "column-reverse"], "display": ["flex", "grid", "none", "block", "inline-flex", "inline-block", "contents"], "position": ["relative", "absolute", "fixed", "sticky"], "overflow": ["visible", "hidden"], "textTransform": ["none", "uppercase", "lowercase", "capitalize"], "whiteSpace": ["normal", "nowrap", "pre", "pre-wrap", "pre-line"], "textOverflow": ["clip", "ellipsis"], "widthKeyword": ["fit-content", "max-content", "min-content"], "heightKeyword": ["fit-content", "max-content", "min-content"], "borderStyle": ["solid", "dashed", "dotted"], "overscroll": ["auto", "contain", "none"], "gridAutoFlow": ["row", "column", "row-dense", "column-dense"], "justifyItems": ["start", "center", "end", "stretch", "baseline"], "justifySelf": ["start", "center", "end", "stretch", "baseline"], "alignContent": ["start", "center", "end", "between", "around", "evenly", "stretch"], "direction": ["ltr", "rtl", "auto"], "role": ["heading", "list", "listitem", "dialog", "alert", "status", "grid", "gridcell", "columnheader", "rowheader", "listbox", "option", "menu", "menuitem", "progressbar", "alertdialog", "group", "tooltip", "tablist", "tab", "tabpanel", "radiogroup", "radio", "toolbar", "tree", "treeitem", "row", "menuitemcheckbox", "menuitemradio", "img", "combobox", "spinbutton"], "ariaLive": ["off", "polite", "assertive"], "autoComplete": ["off", "on", "username", "current-password", "new-password", "one-time-code", "email", "tel", "name", "given-name", "family-name", "street-address", "postal-code", "country", "cc-number", "cc-exp", "cc-csc", "bday"], "enterKeyHint": ["enter", "done", "go", "next", "previous", "search", "send"], "autoCapitalize": ["none", "sentences", "words", "characters"], "userSelect": ["none", "text", "all"], "backgroundClip": ["border-box", "text"], "scrollSnap": ["none", "x", "y"], "snapAlign": ["none", "start", "center", "end"], "anchorArea": ["bottom span-inline-end", "bottom span-inline-start", "bottom", "top span-inline-end", "top span-inline-start", "top", "inline-end span-block-end", "inline-end span-block-start", "inline-end", "inline-start span-block-end", "inline-start span-block-start", "inline-start"], "snapStop": ["normal", "always"], "touchTarget": ["auto", "none"], "pointerAxis": ["x", "y", "both", "none"], "textDecorationStyle": ["solid", "dashed", "dotted"], "sliderThumb": ["lower", "upper"], "ariaAutocomplete": ["none", "list"], "minWidthKeyword": ["fit-content", "max-content", "min-content"], "minHeightKeyword": ["fit-content", "max-content", "min-content"], "maxWidthKeyword": ["fit-content", "max-content", "min-content"], "maxHeightKeyword": ["fit-content", "max-content", "min-content"], "bleed": ["all", "top", "bottom", "horizontal"], "ariaCurrent": ["page", "step", "location", "date", "true"], "ariaSort": ["ascending", "descending"], "cursor": ["auto", "default", "pointer", "text", "grab", "grabbing", "crosshair", "col-resize", "row-resize"], "cursorActive": ["auto", "default", "pointer", "text", "grab", "grabbing", "crosshair", "col-resize", "row-resize"] };

  // src/generated/contract.js
  var elements = { "view": { "wire": "view", "children": "any", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "flexDirection", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "gridTemplateColumns", "gridTemplateRows", "gridAutoColumns", "gridAutoRows", "gridAutoFlow", "justifyItems"], "props": { "inert": false, "aria-valuenow": false, "aria-valuemin": false, "aria-valuemax": false, "aria-valuetext": false, "bleed": false, "onPageTurn": false, "onContextMenu": false, "onPointer": false, "pointerAxis": false, "multiPointer": false, "pointerHold": false, "onPinch": false, "onWheel": false, "onLayout": false, "aria-label": false, "drag": false, "dragSnapPoints": false, "snapBind": false, "snapIndex": false, "onSnapIndexChange": false, "onDragStart": false, "onDragEnd": false, "aria-actions": false, "onPointerEnter": false, "onPointerLeave": false, "aria-level": false, "onAdjust": false, "aria-current": false, "interestFor": false, "onReorder": false, "reorderHandle": false, "reorderFixed": false, "onDrop": false, "onDropOver": false } }, "popover": { "wire": "view", "children": "any", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "flexDirection", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "gridTemplateColumns", "gridTemplateRows", "gridAutoColumns", "gridAutoRows", "gridAutoFlow", "justifyItems"], "props": { "mode": false, "open": false, "onOpenChange": false, "closeAfterMs": false, "openDelayMs": false, "closeDelayMs": false, "autoFocus": false, "anchor": false, "spotlight": false, "onCloseRequest": false, "closedBy": false, "aria-modal": false, "aria-label": false, "onLayout": false, "onContextMenu": false, "onPointer": false, "pointerAxis": false, "multiPointer": false, "pointerHold": false, "onPointerEnter": false, "onPointerLeave": false, "onAdjust": false, "drag": false, "dragSnapPoints": false, "snapBind": false, "snapIndex": false, "onSnapIndexChange": false, "onDragStart": false, "onDragEnd": false }, "open": "optional" }, "page": { "wire": "page", "children": "any", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "flexDirection", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "gridTemplateColumns", "gridTemplateRows", "gridAutoColumns", "gridAutoRows", "gridAutoFlow", "justifyItems"], "props": { "title": false, "aria-label": false } }, "text": { "wire": "text", "children": "runs", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "backgroundClip", "lineClamp", "textOverflow"], "props": { "aria-level": false, "onContextMenu": false, "onLayout": false, "aria-label": false, "aria-sort": false, "aria-current": false, "interestFor": false } }, "button": { "wire": "button", "children": "content", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "flexDirection", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "gridTemplateColumns", "gridTemplateRows", "gridAutoColumns", "gridAutoRows", "gridAutoFlow", "justifyItems"], "props": { "to": false, "aria-level": false, "aria-controls": false, "aria-valuetext": false, "aria-checked": false, "readOnly": false, "onContextMenu": false, "onLayout": false, "onPointer": false, "pointerAxis": false, "multiPointer": false, "pointerHold": false, "onClick": false, "onFocus": false, "onBlur": false, "disabled": false, "aria-label": false, "popoverTarget": false, "interestFor": false, "aria-current": false, "aria-sort": false, "aria-disabled": false, "keepOpen": false, "drag": false, "dragSnapPoints": false, "snapBind": false, "snapIndex": false, "onSnapIndexChange": false, "onDragStart": false, "onDragEnd": false, "aria-actions": false, "onPointerEnter": false, "onPointerLeave": false, "onAdjust": false, "keepFocus": false, "repeat": false } }, "scroll": { "wire": "scroll", "children": "any", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "overflowX", "overflowY", "overscrollBehavior", "scrollSnapStop", "scrollSnapType"], "props": { "bleed": false, "onLayout": false, "scrollEdgeAction": false, "onVisibleChange": false, "snapBind": false, "snapIndex": false, "onSnapIndexChange": false, "onReorder": false } }, "list": { "wire": "list", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "overscrollBehavior", "scrollSnapStop", "scrollSnapType"], "props": { "bleed": false, "count": true, "row": true, "height": false, "anchor": false, "ref": false, "itemKeys": false, "scrollEdgeAction": false, "onVisibleChange": false, "aria-label": false, "onReorder": false }, "component": "List" }, "image": { "wire": "image", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "objectFit", "objectPosition"], "props": { "onLayout": false, "bleed": false, "src": true, "placeholder": false, "alt": false, "retryKey": false, "onLoad": false, "onError": false } }, "input": { "wire": "input", "children": "runs", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "placeholderColor", "textOverflow"], "props": { "ref": false, "onLayout": false, "aria-valuenow": false, "aria-valuemin": false, "aria-valuemax": false, "aria-valuetext": false, "aria-activedescendant": false, "aria-controls": false, "aria-autocomplete": false, "keys": false, "readOnly": false, "onFocus": false, "onBlur": false, "onSelectionChange": false, "onPaste": false, "aria-label": false, "placeholder": false, "type": false, "inputMode": false, "autoFocus": false, "disabled": false, "onSubmit": false, "maxLength": false, "autoComplete": false, "enterKeyHint": false, "autoCapitalize": false, "spellCheck": false, "min": false, "max": false, "step": false, "disabledDays": false }, "binding": { "type": "string", "event": "onChange" } }, "textarea": { "wire": "textarea", "children": "runs", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "placeholderColor"], "props": { "ref": false, "onLayout": false, "aria-activedescendant": false, "aria-controls": false, "keys": false, "readOnly": false, "onFocus": false, "onBlur": false, "onSelectionChange": false, "onPaste": false, "rows": false, "maxRows": false, "aria-label": false, "placeholder": false, "inputMode": false, "autoFocus": false, "disabled": false, "onSubmit": false, "maxLength": false, "autoComplete": false, "enterKeyHint": false, "autoCapitalize": false, "spellCheck": false }, "binding": { "type": "string", "event": "onChange" } }, "checkbox": { "wire": "checkbox", "children": "content", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap"], "props": { "onLayout": false, "indeterminate": false, "aria-label": false, "disabled": false, "readOnly": false }, "binding": { "type": "boolean", "event": "onChange" } }, "switch": { "wire": "switch", "children": "content", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "trackPart", "rangePart", "secondaryPart", "thumbPart"], "props": { "onLayout": false, "aria-label": false, "disabled": false, "readOnly": false, "trackPlacement": false }, "binding": { "type": "boolean", "event": "onChange" } }, "slider": { "wire": "slider", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "trackPart", "rangePart", "secondaryPart", "thumbPart"], "props": { "onLayout": false, "min": false, "max": false, "step": false, "bufferedValue": false, "aria-label": true, "aria-valuetext": false, "disabled": false, "onPressChange": false, "orientation": false }, "binding": { "type": "number", "event": "onChange", "end": "onChangeEnd", "pair": { "values": "values", "labels": "thumbLabels" } } }, "dialog": { "wire": "view", "children": "any", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "flexWrap", "alignItems", "justifyContent", "alignContent", "flexDirection", "gap", "rowGap", "columnGap", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "gridTemplateColumns", "gridTemplateRows", "gridAutoColumns", "gridAutoRows", "gridAutoFlow", "justifyItems"], "props": { "onLayout": false, "aria-modal": false, "open": false, "onOpenChange": false, "onCloseRequest": false, "closedBy": false, "aria-label": true, "drag": false, "dragSnapPoints": false, "snapBind": false, "snapIndex": false, "onSnapIndexChange": false, "onDragStart": false, "onDragEnd": false }, "open": "required" }, "vector": { "wire": "vector", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "objectFit"], "props": { "bleed": false, "onPointer": false, "pointerAxis": false, "multiPointer": false, "pointerHold": false, "onPinch": false, "onWheel": false, "onLayout": false, "paths": true, "gradients": false, "viewBox": false, "onAdjust": false } }, "span": { "wire": "span", "children": "runs", "style": ["color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "letterSpacing", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "fontVariantNumeric", "backgroundColor"], "props": { "shorthand": false } }, "link": { "wire": "link", "children": "runs", "style": ["color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "letterSpacing", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "fontVariantNumeric", "backgroundColor"], "props": { "onContextMenu": false, "onClick": false, "onFocus": false, "onBlur": false, "to": false, "aria-label": false, "disabled": false, "popoverTarget": false, "interestFor": false, "aria-current": false, "aria-disabled": false } }, "select": { "wire": "select", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap", "backgroundClip", "lineClamp", "textOverflow", "placeholderColor"], "props": { "onLayout": false, "options": true, "placeholder": false, "aria-label": false, "disabled": false, "onFocus": false, "onBlur": false }, "binding": { "type": "string", "event": "onChange" } }, "video": { "wire": "video", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "objectFit", "objectPosition"], "props": { "onLayout": false, "bleed": false, "src": false, "sources": false, "player": false, "poster": false, "autoPlay": false, "muted": false, "loop": false, "aria-label": false, "onLoadedMetadata": false, "onPlay": false, "onPlaying": false, "onPause": false, "onWaiting": false, "onSeeked": false, "onTimeUpdate": false, "onEnded": false, "onError": false, "onRateChange": false, "onVolumeChange": false, "onQualityChange": false, "onFullscreenChange": false } }, "webview": { "wire": "webview", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign"], "props": { "onLayout": false, "bleed": false, "src": false, "webView": false, "aria-label": true, "handlesDrags": false, "onFullscreenChange": false, "onLoad": false, "onMessage": false, "onBlocked": false, "onError": false } }, "canvas": { "wire": "canvas", "children": "none", "style": ["width", "height", "minWidth", "minHeight", "maxWidth", "aspectRatio", "maxHeight", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "marginInline", "marginBlock", "position", "inset", "top", "right", "bottom", "left", "insetInlineStart", "insetInlineEnd", "insetInline", "insetBlock", "zIndex", "positionArea", "cursor", "pointerEvents", "flexGrow", "flexShrink", "flexBasis", "alignSelf", "gridColumn", "gridColumnStart", "gridColumnEnd", "gridRow", "gridRowStart", "gridRowEnd", "justifySelf", "order", "opacity", "overflow", "backgroundColor", "backgroundImage", "borderRadius", "borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius", "borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius", "borderWidth", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderInlineStartWidth", "borderInlineEndWidth", "borderStyle", "borderColor", "boxShadow", "ring", "backdropFilter", "translate", "rotate", "scale", "transformOrigin", "animation", "transition", "maskImage", "filter", "display", "touchTarget", "scrollSnapAlign", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "paddingInline", "paddingBlock", "color"], "props": { "bleed": false, "onPointer": false, "pointerAxis": false, "multiPointer": false, "pointerHold": false, "onPinch": false, "onWheel": false, "onLayout": false, "paint": false, "paintFrame": false, "frameRate": false, "context": false, "onContext": false, "onResize": false, "maxScale": false, "ref": false, "aria-label": true } } };
  var kindOf = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.hasOwn(elements, name2) ? elements[name2] : void 0};
  var style = { "width": { "lower": "dimension", "wire": "width" }, "height": { "lower": "dimension", "wire": "height" }, "minWidth": { "lower": "dimension", "wire": "minWidth" }, "minHeight": { "lower": "dimension", "wire": "minHeight" }, "maxWidth": { "lower": "dimension", "wire": "maxWidth" }, "aspectRatio": { "lower": "aspect-ratio", "wire": "aspectRatio" }, "maxHeight": { "lower": "dimension", "wire": "maxHeight" }, "margin": { "lower": "margin", "wire": ["marginTop", "marginRight", "marginBottom", "marginLeft"] }, "marginTop": { "lower": "margin", "wire": "marginTop" }, "marginRight": { "lower": "margin", "wire": "marginRight" }, "marginBottom": { "lower": "margin", "wire": "marginBottom" }, "marginLeft": { "lower": "margin", "wire": "marginLeft" }, "marginInlineStart": { "lower": "margin", "wire": "marginInlineStart" }, "marginInlineEnd": { "lower": "margin", "wire": "marginInlineEnd" }, "marginInline": { "lower": "margin", "wire": ["marginInlineStart", "marginInlineEnd"] }, "marginBlock": { "lower": "margin", "wire": ["marginTop", "marginBottom"] }, "position": { "lower": "option", "wire": "position" }, "inset": { "lower": "inset", "wire": ["insetTop", "insetRight", "insetBottom", "insetLeft"] }, "top": { "lower": "inset", "wire": "insetTop" }, "right": { "lower": "inset", "wire": "insetRight" }, "bottom": { "lower": "inset", "wire": "insetBottom" }, "left": { "lower": "inset", "wire": "insetLeft" }, "insetInlineStart": { "lower": "inset", "wire": "insetInlineStart" }, "insetInlineEnd": { "lower": "inset", "wire": "insetInlineEnd" }, "insetInline": { "lower": "inset", "wire": ["insetInlineStart", "insetInlineEnd"] }, "insetBlock": { "lower": "inset", "wire": ["insetTop", "insetBottom"] }, "zIndex": { "lower": "z-index", "wire": "zIndex" }, "positionArea": { "lower": "option", "wire": "anchorArea" }, "cursor": { "lower": "option", "wire": "cursor" }, "pointerEvents": { "lower": "option", "wire": "pointerEvents" }, "flexGrow": { "lower": "number", "wire": "grow" }, "flexShrink": { "lower": "number", "wire": "shrink" }, "flexBasis": { "lower": "basis", "wire": "flexBasis" }, "alignSelf": { "lower": "alignment", "wire": "alignSelf" }, "gridColumn": { "lower": "grid-line", "wire": "gridColumn" }, "gridColumnStart": { "lower": "grid-line", "wire": "gridColumn" }, "gridColumnEnd": { "lower": "grid-line", "wire": "gridColumn" }, "gridRow": { "lower": "grid-line", "wire": "gridRow" }, "gridRowStart": { "lower": "grid-line", "wire": "gridRow" }, "gridRowEnd": { "lower": "grid-line", "wire": "gridRow" }, "justifySelf": { "lower": "alignment", "wire": "justifySelf" }, "order": { "lower": "order", "wire": "order" }, "opacity": { "lower": "opacity", "wire": "opacity", "paint": true }, "overflow": { "lower": "option", "wire": "overflow" }, "backgroundColor": { "lower": "color", "wire": "background", "paint": true }, "backgroundImage": { "lower": "gradient", "wire": "backgroundGradient", "paint": true }, "borderRadius": { "lower": "length", "wire": ["radius", "radiusTopLeft", "radiusTopRight", "radiusBottomRight", "radiusBottomLeft"] }, "borderTopLeftRadius": { "lower": "length", "wire": "radiusTopLeft" }, "borderTopRightRadius": { "lower": "length", "wire": "radiusTopRight" }, "borderBottomRightRadius": { "lower": "length", "wire": "radiusBottomRight" }, "borderBottomLeftRadius": { "lower": "length", "wire": "radiusBottomLeft" }, "borderStartStartRadius": { "lower": "length", "wire": "radiusStartStart" }, "borderStartEndRadius": { "lower": "length", "wire": "radiusStartEnd" }, "borderEndStartRadius": { "lower": "length", "wire": "radiusEndStart" }, "borderEndEndRadius": { "lower": "length", "wire": "radiusEndEnd" }, "borderWidth": { "lower": "length", "wire": ["borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth"] }, "borderTopWidth": { "lower": "length", "wire": "borderTopWidth" }, "borderRightWidth": { "lower": "length", "wire": "borderRightWidth" }, "borderBottomWidth": { "lower": "length", "wire": "borderBottomWidth" }, "borderLeftWidth": { "lower": "length", "wire": "borderLeftWidth" }, "borderInlineStartWidth": { "lower": "length", "wire": "borderInlineStartWidth" }, "borderInlineEndWidth": { "lower": "length", "wire": "borderInlineEndWidth" }, "borderStyle": { "lower": "option", "wire": "borderStyle" }, "borderColor": { "lower": "color", "wire": "borderColor", "paint": true }, "boxShadow": { "lower": "shadow", "wire": "boxShadow", "paint": true }, "ring": { "lower": "ring", "wire": "ring", "paint": true }, "backdropFilter": { "lower": "backdrop", "wire": ["backdropBlur", "backdropSaturation"] }, "translate": { "lower": "transform", "wire": "transform", "paint": true }, "rotate": { "lower": "transform", "wire": "transform", "paint": true }, "scale": { "lower": "transform", "wire": "transform", "paint": true }, "transformOrigin": { "lower": "transform", "wire": "transform", "paint": true }, "animation": { "lower": "animation", "wire": "animation", "internal": true }, "transition": { "lower": "transition", "wire": "transition", "internal": true }, "maskImage": { "lower": "mask", "wire": "maskImage", "internal": true }, "filter": { "lower": "filter", "wire": "filterBlur" }, "padding": { "lower": "length", "wire": ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"] }, "paddingTop": { "lower": "length", "wire": "paddingTop" }, "paddingRight": { "lower": "length", "wire": "paddingRight" }, "paddingBottom": { "lower": "length", "wire": "paddingBottom" }, "paddingLeft": { "lower": "length", "wire": "paddingLeft" }, "paddingInlineStart": { "lower": "length", "wire": "paddingInlineStart" }, "paddingInlineEnd": { "lower": "length", "wire": "paddingInlineEnd" }, "paddingInline": { "lower": "length", "wire": ["paddingInlineStart", "paddingInlineEnd"] }, "paddingBlock": { "lower": "length", "wire": ["paddingTop", "paddingBottom"] }, "display": { "lower": "option", "wire": "display" }, "touchTarget": { "lower": "option", "wire": "touchTarget" }, "flexDirection": { "lower": "option", "wire": "flexDirection" }, "alignItems": { "lower": "alignment", "wire": "align" }, "justifyContent": { "lower": "justification", "wire": "justify" }, "alignContent": { "lower": "align-content", "wire": "alignContent" }, "flexWrap": { "lower": "option", "wire": "flexWrap" }, "gap": { "lower": "length", "wire": "gap" }, "rowGap": { "lower": "length", "wire": "rowGap" }, "columnGap": { "lower": "length", "wire": "columnGap" }, "gridTemplateColumns": { "lower": "grid-template", "wire": "gridTemplateColumns" }, "gridTemplateRows": { "lower": "grid-template", "wire": "gridTemplateRows" }, "gridAutoColumns": { "lower": "grid-auto", "wire": "gridAutoColumns" }, "gridAutoRows": { "lower": "grid-auto", "wire": "gridAutoRows" }, "gridAutoFlow": { "lower": "grid-flow", "wire": "gridAutoFlow" }, "justifyItems": { "lower": "alignment", "wire": "justifyItems" }, "color": { "lower": "color", "wire": "color", "paint": true }, "font": { "lower": "font", "wire": ["fontStyle", "fontVariantCaps", "fontWeight", "fontStretch", "fontSize", "lineHeight", "fontFamily"] }, "fontSize": { "lower": "font-size", "wire": "fontSize" }, "maxTextScale": { "lower": "text-scale-max", "wire": "maxTextScale" }, "fontWeight": { "lower": "font-weight", "wire": "fontWeight" }, "fontFamily": { "lower": "family", "wire": "fontFamily" }, "fontStyle": { "lower": "font-style", "wire": "fontStyle" }, "fontStretch": { "lower": "font-stretch", "wire": "fontStretch" }, "fontVariantCaps": { "lower": "font-variant-caps", "wire": "fontVariantCaps" }, "lineHeight": { "lower": "line-height", "wire": "lineHeight" }, "letterSpacing": { "lower": "letter-spacing", "wire": "letterSpacing" }, "fontVariantNumeric": { "lower": "font-variant-numeric", "wire": "fontVariantNumeric" }, "userSelect": { "lower": "option", "wire": "userSelect" }, "textAlign": { "lower": "option", "wire": "textAlign" }, "textDecorationLine": { "lower": "option", "wire": "textDecorationLine" }, "textDecorationStyle": { "lower": "option", "wire": "textDecorationStyle" }, "textDecorationColor": { "lower": "color", "wire": "textDecorationColor" }, "textTransform": { "lower": "option", "wire": "textTransform" }, "backgroundClip": { "lower": "option", "wire": "backgroundClip" }, "whiteSpace": { "lower": "option", "wire": "whiteSpace" }, "wordBreak": { "lower": "option", "wire": "wordBreak" }, "overflowWrap": { "lower": "option", "wire": "overflowWrap" }, "lineClamp": { "lower": "line-clamp", "wire": "textLines" }, "textOverflow": { "lower": "option", "wire": "textOverflow" }, "overflowX": { "lower": "scroll-axis", "wire": "scrollAxis" }, "overflowY": { "lower": "scroll-axis", "wire": "scrollAxis" }, "overscrollBehavior": { "lower": "option", "wire": "overscroll" }, "scrollSnapStop": { "lower": "option", "wire": "snapStop" }, "scrollSnapType": { "lower": "snap-type", "wire": "scrollSnap" }, "scrollSnapAlign": { "lower": "option", "wire": "snapAlign" }, "placeholderColor": { "lower": "color", "wire": "placeholderColor", "paint": true }, "trackPart": { "lower": "part", "wire": "trackStyle", "paint": true, "internal": true }, "rangePart": { "lower": "part", "wire": "rangeStyle", "paint": true, "internal": true }, "secondaryPart": { "lower": "part", "wire": "secondaryStyle", "paint": true, "internal": true }, "thumbPart": { "lower": "part", "wire": "thumbStyle", "paint": true, "internal": true }, "objectFit": { "lower": "fit", "wire": "imageFit" }, "objectPosition": { "lower": "object-position", "wire": "imagePosition" } };
  var contentsStyle = ["display", "color", "font", "fontSize", "maxTextScale", "fontWeight", "fontFamily", "fontStyle", "fontStretch", "fontVariantCaps", "lineHeight", "letterSpacing", "fontVariantNumeric", "userSelect", "textAlign", "textDecorationLine", "textDecorationStyle", "textDecorationColor", "textTransform", "whiteSpace", "wordBreak", "overflowWrap"];
  var limits = { "nodes": 4096, "depth": 128, "selectOptions": 64, "animationBytes": 262144, "itemKeyBytes": 262144, "imageBytes": 8388608, "sourceBytes": 8192, "visibleImageBytes": 67108864, "decodedImageBytes": 100663296, "transitionMs": 1e4, "evalBudgetMs": 100, "evalBudgetDebugMultiplier": 8, "evalWarmupMultiplier": 2, "evalLimitMs": 3e3, "editorTextBytes": 65536, "inputRequestBytes": 524288, "pasteHtmlBytes": 2097152, "pasteRequestBytes": 6291456, "transferFiles": 64, "inputBatchEdits": 64, "clipboardItems": 128, "wireValues": 1e5, "textBytes": 65536, "identifierBytes": 256, "listRows": 1e5, "gridTracks": 64, "vectorSourceBytes": 262144, "vectorPathBytes": 131072, "vectorPathSegments": 8192, "vectorPathWork": 65536, "vectorWork": 131072, "canvasOps": 65536, "canvasValues": 262144, "canvasMarks": 65536, "canvasStyleBytes": 4096, "canvasWork": 524288, "canvasSegments": 4194304, "canvasTextBytes": 65536, "canvasPixelBytes": 16777216, "shadowMaskBytes": 16777216, "compositeFrames": 6, "leaseFrames": 6, "compositeBytes": 268435456, "outlineGlyphs": 4096, "ghosts": 64, "layoutMotions": 256, "dataAttributeBytes": 65536, "blurLayers": 8, "topLayer": 16, "dragSnapPoints": 8, "webMessageBytes": 65536, "webMessageQueue": 64, "styleNumber": 16384, "lineHeightMultiplier": 4, "timerMs": 6e5, "everyMs": 100, "timers": 64, "timerRuns": 1e3 };
  var admission = { "tags": { "view": { "children": "any", "content": true }, "canvas": { "children": "none", "content": true, "requires": ["ariaLabel"] }, "text": { "children": "runs", "content": true }, "button": { "children": "content" }, "webview": { "children": "none", "content": true, "requires": ["webSrc", "webSession", "ariaLabel"] }, "scroll": { "children": "any" }, "list": { "children": "rows", "requires": ["listId", "listCount", "listLeading", "listTrailing"] }, "image": { "children": "none", "content": true, "requires": ["imageSrc"] }, "input": { "children": "runs" }, "textarea": { "children": "runs" }, "checkbox": { "children": "content" }, "switch": { "children": "content" }, "video": { "children": "none", "content": true }, "select": { "children": "text" }, "link": { "children": "text", "parent": "text" }, "slider": { "children": "none" }, "span": { "children": "text", "content": true, "parent": ["text", "textarea", "input"] }, "page": { "children": "any", "root": true }, "vector": { "children": "none", "content": true } }, "fields": { "onClick": ["button", "link"], "enabled": ["button", "input", "textarea", "checkbox", "switch", "slider", "select", "link"], "listId": ["list"], "listCount": ["list"], "listLeading": ["list"], "listTrailing": ["list"], "listRowIndex": ["view"], "listAnchor": ["list"], "onWheel": ["view", "vector", "canvas"], "onPinch": ["view", "vector", "canvas"], "imageSrc": ["image"], "imageFit": ["image", "video"], "inputValue": ["input", "textarea", "select"], "placeholder": ["input", "textarea", "select"], "secure": ["input", "textarea"], "keyboard": ["input", "textarea"], "autoFocus": ["input", "textarea"], "onInput": ["input", "textarea"], "onSubmit": ["input", "textarea"], "checked": ["checkbox", "switch"], "onCheckedChange": ["checkbox", "switch"], "ariaLabel": ["button", "input", "textarea", "checkbox", "switch", "slider", "link", "view", "page", "text", "select", "video", "webview", "list", "canvas"], "sliderValue": ["slider"], "sliderMin": ["slider"], "sliderMax": ["slider"], "sliderStep": ["slider"], "onSliderChange": ["slider"], "multiPointer": ["view", "button", "vector", "canvas"], "textLines": ["text"], "onVisibleChange": ["scroll", "list"], "onPaste": ["input", "textarea"], "inputFilter": ["input", "textarea"], "canvasDrawing": ["canvas"], "vectorSource": ["vector"], "submitOnEnter": ["textarea"], "inert": ["view"], "pointerHold": ["view", "button", "vector", "canvas"], "scrollAxis": ["scroll"], "listItemKeys": ["list"], "flexDirection": ["view", "page", "button"], "imageAlt": ["image"], "imageRetryKey": ["image"], "onImageLoad": ["image"], "onImageError": ["image"], "overscroll": ["scroll", "list"], "maxLength": ["input", "textarea"], "autoComplete": ["input", "textarea"], "enterKeyHint": ["input", "textarea"], "autoCapitalize": ["input", "textarea"], "spellCheck": ["input", "textarea"], "inputMin": ["input"], "inputMax": ["input"], "inputStep": ["input"], "selectOptions": ["select"], "onSelect": ["select"], "rows": ["textarea"], "maxRows": ["textarea"], "imagePlaceholder": ["image"], "imagePosition": ["image", "video"], "anchorTo": ["view"], "scrollSnap": ["scroll", "list"], "topLayer": ["view"], "anchorArea": ["view"], "drag": ["view", "button"], "onDragEvent": ["view", "button"], "dragScrim": ["button"], "elementId": ["view", "text", "button", "scroll", "list", "image", "input", "textarea", "checkbox", "switch", "slider", "vector", "page", "select", "video", "webview", "canvas"], "ariaActions": ["view", "button"], "snapStop": ["scroll", "list"], "snapIndex": ["scroll"], "onSnapChange": ["scroll"], "videoSrc": ["video"], "videoPlayer": ["video"], "videoPoster": ["video"], "videoPaused": ["video"], "videoMuted": ["video"], "videoLoop": ["video"], "onVideoEvent": ["video"], "videoSources": ["video"], "ariaDescribedBy": ["view", "text", "button", "link", "scroll", "list", "image", "input", "textarea", "checkbox", "switch", "slider", "vector", "page", "select", "video", "webview", "canvas"], "sliderSecondary": ["slider"], "interestFor": ["button", "link", "text", "view"], "onPointerEnter": ["view", "button"], "onPointerLeave": ["view", "button"], "hint": ["view"], "onSliderPress": ["slider"], "closeAfterMs": ["view"], "displayValue": ["input"], "sizeText": ["input"], "onLayout": ["view", "text", "button", "vector", "scroll", "list", "canvas", "image", "input", "textarea", "checkbox", "switch", "slider", "select", "video", "webview"], "onPointer": ["view", "button", "vector", "canvas"], "pointerAxis": ["view", "button", "vector", "canvas"], "onFocus": ["button", "input", "textarea", "link", "select"], "onBlur": ["button", "input", "textarea", "link", "select"], "readOnly": ["input", "textarea", "checkbox", "switch", "button"], "keyMap": ["input", "textarea"], "onKeyDown": ["input", "textarea"], "ariaActiveDescendant": ["input", "textarea"], "mixed": ["checkbox", "button", "view"], "onContextMenu": ["view", "button", "link", "text"], "onPage": ["view"], "sliderOther": ["slider"], "sliderThumb": ["slider"], "webSrc": ["webview"], "webSession": ["webview"], "onWebEvent": ["webview"], "webHandlesDrags": ["webview"], "scrollEdgeAction": ["scroll", "list"], "ariaControls": ["input", "textarea", "button"], "ariaAutocomplete": ["input", "button"], "scaleRefs": ["page"], "defaultValue": ["checkbox", "switch", "slider", "select"], "modal": ["view"], "bleed": ["view", "scroll", "list", "image", "video", "webview", "vector", "canvas"], "pageTitle": ["page"], "pickerRequest": ["input"], "ariaCurrent": ["button", "link", "text", "view"], "keepFocus": ["button"], "selectionRequest": ["input", "textarea"], "onSelectionChange": ["input", "textarea"], "ariaSort": ["text", "button"], "ariaDisabled": ["button", "link"], "interestDelay": ["button", "link", "text", "view"], "noAutoFocus": ["view"], "repeat": ["button"], "vertical": ["slider"], "trackStart": ["switch"], "disabledDays": ["input"], "spotlight": ["button"], "onReorder": ["view", "scroll", "list"], "reorderHandle": ["view"], "onDrop": ["view"], "onDropOver": ["view"], "menuTrigger": ["button", "link"], "listPinnedSpacer": ["list"], "reorderFixed": ["view"], "shorthand": ["span"], "link": ["button"] }, "states": { "focus": ["input", "textarea", "select"], "focusVisible": ["view", "text", "button", "link", "scroll", "list", "image", "input", "textarea", "checkbox", "switch", "slider", "vector", "select", "video", "webview"], "pressed": ["button", "checkbox", "switch", "link", "slider"], "checked": ["checkbox", "switch"] } };
  var options = { "snap-stop": ["normal", "always"], "aria-current": ["page", "step", "location", "date", "true"], "aria-sort": ["ascending", "descending"], "font-family": ["sans", "serif", "mono", "ui-sans", "ui-serif", "ui-mono", "ui-rounded"], "font-variant-caps": ["normal", "small-caps", "all-small-caps"], "flex-wrap": ["nowrap", "wrap", "wrap-reverse"], "flex-direction": ["row", "column", "row-reverse", "column-reverse"], "display": ["flex", "grid", "none", "block", "inline-flex", "inline-block", "contents"], "scroll-axis": ["horizontal", "vertical"], "word-break": ["normal", "break-all", "keep-all"], "overflow-wrap": ["normal", "break-word", "anywhere"], "text-decoration-line": ["none", "line-through", "underline"], "text-alignment": ["start", "end", "left", "center", "right", "justify"], "alignment": ["start", "center", "end", "stretch", "baseline"], "justification": ["start", "center", "end", "between", "around", "evenly"], "position": ["relative", "absolute", "fixed", "sticky"], "overflow": ["visible", "hidden"], "text-transform": ["none", "uppercase", "lowercase", "capitalize"], "background-clip": ["border-box", "text"], "white-space": ["normal", "nowrap", "pre", "pre-wrap", "pre-line"], "text-overflow": ["clip", "ellipsis"], "sizing-keyword": ["fit-content", "max-content", "min-content"], "border-style": ["solid", "dashed", "dotted"], "decoration-style": ["solid", "dashed", "dotted"], "slider-thumb": ["lower", "upper"], "overscroll": ["auto", "contain", "none"], "scroll-snap": ["none", "x", "y"], "snap-align": ["none", "start", "center", "end"], "grid-auto-flow": ["row", "column", "row-dense", "column-dense"], "align-content": ["start", "center", "end", "between", "around", "evenly", "stretch"], "direction": ["ltr", "rtl", "auto"], "pointer-events": ["auto", "none"], "role": ["heading", "list", "listitem", "dialog", "alert", "status", "grid", "gridcell", "columnheader", "rowheader", "listbox", "option", "menu", "menuitem", "progressbar", "alertdialog", "group", "tooltip", "tablist", "tab", "tabpanel", "radiogroup", "radio", "toolbar", "tree", "treeitem", "row", "menuitemcheckbox", "menuitemradio", "img", "combobox", "spinbutton"], "anchor-area": ["bottom span-inline-end", "bottom span-inline-start", "bottom", "top span-inline-end", "top span-inline-start", "top", "inline-end span-block-end", "inline-end span-block-start", "inline-end", "inline-start span-block-end", "inline-start span-block-start", "inline-start"], "live-region": ["off", "polite", "assertive"], "input-keyboard": ["text", "number", "email", "phone", "search", "date", "time", "decimal"], "input-filter": ["number"], "auto-complete-mode": ["none", "list"], "auto-complete": ["off", "on", "username", "current-password", "new-password", "one-time-code", "email", "tel", "name", "given-name", "family-name", "street-address", "postal-code", "country", "cc-number", "cc-exp", "cc-csc", "bday"], "enter-key-hint": ["enter", "done", "go", "next", "previous", "search", "send"], "auto-capitalize": ["none", "sentences", "words", "characters"], "transition-property": ["opacity", "transform", "bg", "fg", "border", "shadow", "layout", "size", "d"], "user-select": ["none", "text", "all"], "touch-target": ["auto", "none"], "pointer-axis": ["x", "y", "both", "none"], "cursor": ["auto", "default", "pointer", "text", "grab", "grabbing", "crosshair", "col-resize", "row-resize"], "bleed": ["all", "top", "bottom", "horizontal"] };
  var hapticKinds = ["selection", "short", "long"];
  var commonProps = ["style", "className", "key", "data-testid", "dir", "children", "translate", "id", "role", "aria-hidden", "aria-live", "aria-pressed", "aria-selected", "aria-expanded", "aria-busy", "aria-invalid", "aria-required", "aria-describedby", "tabIndex", "ref"];
  var authoringRules = { "role": { "tab": [{ "tags": ["button"], "error": 'role="tab" belongs on a <button>' }], "radio": [{ "tags": ["button"], "error": 'role="radio" belongs on a <button>' }], "menuitem": [{ "tags": ["button"], "error": 'role="menuitem" belongs on a <button>' }], "menuitemcheckbox": [{ "tags": ["button"], "error": 'role="menuitemcheckbox" belongs on a <button>' }], "menuitemradio": [{ "tags": ["button"], "error": 'role="menuitemradio" belongs on a <button>' }], "treeitem": [{ "tags": ["button"], "error": 'role="treeitem" belongs on a <button>' }], "tablist": [{ "tags": ["view"], "error": 'role="tablist" belongs on a <view>' }], "tabpanel": [{ "tags": ["view"], "error": 'role="tabpanel" belongs on a <view>' }], "radiogroup": [{ "tags": ["view"], "error": 'role="radiogroup" belongs on a <view>' }], "toolbar": [{ "tags": ["view"], "error": 'role="toolbar" belongs on a <view>' }], "tree": [{ "tags": ["view", "scroll", "list"], "error": 'role="tree" belongs on a <view> or a <scroll> or a <list>' }], "row": [{ "tags": ["view"], "error": 'role="row" belongs on a <view>' }], "combobox": [{ "tags": ["input", "button"], "error": 'role="combobox" belongs on an <input> or a <button>' }], "spinbutton": [{ "tags": ["input"], "error": 'role="spinbutton" belongs on an <input>' }], "alertdialog": [{ "tags": ["dialog"], "error": 'role="alertdialog" goes on a <dialog>' }], "img": [{ "tags": ["view", "text"], "with": ["aria-label"], "error": 'role="img" goes on a <view> or <text> with an aria-label, which is spoken in place of its content' }], "dialog": [{ "tags": ["popover"], "error": 'role="dialog" goes on a <popover>, or is the <dialog> element' }] }, "elementRole": { "popover": { "roles": ["dialog", "menu", "listbox", "tooltip", "alert", "status", "group", "grid", "tree"], "error": "a <popover> takes an overlay or container role: dialog, menu, listbox, tooltip, alert, status, group, grid or tree" }, "page": { "roles": [], "error": "the <page> keeps its own role; put a role on an element inside it" }, "text": { "roles": ["heading", "listitem", "alert", "status", "tooltip", "gridcell", "columnheader", "rowheader", "option", "img"], "error": "a <text> takes role heading, listitem, alert, status, tooltip, gridcell, columnheader, rowheader, option or img; put other roles on a <view> or <button>" }, "button": { "roles": ["tab", "radio", "option", "gridcell", "columnheader", "rowheader", "treeitem", "menuitem", "menuitemcheckbox", "menuitemradio", "combobox"], "error": "a <button> takes an item role (tab, radio, option, gridcell, columnheader, rowheader, treeitem, menuitem, menuitemcheckbox, menuitemradio) or combobox; put container roles on a <view>" }, "scroll": { "roles": ["list", "listbox", "grid", "menu", "group", "tree"], "error": "a <scroll> takes a container role: list, listbox, grid, menu, group or tree" }, "list": { "roles": ["list", "listbox", "grid", "menu", "group", "tree"], "error": "a <List> takes a container role: list, listbox, grid, menu, group or tree" }, "input": { "roles": ["combobox", "spinbutton"], "error": "an <input> takes role combobox or spinbutton only" }, "image": { "roles": [], "error": "an <image> keeps its own role" }, "vector": { "roles": [], "error": "a <vector> keeps its own role" }, "textarea": { "roles": [], "error": "a <textarea> keeps its own role" }, "checkbox": { "roles": [], "error": "a <checkbox> keeps its own role" }, "switch": { "roles": [], "error": "a <switch> keeps its own role" }, "slider": { "roles": [], "error": "a <slider> keeps its own role" }, "select": { "roles": [], "error": "a <select> keeps its own role" }, "video": { "roles": [], "error": "a <video> keeps its own role" }, "webview": { "roles": [], "error": "a <webview> keeps its own role" }, "canvas": { "roles": [], "error": "a <canvas> keeps its own role" }, "link": { "roles": [], "error": "a <link> keeps its own role" }, "dialog": { "roles": ["alertdialog"], "implied": "dialog", "error": 'a <dialog> keeps its own role; only role="alertdialog" marks one that interrupts' } }, "prop": { "dragSnapPoints": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'dragSnapPoints belongs to an element with drag; add drag="x" or drag="y"' }], "snapBind": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'snapBind belongs to an element with drag; add drag="x" or drag="y"' }, { "on": ["view", "button", "dialog", "popover", "scroll"], "without": ["snapIndex"], "error": "snapBind and snapIndex both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange" }], "snapIndex": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'snapIndex belongs to an element with drag; add drag="x" or drag="y"' }, { "on": ["view", "button", "dialog", "popover", "scroll"], "without": ["snapBind"], "error": "snapIndex and snapBind both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange" }, { "on": ["view", "button", "dialog", "popover", "scroll"], "with": ["onSnapIndexChange"], "error": "snapIndex controls the position, so it needs onSnapIndexChange to hear where a swipe settled; use snapBind to let the element keep the index itself" }], "onSnapIndexChange": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'onSnapIndexChange belongs to an element with drag; add drag="x" or drag="y"' }, { "on": ["view", "button", "dialog", "popover", "scroll"], "with": ["snapIndex"], "error": "onSnapIndexChange reports the snap index you pass in snapIndex; add snapIndex, or pass snapBind instead" }], "onDragStart": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'onDragStart belongs to an element with drag; add drag="x" or drag="y"' }], "onDragEnd": [{ "on": ["view", "button", "dialog", "popover"], "with": ["drag"], "error": 'onDragEnd belongs to an element with drag; add drag="x" or drag="y"' }], "multiPointer": [{ "on": ["view", "button", "vector", "canvas", "popover"], "with": ["onPointer"], "error": "multiPointer needs onPointer on the same element; add onPointer or remove {prop}" }, { "without": ["onPinch"], "error": "two fingers are either two pointers (multiPointer) or one pinch (onPinch); keep one" }], "pointerHold": [{ "on": ["view", "button", "vector", "canvas", "popover"], "with": ["onPointer"], "error": "pointerHold needs onPointer on the same element; add onPointer or remove {prop}" }, { "without": ["onContextMenu"], "error": "a long press is either a hold (pointerHold) or a menu request (onContextMenu); keep one" }], "onContext": [{ "on": ["canvas"], "with": ["context"], "error": 'onContext belongs to a WebGPU canvas; add context="webgpu" or remove {prop}' }], "onResize": [{ "on": ["canvas"], "with": ["context"], "error": 'onResize belongs to a WebGPU canvas; add context="webgpu" or remove {prop}' }], "maxScale": [{ "on": ["canvas"], "with": ["context"], "error": 'maxScale belongs to a WebGPU canvas; add context="webgpu" or remove {prop}' }], "context": [{ "on": ["canvas"], "with": ["onContext"], "error": "a WebGPU canvas needs onContext, which builds the engine on its canvas" }], "paint": [{ "on": ["canvas"], "without": ["context"], "error": `paint draws a 2D canvas, and context="webgpu" makes this one a WebGPU canvas; draw in the engine's own requestAnimationFrame loop, or remove context` }], "paintFrame": [{ "on": ["canvas"], "without": ["context"], "error": `paintFrame draws a 2D canvas, and context="webgpu" makes this one a WebGPU canvas; draw in the engine's own requestAnimationFrame loop, or remove context` }], "frameRate": [{ "on": ["canvas"], "without": ["context"], "error": `frameRate draws a 2D canvas, and context="webgpu" makes this one a WebGPU canvas; draw in the engine's own requestAnimationFrame loop, or remove context` }], "src": [{ "on": ["video"], "without": ["sources"], "error": "src and sources both name the video; give src for one file, or sources for a choice of quality" }], "sources": [{ "on": ["video"], "without": ["src"], "error": "sources and src both name the video; give src for one file, or sources for a choice of quality" }], "pointerAxis": [{ "any": [{ "with": ["onPointer"] }, { "with": ["onWheel"] }], "error": "pointerAxis needs onPointer or onWheel on the same element; add one or remove pointerAxis" }], "repeat": [{ "with": ["onClick"], "error": "repeat presses onClick again while held; add onClick" }, { "without": ["popoverTarget"], "error": "a held popoverTarget would open and close its popover again and again; repeat belongs on a stepper" }, { "without": ["interestFor"], "error": "a long press is either a repeat or a hint (interestFor); keep one" }, { "without": ["onContextMenu"], "error": "a long press is either a repeat or a menu request (onContextMenu); keep one" }, { "without": ["pointerHold"], "error": "a long press is either a repeat or a hold (pointerHold); keep one" }, { "without": ["drag"], "error": "a held finger either repeats the press or drags the element; keep one" }], "aria-actions": [{ "any": [{ "with": ["drag"] }, { "with": ["onPointer"] }], "error": "aria-actions belongs to an element with drag or onPointer, whose gesture the named buttons stand in for" }], "reorderFixed": [{ "without": ["reorderHandle"], "error": "a reorderFixed child does not move; give the grip to a child that does" }], "reorderHandle": [{ "with": ["aria-label"], "error": `reorderHandle needs aria-label naming the item it moves ("Reorder Lena's tablet"): a grip has no words, and a screen reader offers the move actions on it` }, { "without": ["onPointer"], "error": "a reorderHandle's pointer lifts its item; it cannot also report onPointer" }, { "without": ["drag"], "error": "a reorderHandle moves its item, not itself; keep one of reorderHandle and drag" }], "onDropOver": [{ "with": ["onDrop"], "error": "onDropOver needs onDrop on the same element: only a drop target hears a drag; add onDrop" }], "onReorder": [{ "without": ["drag"], "error": "onReorder moves the children, drag moves the element itself; put them on different elements" }], "onPinch": [{ "with": ["aria-label"], "error": "onPinch needs aria-label: a pinch has no visible name, and the label names the zoom actions a screen reader offers" }], "aria-valuenow": [{ "not": { "role": ["combobox"] }, "error": 'role="combobox" takes aria-valuetext only, a string' }, { "any": [{ "role": ["progressbar", "spinbutton"] }, { "with": ["onAdjust"] }], "error": 'aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element' }], "aria-valuemin": [{ "not": { "role": ["combobox"] }, "error": 'role="combobox" takes aria-valuetext only, a string' }, { "any": [{ "role": ["progressbar", "spinbutton"] }, { "with": ["onAdjust"] }], "error": 'aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element' }], "aria-valuemax": [{ "not": { "role": ["combobox"] }, "error": 'role="combobox" takes aria-valuetext only, a string' }, { "any": [{ "role": ["progressbar", "spinbutton"] }, { "with": ["onAdjust"] }], "error": 'aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element' }], "aria-valuetext": [{ "any": [{ "role": ["progressbar", "spinbutton", "combobox"] }, { "with": ["onAdjust"] }, { "tags": ["slider"] }], "error": 'aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element' }], "aria-level": [{ "role": ["heading", "treeitem", "row"], "error": 'aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"' }], "aria-sort": [{ "role": ["columnheader", "rowheader"], "error": 'aria-sort belongs on role="columnheader" or "rowheader"' }], "aria-disabled": [{ "without": ["disabled"], "error": "disabled and aria-disabled both disable it; keep disabled to leave the Tab order, or aria-disabled to keep the control reachable" }], "interestFor": [{ "on": ["text", "view"], "with": ["aria-label"], "error": "interestFor on a <text> or <view> needs aria-label: the hint is not read aloud, so the label names what a person hears" }], "aria-controls": [{ "any": [{ "role": ["combobox"] }, { "tags": ["textarea"] }], "error": 'aria-controls belongs on role="combobox" or a <textarea> whose keys move through a list' }], "aria-autocomplete": [{ "role": ["combobox"], "error": 'aria-controls and aria-autocomplete belong on role="combobox"' }], "aria-checked": [{ "value": "mixed", "role": ["menuitemcheckbox"], "error": 'aria-checked="mixed" goes on role="menuitemcheckbox"; a <checkbox> takes indeterminate' }, { "role": ["radio", "menuitemcheckbox", "menuitemradio"], "error": 'aria-checked goes on role="radio", "menuitemcheckbox" or "menuitemradio"; a checkbox has its own checked' }], "aria-modal": [{ "role": ["dialog", "alertdialog"], "error": 'aria-modal belongs on a <popover role="dialog">' }, { "value": false, "tags": ["popover"], "error": 'a <dialog> is always modal; a non-modal dialog is a <popover role="dialog">' }], "onPageTurn": [{ "tags": ["view"], "role": ["grid"], "error": 'onPageTurn belongs to a <view role="grid">' }], "keepOpen": [{ "role": ["menuitem", "menuitemcheckbox", "menuitemradio"], "error": 'keepOpen belongs on a menu item: role="menuitem", "menuitemcheckbox" or "menuitemradio"' }], "to": [{ "on": ["button"], "without": ["onClick", "popoverTarget", "repeat", "keepFocus", "keepOpen", "drag", "onPointer", "onAdjust", "aria-actions"], "error": "a <button to> follows its link and does nothing else: no onClick, popoverTarget, repeat, keepFocus, keepOpen, drag, onPointer, onAdjust or aria-actions" }, { "on": ["button"], "without": ["aria-checked", "readOnly", "aria-controls", "aria-valuetext", "aria-level", "aria-sort"], "error": "a <button to> is a link: aria-checked, readOnly, aria-controls, aria-valuetext, aria-level and aria-sort describe other controls" }, { "on": ["button"], "not": { "role": ["tab", "radio", "option", "gridcell", "columnheader", "rowheader", "treeitem", "menuitemcheckbox", "menuitemradio", "combobox"] }, "error": `a <button to> is a link, or with role="menuitem" a menu's navigation row; it takes no other role` }] }, "run": { "span": ["style", "className", "key", "data-testid", "dir", "aria-hidden", "translate", "children"], "link": ["style", "className", "key", "data-testid", "dir", "translate", "children", "aria-describedby"] }, "trait": { "drag": { "key": "drag", "on": ["view", "button", "dialog", "popover"], "props": ["dragSnapPoints", "snapBind", "snapIndex", "onSnapIndexChange", "onDragStart", "onDragEnd"], "error": '{prop} belongs to an element with drag; add drag="x" or drag="y"' }, "pointer": { "key": "onPointer", "on": ["view", "button", "vector", "canvas", "popover"], "props": ["multiPointer", "pointerHold"], "error": "{prop} needs onPointer on the same element; add onPointer or remove {prop}" }, "webgpu": { "key": "context", "on": ["canvas"], "preview": true, "props": ["onContext", "onResize", "maxScale"], "requires": ["onContext"], "refuses": ["paint", "paintFrame", "frameRate"], "error": '{prop} belongs to a WebGPU canvas; add context="webgpu" or remove {prop}', "missing": "a WebGPU canvas needs onContext, which builds the engine on its canvas", "refused": `{prop} draws a 2D canvas, and context="webgpu" makes this one a WebGPU canvas; draw in the engine's own requestAnimationFrame loop, or remove context` } }, "exclusive": { "snap": { "on": ["view", "button", "dialog", "popover", "scroll"], "props": ["snapBind", "snapIndex"], "with": { "snapIndex": ["onSnapIndexChange"] }, "error": "{prop} and {other} both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange", "companion": "{prop} reports the snap index you pass in snapIndex; add snapIndex, or pass snapBind instead", "needs": "{prop} controls the position, so it needs onSnapIndexChange to hear where a swipe settled; use snapBind to let the element keep the index itself" }, "videoSource": { "on": ["video"], "props": ["src", "sources"], "orElse": "player", "error": "{prop} and {other} both name the video; give src for one file, or sources for a choice of quality", "missing": "a <video> needs a source: add src (one file) or sources (a choice of quality), or player={useVideo()} to show a player another <video> gives a source" } } };
  var roles = ["canvas", "surface", "surface-raised", "surface-sunken", "line", "text", "text-muted", "text-faint", "accent", "on-accent", "accent-soft", "on-accent-soft", "danger", "on-danger", "danger-soft", "success", "on-success", "success-soft", "warning", "on-warning", "warning-soft", "focus", "scrim", "chart-1", "chart-2", "chart-3", "chart-4", "chart-5", "line-strong", "selection", "shadow", "media", "on-media", "surface-overlay", "knob", "success-mark", "warning-mark", "danger-mark", "media-canvas", "info", "on-info", "info-soft", "info-mark", "hue-1", "hue-2", "hue-3", "hue-4", "hue-5", "hue-6", "hue-7", "hue-8", "hue-1-soft", "hue-2-soft", "hue-3-soft", "hue-4-soft", "hue-5-soft", "hue-6-soft", "hue-7-soft", "hue-8-soft", "chart-6", "chart-7", "chart-8", "accent-solid", "on-accent-solid", "danger-solid", "on-danger-solid", "accent-solid-hover", "accent-solid-pressed", "danger-solid-hover", "danger-solid-pressed", "neutral-soft"];
  var scales = [{ "name": "text.xs", "family": "type" }, { "name": "text.sm", "family": "type" }, { "name": "text.base", "family": "type" }, { "name": "text.lg", "family": "type" }, { "name": "text.xl", "family": "type" }, { "name": "text.2xl", "family": "type" }, { "name": "text.3xl", "family": "type" }, { "name": "text.4xl", "family": "type" }, { "name": "leading.xs", "family": "leading" }, { "name": "leading.sm", "family": "leading" }, { "name": "leading.base", "family": "leading" }, { "name": "leading.lg", "family": "leading" }, { "name": "leading.xl", "family": "leading" }, { "name": "leading.2xl", "family": "leading" }, { "name": "leading.3xl", "family": "leading" }, { "name": "leading.4xl", "family": "leading" }, { "name": "radius.sm", "family": "radius" }, { "name": "radius.DEFAULT", "family": "radius" }, { "name": "radius.md", "family": "radius" }, { "name": "radius.lg", "family": "radius" }, { "name": "radius.xl", "family": "radius" }, { "name": "radius.2xl", "family": "radius" }, { "name": "radius.3xl", "family": "radius" }, { "name": "space", "family": "space" }, { "name": "duration.fast", "family": "duration" }, { "name": "duration.base", "family": "duration" }, { "name": "duration.slow", "family": "duration" }, { "name": "ease.standard", "family": "ease" }, { "name": "ease.enter", "family": "ease" }, { "name": "ease.exit", "family": "ease" }, { "name": "em", "family": "em" }];
  var scaleDefaults = [12, 13, 15, 17, 20, 24, 28, 34, 16, 18, 22, 24, 28, 32, 34, 40, 6, 8, 8, 10, 14, 20, 28, 4, 150, 200, 300, [0, 0, 0.2, 1], [0, 0, 0.2, 1], [0.4, 0, 1, 1], null];
  var scaledFields = { "type": ["fontSize", "lineHeight", "letterSpacing"], "leading": ["lineHeight"], "radius": ["radius", "radiusTopLeft", "radiusTopRight", "radiusBottomRight", "radiusBottomLeft", "radiusStartStart", "radiusStartEnd", "radiusEndStart", "radiusEndEnd"], "space": ["lineHeight", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "gap", "rowGap", "columnGap", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "insetTop", "insetRight", "insetBottom", "insetLeft", "insetInlineStart", "insetInlineEnd", "flexBasis", "width", "height", "minWidth", "minHeight", "maxWidth", "maxHeight"], "em": ["width", "height", "minWidth", "minHeight", "maxWidth", "maxHeight", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "paddingInlineStart", "paddingInlineEnd", "gap", "rowGap", "columnGap", "marginTop", "marginRight", "marginBottom", "marginLeft", "marginInlineStart", "marginInlineEnd", "insetTop", "insetRight", "insetBottom", "insetLeft", "insetInlineStart", "insetInlineEnd"], "duration": ["transition"], "ease": ["transition"] };

  // src/runtime/keys.js
  var made = /* @__PURE__ */ new WeakSet();
  var parents = /* @__PURE__ */ new WeakMap();
  var checked = /* @__PURE__ */ new WeakMap();
  var payloads = /* @__PURE__ */ new WeakMap();
  var positions = /* @__PURE__ */ new WeakMap();
  var latest = null;
  var itemKeys = /* @__PURE__ */ new WeakMap();
  var settled = (keys2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return made.has(keys2) || isFrozen(keys2)};
  function keysOf(items, getKey) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const known = itemKeys.get(items);
    if (known) return known;
    const frozen2 = isFrozen(items);
    const base = frozen2 && latest && extends_(items, latest.items) ? latest : null;
    if (!base && frozen2 && latest && latest.getKey === getKey && sameKeys(items, latest, getKey)) {
      itemKeys.set(items, latest.keys);
      latest = { ...latest, items };
      return latest.keys;
    }
    let keys2;
    if (base) {
      keys2 = base.keys.slice();
      for (let i = base.items.length; i < items.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;keys2.push(getKey(items[i], i));}
    } else keys2 = items.map(getKey);
    if (frozen2) {
      made.add(keys2);
      if (base && base.keys.length) parents.set(keys2, base.keys);
      itemKeys.set(items, keys2);
      latest = { items, keys: keys2, getKey };
    }
    return keys2;
  }
  function sameKeys(items, { items: before, keys: keys2 }, getKey) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (items.length !== before.length || !isFrozen(before)) return false;
    for (let i = 0; i < items.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (items[i] !== before[i] && getKey(items[i], i) !== keys2[i]) return false;
    }
    return true;
  }
  function extends_(items, prefix) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (items.length < prefix.length || !isFrozen(prefix)) return false;
    for (let from = extended(items); from; from = extended(from)) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (from === prefix) return true;}
    for (let i = 0; i < prefix.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (items[i] !== prefix[i]) return false;}
    return true;
  }
  function inherited(parent, table, rebuild) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = parent && table.get(parent);
    if (!entry) return null;
    return entry.size === parent.length ? entry : rebuild(parent);
  }
  function checkKeys(keys2, check2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (checked.has(keys2)) return;
    const parent = parents.get(keys2);
    const parentSeen = inherited(parent, checked, (keys3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new Set(keys3)});
    const seen = parentSeen ?? /* @__PURE__ */ new Set();
    for (let i = parentSeen ? parent.length : 0; i < keys2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      check2(keys2[i], seen);
      seen.add(keys2[i]);
    }
    if (settled(keys2)) checked.set(keys2, seen);
  }
  function keyPayload(keys2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let encoded = payloads.get(keys2);
    if (encoded) return encoded;
    const parent = parents.get(keys2);
    const base = parent && payloads.get(parent);
    if (base && keys2.length > parent.length) {
      const tail = JSON.stringify(keys2.slice(parent.length));
      encoded = { payload: `${base.payload.slice(0, -1)},${tail.slice(1)}`, bytes: base.bytes + utf8Bytes(tail, limits.itemKeyBytes) - 1 };
    } else {
      const payload2 = JSON.stringify(keys2);
      encoded = { payload: payload2, bytes: utf8Bytes(payload2, limits.itemKeyBytes) };
    }
    if (settled(keys2)) payloads.set(keys2, encoded);
    return encoded;
  }
  var identity = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `key:${JSON.stringify(key)}`};
  function keyPositions(keys2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let map = positions.get(keys2);
    if (map) return map;
    const parent = parents.get(keys2);
    const base = inherited(parent, positions, (keys3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new Map(keys3.map((key, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [identity(key), i]}))});
    map = base ?? /* @__PURE__ */ new Map();
    for (let i = base ? parent.length : 0; i < keys2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;map.set(identity(keys2[i]), i);}
    if (settled(keys2)) positions.set(keys2, map);
    return map;
  }

  // src/runtime/encode.js
  function copyTree(node) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let children = node.children;
    for (let i = 0; i < children.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const child = copyTree(node.children[i]);
      if (child === node.children[i]) continue;
      if (children === node.children) children = children.slice();
      children[i] = child;
    }
    if (node.list) return { ...node, children, list: { ...node.list, states: new Map(node.list.states), cache: new Map(node.list.cache), pure: new Set(node.list.pure) } };
    return children === node.children ? node : { ...node, children };
  }
  function retainCells(cells2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [key, cell] of cells2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.candidate.locals.set(key, cell);
      for (const collector of render.collectors) {if(__lx_load(__lx_abort,0))throw __lx_abort;collector.set(key, cell);}
    }
  }
  var initialWindow = (count) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ start: 0, end: Math.min(1, count), leading: 0, trailing: Math.max(0, count - 1) * 64 })};
  var slices = /* @__PURE__ */ new WeakMap();
  var sliceable = /* @__PURE__ */ new WeakSet();
  function dropSlice(node) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    slices.delete(node);
  }
  var WIRE_SERIAL = -3;
  var WIRE_REUSE = -2;
  var wireSerial = 0;
  var wireHeld = 0;
  function wireAck(serial) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    wireHeld = serial;
  }
  function wireReset() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    wireHeld = 0;
  }
  var WIRE_PATCH = -4;
  var sentNodes = /* @__PURE__ */ new Map();
  var seenAt = new Int32Array(1024);
  var seenEpoch = new Uint32Array(1024);
  var keptEpoch = new Uint32Array(1024);
  var epoch2 = 0;
  var changedPairs = [];
  var goneIds = [];
  function same(a, b, depth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (a === b) return true;
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null || depth > 4) return false;
    const array = Array.isArray(a);
    if (array !== Array.isArray(b)) return false;
    if (array) {
      if (a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!same(a[i], b[i], depth + 1)) return false;}
      return true;
    }
    let count = 0;
    for (const key in a) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!(key in b) || !same(a[key], b[key], depth + 1)) return false;
      count++;
    }
    for (const key in b) {if(__lx_load(__lx_abort,0))throw __lx_abort;count--;}
    return count === 0;
  }
  function diffPairs(before, since, until, output, from, to) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (++epoch2 === 4294967295) {
      epoch2 = 1;
      seenEpoch.fill(0);
      keptEpoch.fill(0);
    }
    for (let i = since; i < until; i += 2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const id = before[i];
      seenEpoch[id] = epoch2;
      seenAt[id] = i + 1;
    }
    for (let i = from; i < to; i += 2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const id = output[i];
      if (!(id >= 0 && id < 1024)) return false;
      if (seenEpoch[id] === epoch2) {
        keptEpoch[id] = epoch2;
        const was = before[seenAt[id]], value = output[i + 1];
        if (was === value || typeof was === "object" && same(was, value, 0)) continue;
      }
      changedPairs.push(id, output[i + 1]);
    }
    for (let i = since; i < until; i += 2) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (keptEpoch[before[i]] !== epoch2) goneIds.push(before[i]);}
    return true;
  }
  var fieldChanges = /* @__PURE__ */ new WeakMap();
  function fieldsDiff(was, now3, before, own2, output, start, length4) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let changes = fieldChanges.get(was);
    if (!changes) fieldChanges.set(was, changes = /* @__PURE__ */ new WeakMap());
    let diff = changes.get(now3);
    if (!diff) {
      const changed2 = changedPairs.length, gone = goneIds.length;
      if (!diffPairs(before, 0, own2, output, start, start + length4)) return false;
      diff = [changedPairs.slice(changed2), goneIds.slice(gone)];
      changes.set(now3, diff);
      return true;
    }
    for (let i = 0; i < diff[0].length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;changedPairs.push(diff[0][i]);}
    for (let i = 0; i < diff[1].length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;goneIds.push(diff[1][i]);}
    return true;
  }
  function keyChange(list2, keys2, serial) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const sent3 = list2.sentKeys;
    list2.sentKeys = { keys: settled(keys2) ? keys2 : keys2.slice(), serial };
    if (!sent3 || !wireHeld || sent3.serial !== wireHeld) return keys2;
    const before = sent3.keys, most = Math.min(before.length, keys2.length);
    let head = 0, tail = 0;
    if (before === keys2) head = keys2.length;
    else {
      while (head < most && before[head] === keys2[head]) {if(__lx_load(__lx_abort,0))throw __lx_abort;head++;}
      while (tail < most - head && before[before.length - 1 - tail] === keys2[keys2.length - 1 - tail]) {if(__lx_load(__lx_abort,0))throw __lx_abort;tail++;}
    }
    return [head, tail, ...keys2.slice(head, keys2.length - tail)];
  }
  function encodeTree(tree, windows) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { candidate } = render;
    const put = (key, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      output.push(field[key], value);
    };
    const serial = ++wireSerial;
    for (const held3 of sentNodes.keys()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (held3 < wireHeld || !wireHeld) sentNodes.delete(held3);}
    const from = wireHeld ? sentNodes.get(wireHeld) : void 0, nodes2 = /* @__PURE__ */ new Map();
    let patches = 0;
    const output = [];
    let count = 0, animationBytes = 0, itemKeyBytes = 0, dataBytes = 0;
    const heads = [], handled = [];
    let lists = 0, deepest = 0;
    const paste = (slice, parent, depth) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (depth + slice.depth > limits.depth || (count += slice.nodes) > limits.nodes) throw Error("VIEW_LIMIT: candidate too large");
      if ((animationBytes += slice.animationBytes) > limits.animationBytes) throw Error("VIEW_ANIMATION: page payload budget exceeded");
      if ((dataBytes += slice.dataBytes) > limits.dataAttributeBytes) throw Error("VIEW_PROP: data-* page budget exceeded");
      for (let i = 0; i < slice.handlers.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const entry = slice.handlers[i];
        candidate.callbacks.set(entry[0], entry[1]);
        handled.push(entry);
      }
      const base = output.length, values = slice.values;
      deepest = Math.max(deepest, depth + slice.depth);
      if (slice.serial === wireHeld && wireHeld) {
        output.push(WIRE_REUSE, parent, slice.serial, slice.offset, slice.nodes, 0);
        slice.serial = serial;
        slice.offset = base;
        heads.push(-1);
        return;
      }
      slice.serial = serial;
      slice.offset = base;
      for (let i = 0; i < values.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;output.push(values[i]);}
      output[base + 1] = parent;
      for (let i = 0; i < slice.heads.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = slice.heads[i];
        if (at) output[base + at + 1] += base;
        heads.push(base + at);
      }
    };
    const write = (node, parent, depth) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const slice = slices.get(node);
      if (slice && (!slice.patched || wireHeld && slice.serial === wireHeld)) return paste(slice, parent, depth);
      if (!sliceable.has(node)) return writeNode(node, parent, depth);
      const index = output.length, mark2 = { heads: heads.length, handled: handled.length, lists, deepest, count, animationBytes, dataBytes, patches };
      deepest = depth;
      writeNode(node, parent, depth);
      const heads2 = heads.slice(mark2.heads);
      if (lists === mark2.lists && !heads2.includes(-1)) {
        const values = output.slice(index), at = heads2.map((head) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return head - index});
        for (let i = 1; i < at.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;values[at[i] + 1] -= index;}
        slices.set(node, {
          values,
          heads: at,
          handlers: handled.slice(mark2.handled),
          depth: deepest - depth,
          nodes: count - mark2.count,
          animationBytes: animationBytes - mark2.animationBytes,
          dataBytes: dataBytes - mark2.dataBytes,
          serial,
          offset: index,
          patched: patches !== mark2.patches
        });
      }
      deepest = Math.max(deepest, mark2.deepest);
    };
    const writeNode = (node, parent, depth) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (depth > limits.depth || ++count > limits.nodes) throw Error("VIEW_LIMIT: candidate too large");
      deepest = Math.max(deepest, depth);
      const { tag, props, identity: identity2, fields: fields3, states: states3, wire, handlers: handlers2 } = node;
      const index = output.length;
      heads.push(index);
      output.push(tags[tag], parent, props.key ?? "", props.testId ?? "", node.text, 0);
      const start = output.length;
      for (const key in fields3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const value = fields3[key];
        if (key === "animation") {
          animationBytes += utf8Bytes(JSON.stringify(value), 32768);
          if (animationBytes > limits.animationBytes) throw Error("VIEW_ANIMATION: page payload budget exceeded");
        }
        output.push(field[key], value);
      }
      const own2 = output.length - start;
      const stateEntries = [];
      for (const key in states3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const style2 = states3[key], pairs = [];
        for (const name2 in style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;pairs.push(field[name2], style2[name2]);}
        if (pairs.length) stateEntries.push(state[key], pairs);
      }
      if (stateEntries.length) put("stateStyles", stateEntries);
      for (let i = 0; i < wire.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const key = wire[i][0], value = wire[i][1];
        if (key === "dataAttributes") {
          dataBytes += utf8Bytes(JSON.stringify(value), limits.dataAttributeBytes);
          if (dataBytes > limits.dataAttributeBytes) throw Error("VIEW_PROP: data-* page budget exceeded");
        }
        put(key, value);
      }
      for (let i = 0; i < handlers2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const handler = handlers2[i];
        candidate.callbacks.set(handler[1], handler[2]);
        handled.push([handler[1], handler[2]]);
        output.push(field[handler[0]], handler[1]);
      }
      if (node.rowIndex !== void 0) put("listRowIndex", node.rowIndex);
      if (node.slot !== void 0) put("childSlot", node.slot);
      let window, seededAnchor = false;
      if (node.list) {
        lists++;
        window = windows[identity2] ?? node.list.window ?? initialWindow(props.count);
        if (!Number.isSafeInteger(window.start) || !Number.isSafeInteger(window.end) || window.start < 0 || window.end < window.start || window.end > Math.max(props.count, node.list.previousCount) || ![window.leading, window.trailing].every((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Number.isFinite(v) && v >= 0 && v <= 16384e5}) || window.pinned !== void 0 && (!Number.isSafeInteger(window.pinned) || window.pinned < 0 || window.pinned >= window.start && window.pinned < window.end || !(Number.isFinite(window.pinnedSpacer) && window.pinnedSpacer >= 0 && window.pinnedSpacer <= 16384e5))) throw Error("VIEW_LIST: invalid window");
        if (window.end > props.count || window.pinned >= props.count) window = initialWindow(props.count);
        const typography = node.list.rowSource ? JSON.stringify(node.typography ?? null) : void 0;
        if (node.list.reusable && node.list.reusable.typography === typography) {
          node.list.cache = new Map(node.list.reusable.rows);
          node.list.pure = new Set(node.list.reusable.rows.keys());
        }
        node.list.reusable = null;
        node.list.typography = typography;
        const anchor = node.list.wire;
        const target = anchor === "end" ? props.count - 1 : Math.min(anchor?.index ?? 0, props.count - 1);
        if (node.list.anchorChanged && !anchor?.durationMs && props.count > 0 && (target < window.start || target >= window.end)) {
          node.list.cache = new Map([...node.list.anchorCache].filter(([i, row]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props.itemKeys === void 0 || row.props.key === `key:${JSON.stringify(props.itemKeys[i])}`}));
          seededAnchor = true;
        }
        node.list.anchorChanged = false;
        node.list.anchorCache = null;
        node.list.previousCount = props.count;
        node.list.window = { ...window };
        put("listId", identity2);
        put("listCount", props.count);
        put("listLeading", window.leading);
        put("listTrailing", window.trailing);
        if (window.pinned !== void 0) put("listPinnedSpacer", window.pinnedSpacer);
        if (props.itemKeys !== void 0) {
          const { bytes } = keyPayload(props.itemKeys);
          itemKeyBytes += bytes;
          if (itemKeyBytes > limits.itemKeyBytes) throw Error("VIEW_LIST: itemKeys page budget exceeded");
          put("listItemKeys", keyChange(node.list, props.itemKeys, serial));
        }
        if (anchor !== void 0) put("listAnchor", anchor);
        candidate.lists.set(identity2, node.list);
      }
      output[start - 1] = (output.length - start) / 2;
      if (!node.list) {
        patch(node, index, start, own2, parent);
        const children = node.children;
        for (let i = 0; i < children.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;write(children[i], index, depth + 1);}
        return;
      }
      writeRows(node, window, index, depth, write);
      if (seededAnchor) node.list.cache.clear();
    };
    const differs = (base, fields3, own2, start) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      changedPairs.length = 0;
      goneIds.length = 0;
      const end3 = output.length, before = base.pairs;
      if (!fields3 || !base.fields) return diffPairs(before, 0, before.length, output, start, end3);
      if (base.fields !== fields3 && !fieldsDiff(base.fields, fields3, before, base.own, output, start, own2)) return false;
      return diffPairs(before, base.own, before.length, output, start + own2, end3);
    };
    const patch = (node, index, start, own2, parent) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const identity2 = node.identity, base = from?.get(identity2);
      const header = output[index], key = output[index + 2], testId = output[index + 3], text = output[index + 4];
      const fields3 = Object.isFrozen(node.fields) ? node.fields : null;
      if (base && base.header === header && base.key === key && base.testId === testId && base.text === text && differs(base, fields3, own2, start) && changedPairs.length + goneIds.length <= output.length - start) {
        const pairs = changedPairs.length || goneIds.length ? output.slice(start) : base.pairs;
        output.length = index;
        output.push(WIRE_PATCH, parent, wireHeld, base.offset, changedPairs.length / 2, goneIds.length);
        for (let i = 0; i < changedPairs.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;output.push(changedPairs[i]);}
        for (let i = 0; i < goneIds.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;output.push(goneIds[i]);}
        nodes2.set(identity2, { header, key, testId, text, offset: index, pairs, fields: fields3, own: own2 });
        patches++;
      } else nodes2.set(identity2, { header, key, testId, text, offset: index, pairs: output.slice(start), fields: fields3, own: own2 });
    };
    write(tree, -1, 0);
    output.push(WIRE_SERIAL, serial, "", "", "", 0);
    sentNodes.set(serial, nodes2);
    return output;
  }
  function writeRows(node, window, index, depth, write) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const visibleKeys = /* @__PURE__ */ new Set();
    const { pinned } = window;
    const built = (i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return i >= window.start && i < window.end || i === pinned};
    for (const i of node.list.cache.keys()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!built(i)) {
      node.list.cache.delete(i);
      node.list.pure.delete(i);
    }}
    const rows = Array.from({ length: window.end - window.start }, (_, at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return window.start + at});
    if (pinned !== void 0) pinned < window.start ? rows.unshift(pinned) : rows.push(pinned);
    for (const i of rows) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const cells2 = /* @__PURE__ */ new Map();
      render.collectors.push(cells2);
      try {
        let row = node.list.cache.get(i), key = node.list.states.get(i)?.key;
        if (!row) {
          const { candidate } = render, handles = handlesIssued(), declarations = candidate.hookSites.size, resources = candidate.resources.size;
          const reads = render.cellReads, contextReads = render.contextReads;
          render.readsView = false;
          ({ row, key } = renderRow(node, i, cells2, depth));
          finishTopLayerRow(row);
          const pure = cells2.size === 0 && !render.readsView && handlesIssued() === handles && render.cellReads === reads && render.contextReads === contextReads && candidate.hookSites.size === declarations && candidate.resources.size === resources;
          if (pure) node.list.pure.add(i);
          else node.list.pure.delete(i);
        } else {
          row = copyTree(row);
          retainCells(node.list.states.get(i).locals);
        }
        if (visibleKeys.has(key)) throw Error("VIEW_KEY: duplicate list row");
        visibleKeys.add(key);
        sliceable.add(row);
        write(row, index, depth + 1);
        node.list.cache.set(i, row);
        node.list.states.set(i, { key, locals: cells2 });
      } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
        render.collectors.pop();
      }
    }
    for (const [i, state2] of node.list.states) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.locals.size) retainCells(state2.locals);
      else if (!built(i)) node.list.states.delete(i);
    }
  }
  function renderRow(node, i, cells2, depth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const since = now();
    try {
      return renderRowTimed(node, i, cells2, depth);
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      spent("rows", since);
    }
  }
  function renderRowTimed(node, i, cells2, depth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { props, identity: identity2 } = node;
    const suppliedKey = props.itemKeys?.[i];
    const previous = render.scope, outerContexts = render.contexts, outerPath = render.hookPath, outerSig = render.sig;
    render.contexts = node.list.contexts;
    render.hookPath = [];
    render.sig = void 0;
    render.scope = suppliedKey === void 0 ? `${identity2}/row:${i}` : `${identity2}/row/key:${JSON.stringify(suppliedKey)}`;
    try {
      const value = props.row(i);
      render.contexts = outerContexts;
      const declared2 = isNode(value) ? readNode(value)[1].key : void 0;
      if (declared2 !== void 0 && typeof declared2 !== "string") throw Error("VIEW_KEY: expected string");
      if (suppliedKey === void 0 && declared2 !== void 0 && cells2.size > 0)
        throw Error("VIEW_LIST: keyed row factory hooks require itemKeys; alternatively move hooks into a keyed component");
      if (suppliedKey !== void 0 && declared2 !== void 0 && suppliedKey !== declared2) throw Error("VIEW_LIST: row key does not match itemKeys");
      const rowKey = suppliedKey ?? declared2;
      const key = rowKey === void 0 ? `index:${i}` : `key:${JSON.stringify(rowKey)}`;
      render.scope = `${identity2}/row/${key}`;
      const fields3 = {};
      if (props.height) {
        const height = props.height(i);
        if (!Number.isFinite(height) || height < 0 || height > 16384) throw Error("VIEW_LIST: invalid row height");
        fields3.height = height;
      }
      const content = resolveNode(value, render.scope, depth + 2, {
        typography: node.typography,
        sibling: { index: i, count: props.count },
        direction: node.list.direction,
        contexts: node.list.contexts,
        inGrid: node.list.inGrid
      });
      if (content?.fragment) throw Error("VIEW_LIST: a row returns one node; wrap its fragment in <view>");
      const row = {
        tag: "view",
        element: "view",
        props: { key },
        fields: fields3,
        states: {},
        wire: [],
        handlers: [],
        identity: render.scope,
        rowIndex: i,
        text: "",
        children: content === null ? [] : [content, ...liftedFrom(content, "row")]
      };
      return { row, key };
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.scope = previous;
      render.contexts = outerContexts;
      render.hookPath = outerPath;
      render.sig = outerSig;
    }
  }

  // src/runtime/context.js
  var unstamped = /* @__PURE__ */ new WeakMap();
  var unnamed = 0;
  function contextId(context) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof context.__lxid === "string") return context.__lxid;
    let id = unstamped.get(context);
    if (id === void 0) unstamped.set(context, id = `context#${++unnamed}`);
    return id;
  }
  function lookup(chain, id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    while (chain && chain.id !== id) {if(__lx_load(__lx_abort,0))throw __lx_abort;chain = chain.next;}
    return chain;
  }
  function plain(value, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === null || typeof value !== "object" || --budget.left < 0 || brand in value || cellOf(value)) return true;
    if (Array.isArray(value)) return value.every((each) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return plain(each, budget)});
    const proto = Object.getPrototypeOf(value);
    if (proto !== Object.prototype && proto !== null) return false;
    for (const descriptor of Object.values(Object.getOwnPropertyDescriptors(value)))
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if ("value" in descriptor && !plain(descriptor.value, budget)) return false;}
    return true;
  }
  function checkValue(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!plain(value, { left: 256 })) throw Error("VIEW_CONTEXT: value must be plain data, functions or handles");
  }
  function createContext(...args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (args.length !== 1) throw Error("VIEW_CONTEXT: createContext takes a default value");
    if (render.active) throw Error("VIEW_CONTEXT: createContext belongs at module top level");
    checkValue(args[0]);
    const context = {};
    const Provider = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw Error("VIEW_CONTEXT: a Provider renders only as an element");
    };
    Object.defineProperty(Provider, "__lxContext", { value: context });
    Object.defineProperty(Provider, "__lxid", { get: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${contextId(context)}.Provider`} });
    Object.defineProperty(context, "Provider", { value: Provider, enumerable: true });
    Object.defineProperty(context, "defaultValue", { value: args[0] });
    return context;
  }
  function isProvider(tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return Boolean(tag.__lxContext);
  }
  function provide(tag, props, children, chain, resolve) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const key in props) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (key !== "value" && key !== "key") throw Error(`VIEW_CONTEXT: a Provider takes only value, not ${key}`);}
    if (!("value" in props)) throw Error("VIEW_CONTEXT: a Provider needs a value");
    checkValue(props.value);
    const child = children.length === 1 ? children[0] : void 0;
    if (children.length > 1 || child != null && child !== false && !isNode(child)) throw Error("VIEW_CONTEXT: a Provider wraps one element");
    const result2 = resolve(child, { id: contextId(tag.__lxContext), value: props.value, next: chain });
    if (result2?.unresolved) throw Error("VIEW_CONTEXT: a Provider wraps one element");
    return result2;
  }

  // src/runtime/clock.js
  var steps = { second: 1e3, minute: 6e4 };
  var cells = Object.fromEntries(Object.entries(steps).map(([name2, step2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [name2, { value: null, clockStep: step2 }]}));
  var now2 = null;
  var floored = (ms, step2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.floor(ms / step2) * step2};
  var current = (cell) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return page.updates.has(cell) ? page.updates.get(cell) : cell.value};
  function noteClock(cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (cell.clockStep && !(render.clockStep > 0 && render.clockStep <= cell.clockStep)) render.clockStep = cell.clockStep;
  }
  function useNow(granularity) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const cell = cells[granularity];
    if (!cell) throw Error('VIEW_PROP: useNow takes "second" or "minute"');
    if (!render.active) throw Error("VIEW_SCOPE: useNow is called during render");
    if (now2 === null) setNow(Date.now());
    noteRead(cell);
    noteClock(cell);
    return current(cell);
  }
  function setNow(ms) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof ms !== "number" || !Number.isFinite(ms)) return false;
    now2 = ms;
    let moved = false;
    for (const cell of Object.values(cells)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const next = floored(ms, cell.clockStep);
      if (current(cell) === next) continue;
      const shown2 = cell.value !== null && clockStep() > 0 && cell.clockStep >= clockStep();
      if (!shown2) cell.value = next;
      else {
        page.updates.set(cell, next);
        moved = true;
      }
    }
    return moved;
  }
  var clockStep = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return render.clockStep ?? 0};
  function commitClock() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const cell of Object.values(cells)) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (page.updates.has(cell)) cell.value = page.updates.get(cell);}
  }
  function resetClock() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    now2 = null;
    for (const cell of Object.values(cells)) {if(__lx_load(__lx_abort,0))throw __lx_abort;cell.value = null;}
  }

  // src/runtime/memo.js
  var compareBudget = 256;
  var stamps = /* @__PURE__ */ new WeakMap();
  function viewStamp(view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let stamp2 = stamps.get(view2);
    if (!stamp2) stamps.set(view2, stamp2 = { actions: view2?.actions, channels: view2?.channels });
    return stamp2;
  }
  var sameView = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a.actions === b.actions && a.channels === b.channels};
  var envValues = /* @__PURE__ */ new WeakMap();
  function envValue(view2, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let values = envValues.get(view2);
    if (!values) envValues.set(view2, values = /* @__PURE__ */ new Map());
    let value = values.get(key);
    if (value === void 0) {
      const env = envOf(view2);
      values.set(key, value = JSON.stringify((key === "*" ? env : env?.[key]) ?? null));
    }
    return value;
  }
  function sameEnv(fields3, view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [key, value] of fields3) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (envValue(view2, key) !== value) return false;}
    return true;
  }
  function same2(a, b, old, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (Object.is(a, b)) return true;
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null || --budget.left < 0) return false;
    const nodeA = brand in a, nodeB = brand in b;
    if (nodeA || nodeB) {
      if (!nodeA || !nodeB) return false;
      const x = currentArena()[a[brand][1]], y = old[b[brand][1]];
      return Boolean(x && y) && x[0] === y[0] && sameFields(x[1], y[1], old, budget) && same2(x[2], y[2], old, budget);
    }
    if (Array.isArray(a)) {
      if (!Array.isArray(b) || a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!same2(a[i], b[i], old, budget)) return false;}
      return true;
    }
    if (Object.getPrototypeOf(a) !== Object.prototype || Object.getPrototypeOf(b) !== Object.prototype) return false;
    return sameFields(a, b, old, budget);
  }
  function sameFields(a, b, old, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let count = 0;
    for (const key in a) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      count++;
      if (!Object.prototype.hasOwnProperty.call(b, key) || !same2(a[key], b[key], old, budget)) return false;
    }
    for (const key in b) {if(__lx_load(__lx_abort,0))throw __lx_abort;count--;}
    return count === 0;
  }
  var contextKeys = ["tag", "direction", "inControl", "inText", "inLink", "inLinkButton", "inGrid"];
  function sameContext(a, b, old) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (let i = 0; i < contextKeys.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (a[contextKeys[i]] !== b[contextKeys[i]]) return false;}
    const budget = { left: compareBudget };
    return same2(a.typography, b.typography, old, budget) && same2(a.extra, b.extra, old, budget) && same2(a.every, b.every, old, budget) && same2(a.sibling, b.sibling, old, budget) && same2(a.popovers, b.popovers, old, budget);
  }
  function sameContexts(reads, chain, old, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [id, read3] of reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const entry = lookup(chain, id);
      if (!same2(entry ? entry.value : read3.context.defaultValue, read3.value, old, budget)) return false;
    }
    return true;
  }
  function sameChain(a, b, old, budget) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (; a || b; a = a.next, b = b.next) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!a || !b || a.id !== b.id || !same2(a.value, b.value, old, budget)) return false;}
    return true;
  }
  function passContexts(reads, chain, outer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [id, read3] of reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!outer.contextReads.has(id) && lookup(chain, id) === lookup(outer.contexts, id)) outer.contextReads.set(id, read3);}
  }
  function recall(scope2, tag, props, children, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const since = now();
    try {
      return recallTimed(scope2, tag, props, children, parent);
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      spent("recall", since);
    }
  }
  function recallTimed(scope2, tag, props, children, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const record3 = render.recall?.get(scope2);
    if (!record3 || record3.tag !== tag || tag.__lxVolatile || !sameView(record3.view, viewStamp(render.view)) || !sameEnv(record3.env, render.view)) return void 0;
    if (record3.layer && !layerStill(record3.layer)) return void 0;
    for (const cell of record3.reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (page.updates.has(cell)) return void 0;}
    for (const cell of record3.cells.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (page.updates.has(cell)) return void 0;}
    const budget = { left: compareBudget };
    if (!withoutReads(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sameFields(props, record3.props, record3.arena, budget) && same2(children, record3.children, record3.arena, budget) && sameContext(parent, record3.parent, record3.arena) && sameContexts(record3.contextReads, parent.contexts, record3.arena, budget) && (!record3.lists || sameChain(parent.contexts, record3.parent.contexts, record3.arena, budget))})) return void 0;
    if (record3.layer) replayLayer(record3.layer);
    const fresh2 = { ...record3, props, children, parent, arena: currentArena(), result: record3.lists ? reuseResult(record3.result) : record3.result };
    keep(fresh2);
    const frame = render.frames[render.frames.length - 1];
    if (frame) {
      frame.nested.push(fresh2);
      for (const cell of record3.reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;frame.reads.add(cell);}
      for (const key of record3.env.keys()) {if(__lx_load(__lx_abort,0))throw __lx_abort;frame.env.add(key);}
      addFields(frame.fields, record3.fields);
      passContexts(record3.contextReads, parent.contexts, frame);
    }
    for (const [target, fields3] of record3.fields) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const field2 of fields3) {if(__lx_load(__lx_abort,0))throw __lx_abort;target.add(field2);}}
    for (const cell of record3.reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;noteClock(cell);}
    for (const [key, cell] of record3.cells) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.candidate.locals.set(key, cell);
      for (const collector of render.collectors) {if(__lx_load(__lx_abort,0))throw __lx_abort;collector.set(key, cell);}
    }
    if (record3.handles) skipHandle();
    if (record3.lists) render.lists++;
    return fresh2.result;
  }
  var reuseResult = (result2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return result2.fragment ? { fragment: result2.fragment.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.node ? { ...entry, node: reuse(entry.node) } : entry}) } : reuse(result2)};
  function reuse(node) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let children = node.children;
    for (let i = 0; i < children.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const child = reuse(node.children[i]);
      if (child === node.children[i]) continue;
      if (children === node.children) children = children.slice();
      children[i] = child;
    }
    if (!node.list) return children === node.children ? node : { ...node, children };
    const list2 = page.committed?.lists.get(node.identity) ?? node.list;
    const { pure } = list2, cache4 = /* @__PURE__ */ new Map();
    for (const [i, row] of list2.cache) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (pure.has(i)) cache4.set(i, row);}
    return { ...node, children, list: {
      ...list2,
      states: new Map(list2.states),
      cache: cache4,
      pure: new Set(cache4.keys()),
      reusable: null,
      anchorChanged: false,
      anchorCache: null
    } };
  }
  function keep(record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.candidate.memo.set(record3.scope, record3);
    for (const [key, entry] of record3.closures) {if(__lx_load(__lx_abort,0))throw __lx_abort;render.candidate.closures?.set(key, entry);}
    for (const [cell, entry] of record3.canvases) {if(__lx_load(__lx_abort,0))throw __lx_abort;render.candidate.canvases.set(cell, entry);}
    for (const cell of record3.refs.keys()) {if(__lx_load(__lx_abort,0))throw __lx_abort;render.candidate.refs.set(cell, true);}
    for (const nested of record3.nested) {if(__lx_load(__lx_abort,0))throw __lx_abort;keep(nested);}
  }
  function enter(scope2, contexts2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const frame = { scope: scope2, contexts: contexts2, contextReads: /* @__PURE__ */ new Map(), cells: /* @__PURE__ */ new Map(), reads: /* @__PURE__ */ new Set(), env: /* @__PURE__ */ new Set(), fields: /* @__PURE__ */ new Map(), view: false, nested: [], closures: [], canvases: /* @__PURE__ */ new Map(), refs: /* @__PURE__ */ new Map(), handles: handlesIssued(), top: layerMark(), lists: render.lists };
    render.frames.push(frame);
    render.collectors.push(frame.cells);
    return frame;
  }
  function noteRead(cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.cellReads++;
    const frame = render.frames[render.frames.length - 1];
    if (frame) frame.reads.add(cell);
  }
  function noteField(target, field2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    target.add(field2);
    const frame = render.frames[render.frames.length - 1];
    if (!frame) return;
    let fields3 = frame.fields.get(target);
    if (!fields3) frame.fields.set(target, fields3 = /* @__PURE__ */ new Set());
    fields3.add(field2);
  }
  function addFields(into, from) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [target, fields3] of from) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let set = into.get(target);
      if (!set) into.set(target, set = /* @__PURE__ */ new Set());
      for (const field2 of fields3) {if(__lx_load(__lx_abort,0))throw __lx_abort;set.add(field2);}
    }
  }
  function noteContext(id, context, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.contextReads++;
    const frame = render.frames[render.frames.length - 1];
    if (frame && !frame.contextReads.has(id)) frame.contextReads.set(id, { context, value });
  }
  function noteEnv(keys2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const frame = render.frames[render.frames.length - 1];
    if (!frame) return;
    if (typeof keys2 === "string") frame.env.add(keys2);
    else for (let i = 0; i < keys2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;frame.env.add(keys2[i]);}
  }
  function noteView() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const frame = render.frames[render.frames.length - 1];
    if (frame) frame.view = true;
  }
  function leave(frame) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.frames.splice(render.frames.lastIndexOf(frame), 1);
    render.collectors.splice(render.collectors.lastIndexOf(frame.cells), 1);
    const outer = render.frames[render.frames.length - 1];
    if (outer) {
      for (const cell of frame.reads) {if(__lx_load(__lx_abort,0))throw __lx_abort;outer.reads.add(cell);}
      for (const key of frame.env) {if(__lx_load(__lx_abort,0))throw __lx_abort;outer.env.add(key);}
      addFields(outer.fields, frame.fields);
      outer.view || (outer.view = frame.view);
      passContexts(frame.contextReads, frame.contexts, outer);
    }
  }
  function remember(frame, tag, props, children, parent, result2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const layer = layerSince(frame.top);
    if (frame.view || result2?.unresolved || layer === null || !render.candidate.memo) return;
    const record3 = {
      scope: frame.scope,
      tag,
      props,
      children,
      parent,
      arena: currentArena(),
      result: result2,
      cells: frame.cells,
      reads: frame.reads,
      fields: frame.fields,
      contextReads: frame.contextReads,
      nested: frame.nested,
      closures: frame.closures,
      canvases: frame.canvases,
      refs: frame.refs,
      view: viewStamp(render.view),
      env: new Map([...frame.env.has("*") ? ["*"] : frame.env].map((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [key, envValue(render.view, key)]})),
      handles: handlesIssued() !== frame.handles,
      lists: render.lists !== frame.lists,
      layer
    };
    render.candidate.memo.set(frame.scope, record3);
    render.frames[render.frames.length - 1]?.nested.push(record3);
    if (result2 && !record3.lists) {
      for (const node of result2.fragment ? result2.fragment.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.node}) : [result2]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (node) sliceable.add(node);}
    }
  }

  // src/runtime/fonts.js
  var declared = [];
  var pageFamily;
  function configureFonts(faces, family2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!Array.isArray(faces) || faces.length > 32) throw Error("VIEW_FONT: invalid font list");
    if (family2 !== void 0 && typeof family2 !== "string") throw Error("VIEW_FONT: invalid page family");
    declared = faces.map(({ family: family3, src, weight, style: style2 }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ family: String(family3), src: String(src), ...weight ? { weight: String(weight) } : {}, ...style2 ? { style: String(style2) } : {} })});
    pageFamily = family2;
  }
  var configuredFonts = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [declared, pageFamily]};
  var declaredFamily = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return declared.some((face) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return face.family === name2})};
  var takeFonts = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return JSON.stringify(declared)};

  // src/style/colorspace.js
  var mul = (m, [a, b, c]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [m[0][0] * a + m[0][1] * b + m[0][2] * c, m[1][0] * a + m[1][1] * b + m[1][2] * c, m[2][0] * a + m[2][1] * b + m[2][2] * c]};
  var SRGB_XYZ = [[0.41239079926595934, 0.357584339383878, 0.1804807884018343], [0.21263900587151027, 0.715168678767756, 0.07219231536073371], [0.01933081871559182, 0.11919477979462598, 0.9505321522496607]];
  var XYZ_SRGB = [[3.2409699419045226, -1.537383177570094, -0.4986107602930034], [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559], [0.05563007969699366, -0.20397695888897652, 1.0569715142428786]];
  var P3_XYZ = [[0.4865709486482162, 0.26566769316909306, 0.1982172852343625], [0.2289745640697488, 0.6917385218365064, 0.079286914093745], [0, 0.04511338185890264, 1.043944368900976]];
  var XYZ_P3 = [[2.4934969119414254, -0.9313836179191239, -0.40271078445071684], [-0.8294889695615747, 1.7626640603183463, 0.023624685841943577], [0.03584583024378447, -0.07617238926804182, 0.9568845240076872]];
  var A98_XYZ = [[0.5766690429101305, 0.1855582379065463, 0.1882286462349947], [0.29734497525053605, 0.6273635662554661, 0.0752914584939978], [0.02703136138641234, 0.07068885253582723, 0.9913375368376388]];
  var XYZ_A98 = [[2.0415879038107465, -0.5650069742788596, -0.34473135077832956], [-0.9692436362808795, 1.8759675015077202, 0.04155505740717557], [0.013444280632031142, -0.11836239223101838, 1.0151749943912054]];
  var PRO_XYZ50 = [[0.7977666449006423, 0.13518129740053308, 0.0313477341283922], [0.2880748288194013, 0.711835234241873, 8993693872564e-17], [0, 0, 0.8251046025104602]];
  var XYZ50_PRO = [[1.3457868816471583, -0.25557208737979464, -0.05110186497554526], [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139], [0, 0, 1.2119675456389452]];
  var R2020_XYZ = [[0.6369580483012914, 0.14461690358620832, 0.1688809751641721], [0.2627002120112671, 0.6779980715188708, 0.05930171646986196], [0, 0.028072693049087428, 1.060985057710791]];
  var XYZ_R2020 = [[1.716651187971268, -0.355670783776392, -0.25336628137366], [-0.666684351832489, 1.616481236634939, 0.0157685458139111], [0.017639857445311, -0.042770613257809, 0.942103121235474]];
  var D65_D50 = [[1.0479297925449969, 0.022946870601609652, -0.05019226628920524], [0.02962780877005599, 0.9904344267538799, -0.017073799063418826], [-0.009243040646204504, 0.015055191490298152, 0.7518742814281371]];
  var D50_D65 = [[0.955473421488075, -0.02309845494876471, 0.06325924320057072], [-0.0283697093338637, 1.0099953980813041, 0.021041441191917323], [0.012314014864481998, -0.020507649298898964, 1.330365926242124]];
  var XYZ_LMS = [[0.819022437996703, 0.3619062600528904, -0.1288737815209879], [0.0329836539323885, 0.9292868615863434, 0.0361446663506424], [0.0481771893596242, 0.2642395317527308, 0.6335478284694309]];
  var LMS_OKLAB = [[0.210454268309314, 0.7936177747023054, -0.0040720430116193], [1.9779985324311684, -2.42859224204858, 0.450593709617411], [0.0259040424655478, 0.7827717124575296, -0.8086757549230774]];
  var OKLAB_LMS = [[1, 0.3963377773761749, 0.2158037573099136], [1, -0.1055613458156586, -0.0638541728258133], [1, -0.0894841775298119, -1.2914855480194092]];
  var LMS_XYZ = [[1.2268798758459243, -0.5578149944602171, 0.2813910456659647], [-0.0405757452148008, 1.112286803280317, -0.0717110580655164], [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816]];
  var D50 = [0.3457 / 0.3585, 1, (1 - 0.3457 - 0.3585) / 0.3585];
  var EPSILON = 216 / 24389;
  var KAPPA = 24389 / 27;
  var signed = (f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.sign(c) * f(Math.abs(c))}};
  var srgbToLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4});
  var srgbFromLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c <= 31308e-7 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055});
  var a98ToLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c ** (563 / 256)});
  var a98FromLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c ** (256 / 563)});
  var proToLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c <= 16 / 512 ? c / 16 : c ** 1.8});
  var proFromLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c >= 1 / 512 ? c ** (1 / 1.8) : 16 * c});
  var R2020_A = 1.09929682680944;
  var R2020_B = 0.018053968510807;
  var r2020ToLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c < R2020_B * 4.5 ? c / 4.5 : ((c + R2020_A - 1) / R2020_A) ** (1 / 0.45)});
  var r2020FromLinear = signed((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c > R2020_B ? R2020_A * c ** 0.45 - (R2020_A - 1) : 4.5 * c});
  function hslToSrgb([h2, s, l]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    h2 = (h2 % 360 + 360) % 360;
    const f = (n) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const k = (n + h2 / 30) % 12;
      return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    };
    return [f(0), f(8), f(4)];
  }
  function srgbToHsl([r, g, b]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (min + max) / 2, d = max - min;
    let h2 = NaN, s = 0;
    if (d !== 0) {
      s = l === 0 || l === 1 ? 0 : (max - l) / Math.min(l, 1 - l);
      h2 = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
      h2 *= 60;
    }
    if (s < 0) {
      h2 += 180;
      s = -s;
    }
    return [(h2 % 360 + 360) % 360, s, l];
  }
  function hwbToSrgb([h2, w, b]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (w + b >= 1) {
      const gray = w / (w + b);
      return [gray, gray, gray];
    }
    return hslToSrgb([h2, 1, 0.5]).map((c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c * (1 - w - b) + w});
  }
  function srgbToHwb(rgb) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [h2] = srgbToHsl(rgb);
    return [h2, Math.min(...rgb), 1 - Math.max(...rgb)];
  }
  function xyz50ToLab(xyz) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [fx, fy, fz] = xyz.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v / D50[i]}).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v > EPSILON ? Math.cbrt(v) : (KAPPA * v + 16) / 116});
    return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
  }
  function labToXyz50([l, a, b]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const fy = (l + 16) / 116, fx = a / 500 + fy, fz = fy - b / 200;
    const x = fx ** 3 > EPSILON ? fx ** 3 : (116 * fx - 16) / KAPPA;
    const y = l > KAPPA * EPSILON ? fy ** 3 : l / KAPPA;
    const z = fz ** 3 > EPSILON ? fz ** 3 : (116 * fz - 16) / KAPPA;
    return [x * D50[0], y * D50[1], z * D50[2]];
  }
  var toPolar = ([l, a, b]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [l, Math.hypot(a, b), (Math.atan2(b, a) * 180 / Math.PI % 360 + 360) % 360]};
  var fromPolar = ([l, c, h2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [l, c * Math.cos(h2 * Math.PI / 180), c * Math.sin(h2 * Math.PI / 180)]};
  var xyzToOklab = (xyz) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(LMS_OKLAB, mul(XYZ_LMS, xyz).map(Math.cbrt))};
  var oklabToXyz = (lab) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(LMS_XYZ, mul(OKLAB_LMS, lab).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ** 3}))};
  var SPACES = {
    "srgb": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(SRGB_XYZ, c.map(srgbToLinear))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ_SRGB, x).map(srgbFromLinear)}],
    "srgb-linear": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(SRGB_XYZ, c)}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ_SRGB, x)}],
    "display-p3": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(P3_XYZ, c.map(srgbToLinear))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ_P3, x).map(srgbFromLinear)}],
    "a98-rgb": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(A98_XYZ, c.map(a98ToLinear))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ_A98, x).map(a98FromLinear)}],
    "prophoto-rgb": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(D50_D65, mul(PRO_XYZ50, c.map(proToLinear)))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ50_PRO, mul(D65_D50, x)).map(proFromLinear)}],
    "rec2020": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(R2020_XYZ, c.map(r2020ToLinear))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(XYZ_R2020, x).map(r2020FromLinear)}],
    "xyz-d65": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return c}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return x}],
    "xyz-d50": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(D50_D65, c)}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(D65_D50, x)}],
    "lab": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(D50_D65, labToXyz50(c))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return xyz50ToLab(mul(D65_D50, x))}],
    "lch": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mul(D50_D65, labToXyz50(fromPolar(c)))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return toPolar(xyz50ToLab(mul(D65_D50, x)))}],
    "oklab": [oklabToXyz, xyzToOklab],
    "oklch": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return oklabToXyz(fromPolar(c))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return toPolar(xyzToOklab(x))}],
    "hsl": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return SPACES.srgb[0](hslToSrgb(c))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return srgbToHsl(SPACES.srgb[1](x))}],
    "hwb": [(c) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return SPACES.srgb[0](hwbToSrgb(c))}, (x) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return srgbToHwb(SPACES.srgb[1](x))}]
  };
  var spaceNames = Object.freeze(Object.keys(SPACES));
  var polarSpaces = /* @__PURE__ */ new Set(["hsl", "hwb", "lch", "oklch"]);
  var HUE = { hsl: 0, hwb: 0, lch: 2, oklch: 2 };
  var CATEGORY = {
    srgb: ["r", "g", "b"],
    "srgb-linear": ["r", "g", "b"],
    "display-p3": ["r", "g", "b"],
    "a98-rgb": ["r", "g", "b"],
    "prophoto-rgb": ["r", "g", "b"],
    rec2020: ["r", "g", "b"],
    "xyz-d65": ["r", "g", "b"],
    "xyz-d50": ["r", "g", "b"],
    lab: ["l", "oa", "ob"],
    oklab: ["l", "oa", "ob"],
    lch: ["l", "c", "h"],
    oklch: ["l", "c", "h"],
    hsl: ["h", "c", "l"],
    hwb: ["h", null, null]
  };
  function convert(color, space) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (color.space === space) return color;
    const c = SPACES[space][1](SPACES[color.space][0](color.c.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ?? 0})));
    const from = CATEGORY[color.space], to = CATEGORY[space];
    const out = c.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const j = to[i] ? from.indexOf(to[i]) : -1;
      return j >= 0 && color.c[j] === null ? null : v;
    });
    if (space in HUE && out[HUE[space]] !== null) {
      const chroma = space === "hwb" ? 1 - out[1] - out[2] : space === "hsl" ? out[1] * Math.min(out[2], 1 - out[2]) : out[1] / (space === "lch" ? 150 : 0.4);
      if (Math.abs(chroma) < 1e-4 || Number.isNaN(out[HUE[space]])) out[HUE[space]] = null;
    }
    return { space, c: out, alpha: color.alpha };
  }
  function fixHues(a, b, method) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    a = (a % 360 + 360) % 360;
    b = (b % 360 + 360) % 360;
    const d = b - a;
    if (method === "shorter") {
      if (d > 180) a += 360;
      else if (d < -180) b += 360;
    } else if (method === "longer") {
      if (d > 0 && d < 180) a += 360;
      else if (d > -180 && d <= 0) b += 360;
    } else if (method === "increasing") {
      if (d < 0) b += 360;
    } else if (d > 0) a += 360;
    return [a, b];
  }
  function mix(space, hue, a, p, b, q) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const sum = p + q, t2 = q / sum;
    a = convert(a, space);
    b = convert(b, space);
    const alphaA = a.alpha ?? b.alpha ?? 1, alphaB = b.alpha ?? a.alpha ?? 1;
    const hueIndex = HUE[space];
    const ca = a.c.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ?? b.c[i]}), cb = b.c.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ?? a.c[i]});
    if (hueIndex !== void 0 && ca[hueIndex] !== null && cb[hueIndex] !== null) [ca[hueIndex], cb[hueIndex]] = fixHues(ca[hueIndex], cb[hueIndex], hue);
    const alpha = alphaA * (1 - t2) + alphaB * t2;
    const c = ca.map((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (v === null) return null;
      if (i === hueIndex) return ((v * (1 - t2) + cb[i] * t2) % 360 + 360) % 360;
      const mixed = v * alphaA * (1 - t2) + cb[i] * alphaB * t2;
      return alpha === 0 ? mixed : mixed / alpha;
    });
    const both = a.alpha === null && b.alpha === null;
    return { space, c, alpha: both ? null : alpha * Math.min(sum, 100) / 100 };
  }
  var inGamut = (rgb) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rgb.every((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v >= -1e-6 && v <= 1 + 1e-6})};
  var clip = (rgb) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rgb.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.min(1, Math.max(0, v))})};
  function deltaEOK(a, b) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const x = xyzToOklab(SPACES.srgb[0](a)), y = fromPolar(b);
    return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
  }
  function toSrgb(color) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const rgb = SPACES.srgb[1](SPACES[color.space][0](color.c.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ?? 0})));
    if (inGamut(rgb)) return clip(rgb);
    const origin2 = toPolar(xyzToOklab(SPACES[color.space][0](color.c.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v ?? 0}))));
    if (origin2[0] >= 1) return [1, 1, 1];
    if (origin2[0] <= 0) return [0, 0, 0];
    const JND = 0.02, EPS = 1e-4;
    const srgbOf = (lch) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return SPACES.srgb[1](oklabToXyz(fromPolar(lch)))};
    let current3 = origin2.slice();
    let clipped = clip(srgbOf(current3));
    if (deltaEOK(clipped, current3) < JND) return clipped;
    let min = 0, max = origin2[1], minInGamut = true;
    while (max - min > EPS) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const chroma = (min + max) / 2;
      current3 = [origin2[0], chroma, origin2[2]];
      const rgbNow = srgbOf(current3);
      if (minInGamut && inGamut(rgbNow)) {
        min = chroma;
        continue;
      }
      clipped = clip(rgbNow);
      const e = deltaEOK(clipped, current3);
      if (e < JND) {
        if (JND - e < EPS) return clipped;
        minInGamut = false;
        min = chroma;
      } else max = chroma;
    }
    return clipped;
  }
  function toRgba8(color) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [r, g, b] = toSrgb(color).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.round(v * 255)});
    return [r, g, b, Math.round(Math.min(1, Math.max(0, color.alpha ?? 0)) * 255)];
  }

  // src/style/css-color.js
  var namedColors = Object.freeze(Object.fromEntries("aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32".split(" ").reduce((pairs, word2, i, all2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return i % 2 ? pairs : [...pairs, [word2, all2[i + 1]]]}, [])));
  var NAMED = namedColors;
  var systemColors = Object.freeze({
    canvas: "canvas",
    canvastext: "text",
    accentcolor: "accent-solid",
    accentcolortext: "on-accent-solid",
    field: "surface",
    fieldtext: "text",
    graytext: "text-faint",
    highlight: "selection",
    highlighttext: "text",
    linktext: "accent",
    visitedtext: "accent",
    activetext: "accent",
    mark: "warning-soft",
    marktext: "text",
    buttonface: "neutral-soft",
    buttontext: "text",
    buttonborder: "line-strong",
    selecteditem: "accent-solid",
    selecteditemtext: "on-accent-solid"
  });
  var DEPRECATED_SYSTEM = /* @__PURE__ */ new Set([
    "activeborder",
    "activecaption",
    "appworkspace",
    "background",
    "buttonhighlight",
    "buttonshadow",
    "captiontext",
    "inactiveborder",
    "inactivecaption",
    "inactivecaptiontext",
    "infobackground",
    "infotext",
    "menu",
    "menutext",
    "scrollbar",
    "threeddarkshadow",
    "threedface",
    "threedhighlight",
    "threedlightshadow",
    "threedshadow",
    "window",
    "windowframe",
    "windowtext"
  ]);
  var ROLES = new Set(roles);
  var KEBAB = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
  var ANGLE = { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };
  var MIX_SPACES = /* @__PURE__ */ new Set([...spaceNames, "xyz"]);
  var Refusal = class extends Error {
    constructor(kind, message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(message);
      this.kind = kind;
    }
  };
  var invalid = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw new Refusal("invalid", message);
  };
  var unsupported = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw new Refusal("unsupported", message);
  };
  function tokenize(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const tokens2 = [];
    let i = 0;
    while (i < text.length) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const rest = text.slice(i), ch = text[i];
      let m;
      if (/\s/.test(ch)) {
        if (tokens2.at(-1)?.t !== "ws") tokens2.push({ t: "ws", at: i });
        i++;
        continue;
      }
      if (rest.startsWith("/*")) {
        const end3 = text.indexOf("*/", i + 2);
        if (end3 < 0) invalid("an unclosed comment");
        i = end3 + 2;
        continue;
      }
      if (m = /^[+-]?(?:\d*\.\d+|\d+)(?:[eE][+-]?\d+)?/.exec(rest)) {
        const after = text.slice(i + m[0].length);
        const unit = after[0] === "%" ? "%" : /^-?[a-zA-Z_][a-zA-Z0-9_-]*/.exec(after)?.[0] ?? "";
        tokens2.push({ t: "num", v: Number(m[0]), unit: unit.toLowerCase(), integer: /^\d+$/.test(m[0]), at: i, end: i + m[0].length + unit.length });
        i += m[0].length + unit.length;
        continue;
      }
      if (m = /^#([a-zA-Z0-9_-]*)/.exec(rest)) {
        tokens2.push({ t: "hash", v: m[1], at: i });
        i += m[0].length;
        continue;
      }
      if (m = /^-{0,2}[a-zA-Z_][a-zA-Z0-9_.-]*/.exec(rest)) {
        const fn = text[i + m[0].length] === "(";
        tokens2.push({ t: fn ? "fn" : "ident", v: m[0].toLowerCase(), raw: m[0], at: i, end: i + m[0].length });
        i += m[0].length + (fn ? 1 : 0);
        continue;
      }
      tokens2.push({ t: ch, at: i, end: i + 1 });
      i++;
    }
    return tokens2;
  }
  var Cursor = class {
    constructor(tokens2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this.tokens = tokens2;
      this.i = 0;
    }
    peek() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      while (this.tokens[this.i]?.t === "ws") {if(__lx_load(__lx_abort,0))throw __lx_abort;this.i++;}
      return this.tokens[this.i];
    }
    next() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const token2 = this.peek();
      this.i++;
      return token2;
    }
    expect(t2, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const token2 = this.next();
      if (token2?.t !== t2) invalid(`expected ${what}`);
      return token2;
    }
  };
  var hexTable = { 3: 1, 4: 1, 6: 2, 8: 2 };
  function hexColor(digits) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const width = hexTable[digits.length];
    if (!width || !/^[0-9a-f]+$/i.test(digits)) invalid(`#${digits} is not a hex color; write #rgb, #rgba, #rrggbb or #rrggbbaa`);
    const parts2 = digits.match(width === 1 ? /./g : /../g).map((part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return parseInt(part.repeat(3 - width), 16) / 255});
    return fixed("srgb", parts2.slice(0, 3), parts2[3] ?? 1);
  }
  var fixed = (space, c, alpha) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ kind: "fixed", color: { space, c, alpha } })};
  function distance(a, b) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const row = Array.from({ length: b.length + 1 }, (_, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return i});
    for (let i = 1; i <= a.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let diagonal = row[0];
      row[0] = i;
      for (let j = 1; j <= b.length; j++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const above = row[j];
        row[j] = Math.min(row[j] + 1, row[j - 1] + 1, diagonal + (a[i - 1] === b[j - 1] ? 0 : 1));
        diagonal = above;
      }
    }
    return row[b.length];
  }
  function nearest(word2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let best, score = Infinity;
    for (const name2 of [...roles, ...Object.keys(NAMED), "transparent", "currentColor"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const d = distance(word2, name2.toLowerCase());
      if (d < score) {
        best = name2;
        score = d;
      }
    }
    return score <= Math.max(1, Math.floor(word2.length / 3)) ? `; did you mean '${best}'?` : "";
  }
  function alphaSuffix(cursor, name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const slash = cursor.tokens[cursor.i];
    if (slash?.t !== "/" || slash.at !== name2.end) return 100;
    const number3 = cursor.tokens[cursor.i + 1];
    if (number3?.t !== "num" || number3.at !== slash.end || number3.unit || !number3.integer || number3.v > 100)
      invalid(`${name2.raw}/\u2026 takes an alpha percent 0-100, as in ${name2.raw}/40`);
    cursor.i += 2;
    return number3.v;
  }
  function identColor(cursor, token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const word2 = token2.v;
    if (word2 === "currentcolor") return { kind: "current" };
    if (word2 === "transparent") return fixed("srgb", [0, 0, 0], 0);
    if (word2.startsWith("app.")) {
      const name2 = word2.slice(4);
      if (!KEBAB.test(name2)) invalid(`${token2.raw} is not an app color name; app colors are kebab-case, as in app.trend-up`);
      return { kind: "app", app: name2, alpha: alphaSuffix(cursor, token2) };
    }
    const role = systemColors[word2] ?? (ROLES.has(word2) ? word2 : void 0);
    if (role) return { kind: "role", role, alpha: alphaSuffix(cursor, token2) };
    if (NAMED[word2]) return hexColor(NAMED[word2]);
    if (DEPRECATED_SYSTEM.has(word2)) unsupported(`${token2.raw} is a deprecated CSS system color; use a role such as 'surface' or 'text'`);
    invalid(`'${token2.raw}' is not a color${nearest(word2)}`);
  }
  function functionArgs(cursor, name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const items = [];
    let commas = 0, slash = -1;
    for (; ; ) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const token2 = cursor.next();
      if (!token2) invalid(`${name2}() is not closed`);
      if (token2.t === ")") break;
      if (token2.t === ",") {
        commas++;
        items.push(",");
        continue;
      }
      if (token2.t === "/") {
        if (slash >= 0) invalid(`${name2}() takes one '/'`);
        slash = items.length;
        items.push("/");
        continue;
      }
      if (token2.t === "fn") {
        if (["calc", "min", "max", "clamp", "var", "env", "attr", "round", "mod", "rem", "abs", "sign", "sin", "cos", "tan", "pow", "sqrt", "exp", "log", "hypot", "atan2", "asin", "acos", "atan"].includes(token2.v))
          unsupported(`${token2.v}() inside ${name2}() is not supported; write the number`);
        invalid(`${token2.raw}() is not a ${name2}() argument`);
      }
      if (token2.t === "ident" && token2.v === "from" && !items.length) unsupported("relative color syntax (from \u2026) is valid CSS but not supported; use a role with /NN for alpha, or color-mix()");
      if (token2.t !== "num" && token2.t !== "ident") invalid(`unexpected '${token2.t === "hash" ? "#" + token2.v : token2.t}' in ${name2}()`);
      items.push(token2);
    }
    return { items, commas, slash };
  }
  function channels(name2, { items, commas, slash }, legacyAllowed) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (commas) {
      if (!legacyAllowed) invalid(`${name2}() separates values with spaces, not commas`);
      if (slash >= 0) invalid(`${name2}() with commas takes alpha as a fourth value, not after '/'`);
      const values2 = [];
      for (let i = 0; i < items.length; i += 2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        values2.push(items[i]);
        if (i + 1 < items.length && items[i + 1] !== ",") invalid(`${name2}() with commas needs a comma between every value`);
      }
      if (items.length % 2 === 0 || values2.length !== 3 && values2.length !== 4 || values2.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v === "," || v === void 0})) invalid(`${name2}() takes three values and an optional alpha`);
      if (values2.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v.t === "ident"})) invalid(`${name2}() with commas does not take 'none'`);
      return { legacy: true, values: values2.slice(0, 3), alpha: values2[3] };
    }
    const values = slash >= 0 ? items.slice(0, slash) : items;
    const alpha = slash >= 0 ? items.slice(slash + 1) : [];
    if (values.length !== 3 || slash >= 0 && alpha.length !== 1) invalid(`${name2}() takes three values and an optional '/ alpha'`);
    return { legacy: false, values, alpha: alpha[0] };
  }
  function component(token2, name2, { percent: percent2, number: number3 = 1, angle: angle2 = false, none = true }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (token2.t === "ident") {
      if (token2.v === "none" && none) return null;
      invalid(`'${token2.raw}' is not a ${name2}() value`);
    }
    if (token2.unit === "%") {
      if (percent2 === void 0) invalid(`${name2}() does not take a percentage here`);
      return token2.v / 100 * percent2;
    }
    if (token2.unit === "") {
      if (number3 === null) invalid(`${name2}() needs a percentage here`);
      return token2.v * number3;
    }
    if (angle2 && ANGLE[token2.unit]) return token2.v * ANGLE[token2.unit];
    invalid(`${name2}() does not take ${token2.v}${token2.unit}`);
  }
  var alphaOf = (token2, name2, legacy) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!token2) return 1;
    const value = component(token2, name2, { percent: 1, none: !legacy });
    return value === null ? null : Math.min(1, Math.max(0, value));
  };
  var clamp = (v, lo, hi) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v === null ? null : Math.min(hi, Math.max(lo, v))};
  function colorFunction(cursor, token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const name2 = token2.v;
    const args = functionArgs(cursor, name2);
    if (name2 === "rgb" || name2 === "rgba") {
      const { legacy, values: values2, alpha: alpha2 } = channels(name2, args, true);
      if (legacy && new Set(values2.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v.unit})).size !== 1) invalid(`${name2}() with commas takes three numbers or three percentages`);
      const c = values2.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return clamp(component(v, name2, { percent: 1, number: 1 / 255, none: !legacy }), 0, 1)});
      return fixed("srgb", c, alphaOf(alpha2, name2, legacy));
    }
    if (name2 === "hsl" || name2 === "hsla" || name2 === "hwb") {
      const { legacy, values: values2, alpha: alpha2 } = channels(name2, args, name2 !== "hwb");
      const hue = component(values2[0], name2, { angle: true, none: !legacy });
      const [x, y] = values2.slice(1).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return component(v, name2, { percent: 1, number: legacy ? null : 1 / 100, none: !legacy })});
      const space2 = name2 === "hwb" ? "hwb" : "hsl";
      return fixed(space2, [hue, space2 === "hsl" ? clamp(x, 0, Infinity) : x, y], alphaOf(alpha2, name2, legacy));
    }
    if (name2 === "lab" || name2 === "oklab") {
      const { values: values2, alpha: alpha2 } = channels(name2, args, false);
      const [l, a, b] = name2 === "lab" ? [clamp(component(values2[0], name2, { percent: 100 }), 0, 100), ...values2.slice(1).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return component(v, name2, { percent: 125 })})] : [clamp(component(values2[0], name2, { percent: 1 }), 0, 1), ...values2.slice(1).map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return component(v, name2, { percent: 0.4 })})];
      return fixed(name2, [l, a, b], alphaOf(alpha2, name2));
    }
    if (name2 === "lch" || name2 === "oklch") {
      const { values: values2, alpha: alpha2 } = channels(name2, args, false);
      const lab = name2 === "lch";
      const l = clamp(component(values2[0], name2, { percent: lab ? 100 : 1 }), 0, lab ? 100 : 1);
      const c = clamp(component(values2[1], name2, { percent: lab ? 150 : 0.4 }), 0, Infinity);
      return fixed(name2, [l, c, component(values2[2], name2, { angle: true })], alphaOf(alpha2, name2));
    }
    const [space, ...rest] = args.items;
    if (space?.t !== "ident") invalid("color() names a color space first, as in color(display-p3 1 0 0)");
    const known = space.v === "xyz" ? "xyz-d65" : space.v;
    if (!spaceNames.includes(known) || polarSpaces.has(known) || known === "lab" || known === "lch" || known === "oklab" || known === "oklch") {
      if (space.v.startsWith("--")) unsupported(`color(${space.raw} \u2026) needs @color-profile, which is not supported`);
      invalid(`${space.raw} is not a color() space; use srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, xyz, xyz-d50 or xyz-d65`);
    }
    const slash = args.slash >= 0 ? args.slash - 1 : -1;
    const { values, alpha } = channels("color", { items: rest, commas: args.commas, slash }, false);
    return fixed(known, values.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return component(v, "color", { percent: 1 })}), alphaOf(alpha, "color"));
  }
  function lightDark(cursor, token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const light = operand(cursor, "light-dark()");
    cursor.expect(",", "two colors in light-dark()");
    const dark = operand(cursor, "light-dark()");
    if (cursor.next()?.t !== ")") invalid("light-dark() takes exactly two colors");
    return look(side(light, 0), side(dark, 1));
  }
  var side = (value, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value.kind === "look" ? index ? value.dark : value.light : value};
  function look(light, dark) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (light.kind === "mix") light = pickSides(light, 0);
    if (dark.kind === "mix") dark = pickSides(dark, 1);
    return { kind: "look", light, dark };
  }
  var pickSides = (node, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mixNode(node.space, node.hue, { ...node.a, color: side(node.a.color, index) }, { ...node.b, color: side(node.b.color, index) })};
  function operand(cursor, where2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const value = colorAt(cursor);
    if (value.kind === "current") unsupported(`currentColor inside ${where2} is valid CSS but not supported`);
    return value;
  }
  function colorMix(cursor) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let space = "oklab", hue = "shorter";
    if (cursor.peek()?.t === "ident" && cursor.peek().v === "in") {
      cursor.next();
      const name2 = cursor.next();
      if (name2?.t !== "ident" || !MIX_SPACES.has(name2.v)) {
        if (name2?.t === "ident" && name2.v.startsWith("--")) unsupported(`color-mix(in ${name2.raw}) needs @color-profile, which is not supported`);
        invalid(`color-mix() mixes in srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, lab, oklab, xyz, xyz-d50, xyz-d65, hsl, hwb, lch or oklch`);
      }
      space = name2.v === "xyz" ? "xyz-d65" : name2.v;
      if (cursor.peek()?.t === "ident") {
        const method = cursor.next();
        if (!polarSpaces.has(space)) invalid(`a hue method needs a polar space (hsl, hwb, lch, oklch), not ${space}`);
        if (!["shorter", "longer", "increasing", "decreasing"].includes(method.v)) invalid(`${method.raw} is not a hue method; use shorter, longer, increasing or decreasing`);
        const word2 = cursor.next();
        if (word2?.t !== "ident" || word2.v !== "hue") invalid(`write the hue method as '${method.v} hue'`);
        hue = method.v;
      }
      cursor.expect(",", "',' after the color space");
    }
    const sides3 = [];
    for (; ; ) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let percent2;
      const take = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const token3 = cursor.peek();
        if (token3?.t !== "num" || token3.unit !== "%") return false;
        if (percent2 !== void 0) invalid("a color-mix() color takes one percentage");
        cursor.next();
        if (token3.v < 0 || token3.v > 100) invalid("color-mix() percentages are 0%-100%");
        percent2 = token3.v;
        return true;
      };
      take();
      const color = operand(cursor, "color-mix()");
      take();
      sides3.push({ color, percent: percent2 });
      const token2 = cursor.next();
      if (token2?.t === ")") break;
      if (token2?.t !== ",") invalid("color-mix() separates its colors with commas");
      if (sides3.length === 2) unsupported("color-mix() of more than two colors is not supported");
    }
    if (sides3.length !== 2) unsupported("color-mix() of one color is not supported; write the color");
    let [{ percent: p }, { percent: q }] = sides3;
    if (p === void 0 && q === void 0) p = q = 50;
    else if (p === void 0) p = 100 - q;
    else if (q === void 0) q = 100 - p;
    if (p + q === 0) invalid("color-mix() percentages cannot both be 0%");
    if (p + q > 100) {
      const sum = p + q;
      p = p * 100 / sum;
      q = q * 100 / sum;
    }
    return mixNode(space, hue, { color: sides3[0].color, percent: p }, { color: sides3[1].color, percent: q });
  }
  function mixNode(space, hue, a, b) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const kinds2 = [a.color.kind, b.color.kind];
    if (kinds2.includes("mix")) unsupported("a color-mix() of a theme color cannot be mixed again");
    if (kinds2.every((kind) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return kind === "fixed"})) return { kind: "fixed", color: mix(space, hue, a.color.color, a.percent, b.color.color, b.percent) };
    const fixedLook = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value.kind === "look" && value.light.kind === "fixed" && value.dark.kind === "fixed"};
    if (kinds2.every((kind, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return kind === "fixed" || fixedLook([a, b][i].color)}))
      return look(...[0, 1].map((index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mixNode(space, hue, { ...a, color: side(a.color, index) }, { ...b, color: side(b.color, index) })}));
    for (const [live3, other] of [[a, b], [b, a]]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const clear = other.color.kind === "fixed" && other.color.color.alpha === 0;
      const alpha = live3.color.alpha * live3.percent / 100;
      if (clear && (live3.color.kind === "role" || live3.color.kind === "app") && a.percent + b.percent === 100 && Number.isInteger(alpha))
        return { ...live3.color, alpha };
    }
    return { kind: "mix", space, hue, a, b };
  }
  function colorAt(cursor) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const token2 = cursor.next();
    if (!token2) invalid("expected a color");
    if (token2.t === "hash") return hexColor(token2.v);
    if (token2.t === "ident") return identColor(cursor, token2);
    if (token2.t === "fn") {
      switch (token2.v) {
        case "rgb":
        case "rgba":
        case "hsl":
        case "hsla":
        case "hwb":
        case "lab":
        case "lch":
        case "oklab":
        case "oklch":
        case "color":
          return colorFunction(cursor, token2);
        case "light-dark":
          return lightDark(cursor, token2);
        case "color-mix":
          return colorMix(cursor);
        case "var":
        case "env":
        case "attr":
          unsupported(`${token2.v}() is not a color here; the stylesheet resolves var()`);
        case "device-cmyk":
        case "contrast-color":
        case "color-contrast":
          unsupported(`${token2.v}() is valid CSS but not supported`);
        default:
          invalid(`${token2.raw}() is not a color function`);
      }
    }
    if (token2.t === "num") invalid(`${token2.v}${token2.unit} is not a color`);
    invalid(`unexpected '${token2.t}'`);
  }
  function finish(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    switch (value.kind) {
      case "fixed":
        return { kind: "rgba", rgba: toRgba8(value.color) };
      case "look":
        return { kind: "light-dark", light: finish(value.light), dark: finish(value.dark) };
      case "mix":
        return { kind: "mix", space: value.space, hue: value.hue, a: { color: finish(value.a.color), percent: value.a.percent }, b: { color: finish(value.b.color), percent: value.b.percent } };
      case "role":
        return { kind: "role", role: value.role, alpha: value.alpha };
      case "app":
        return { kind: "app", app: value.app, alpha: value.alpha };
      default:
        return value;
    }
  }
  var deepFreeze = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value && typeof value === "object") {
      Object.values(value).forEach(deepFreeze);
      Object.freeze(value);
    }
    return value;
  };
  var CACHE_SIZE = 512;
  var cache = /* @__PURE__ */ new Map();
  function parseColor(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof text !== "string") return { kind: "invalid", message: `a color is a string, not ${typeof text}` };
    const hit = cache.get(text);
    if (hit) return hit;
    let result2;
    try {
      const cursor = new Cursor(tokenize(text));
      const value = colorAt(cursor);
      const extra = cursor.peek();
      if (extra) invalid(`unexpected text after the color in ${JSON.stringify(text.trim())}`);
      result2 = finish(value);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!(error instanceof Refusal)) throw error;
      result2 = { kind: error.kind, message: `VIEW_COLOR: ${error.message}` };
    }
    deepFreeze(result2);
    if (cache.size >= CACHE_SIZE) cache.delete(cache.keys().next().value);
    cache.set(text, result2);
    return result2;
  }
  var hex2 = (n) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return n.toString(16).padStart(2, "0")};
  var number = (n) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return String(Math.round(n * 1e3) / 1e3)};
  var withAlpha = (name2, alpha) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return alpha === 100 ? name2 : `${name2}/${alpha}`};
  function wireColor(parsed) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    switch (parsed?.kind) {
      case "rgba": {
        const [r, g, b, a] = parsed.rgba;
        return `#${hex2(r)}${hex2(g)}${hex2(b)}${a === 255 ? "" : hex2(a)}`;
      }
      case "role":
        return withAlpha(parsed.role, parsed.alpha);
      case "app":
        return withAlpha(`app.${parsed.app}`, parsed.alpha);
      case "current":
        return "currentColor";
      case "light-dark":
        return `light-dark(${wireColor(parsed.light)},${wireColor(parsed.dark)})`;
      case "mix": {
        const method = parsed.hue === "shorter" ? "" : ` ${parsed.hue} hue`;
        return `color-mix(in ${parsed.space}${method}, ${wireColor(parsed.a.color)} ${number(parsed.a.percent)}%, ${wireColor(parsed.b.color)} ${number(parsed.b.percent)}%)`;
      }
      default:
        return void 0;
    }
  }

  // src/style/color.js
  var named = (where2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return where2 ? `VIEW_COLOR: ${where2}: ${message.replace(/^VIEW_COLOR: /, "")}` : message};
  function lowerColor(value, where2, { current: current3 = true } = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parsed = parseColor(value);
    const wire = wireColor(parsed);
    if (wire === void 0) throw Error(named(where2, parsed.message));
    if (!current3 && wire === "currentColor") throw Error(named(where2, "currentColor in a gradient stop is valid CSS but not supported; name the color"));
    return wire;
  }

  // src/style/shadow.js
  var show = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "number") return String(value);
    try {
      return (JSON.stringify(value) ?? typeof value).slice(0, 40);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return typeof value;
    }
  };
  var COLOR_FORMS = "a color";
  function normalizeShadows(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return value;
    const invalid6 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw Error(`VIEW_SHADOW: boxShadow takes 'none' or 0..8 layers of { offsetX?: -1024..1024, offsetY?: -1024..1024, blur?: 0..256, spread?: -1024..1024, color?: ${COLOR_FORMS} }; got ${show(value)}`);
    };
    if (!Array.isArray(value) || value.length > 8) invalid6();
    return value.map((shadow) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!shadow || typeof shadow !== "object" || Array.isArray(shadow) || Object.keys(shadow).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["offsetX", "offsetY", "blur", "spread", "color"].includes(key)})) invalid6();
      const result2 = {};
      for (const key of ["offsetX", "offsetY", "blur", "spread"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const number3 = shadow[key] === void 0 ? 0 : shadow[key];
        if (typeof number3 !== "number" || !Number.isFinite(number3) || (key === "blur" ? number3 < 0 || number3 > 256 : Math.abs(number3) > 1024)) invalid6();
        result2[key] = number3;
      }
      result2.color = shadow.color === void 0 ? "currentColor" : lowerColor(shadow.color, "a shadow");
      return result2;
    });
  }
  var ringColor = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === void 0 ? "currentColor" : lowerColor(value, "a ring")};
  function normalizeRing(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return value;
    const invalid6 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw Error(`VIEW_SHADOW: ring takes 'none' or { outer?: { width: 0..1024, offset?: 0..1024, color?: ${COLOR_FORMS}, offsetColor?: ${COLOR_FORMS} }, inner?: { width: 0..1024, color?: ${COLOR_FORMS} } }; got ${show(value)}`);
    };
    const plain4 = (object, keys2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return object && typeof object === "object" && !Array.isArray(object) && Object.keys(object).every((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keys2.includes(key)})};
    const size = (number3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof number3 === "number" && Number.isFinite(number3) && number3 >= 0 && number3 <= 1024};
    if (!plain4(value, ["outer", "inner"])) invalid6();
    const result2 = {};
    if (value.outer !== void 0) {
      const { width, offset = 0, color, offsetColor } = value.outer;
      if (!plain4(value.outer, ["width", "offset", "color", "offsetColor"]) || !size(width) || !size(offset)) invalid6();
      result2.outer = { width, offset, color: ringColor(color) };
      if (offsetColor !== void 0) result2.outer.offsetColor = ringColor(offsetColor);
    }
    if (value.inner !== void 0) {
      if (!plain4(value.inner, ["width", "color"]) || !size(value.inner.width)) invalid6();
      result2.inner = { width: value.inner.width, color: ringColor(value.inner.color) };
    }
    return result2;
  }

  // src/style/hints.js
  function lineHeightProblem(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "number" || !(value > limits.lineHeightMultiplier)) return void 0;
    return `VIEW_STYLE_VALUE: lineHeight ${value} is a multiple of the font size (${value}\xD7), not a length; write "${value}px", or a leading-* class`;
  }
  var container = /* @__PURE__ */ new Set([
    "alignItems",
    "alignContent",
    "justifyContent",
    "justifyItems",
    "flexDirection",
    "flexWrap",
    "gap",
    "rowGap",
    "columnGap",
    "gridTemplateColumns",
    "gridTemplateRows",
    "gridAutoColumns",
    "gridAutoRows",
    "gridAutoFlow"
  ]);
  var layouts = /* @__PURE__ */ new Set(["view", "scroll", "list", "button", "checkbox", "page"]);
  var boxes = {
    column: "<view>",
    row: '<view className="flex-row">',
    grid: '<view className="grid">',
    stack: '<view className="grid *:col-start-1 *:row-start-1">',
    spacer: "<view>",
    iframe: "<webview>",
    details: "<button aria-expanded> and a body shown from useLocal state",
    summary: "<button aria-expanded> and a body shown from useLocal state",
    progress: '<view role="progressbar" aria-valuenow>',
    div: "<view>",
    section: "<view>",
    header: "<view>",
    footer: "<view>",
    nav: "<view>",
    main: "<view>",
    article: "<view>",
    aside: "<view>",
    form: "<view>",
    li: "<view>",
    ul: "<view>, or <List> for a long list",
    ol: "<view>, or <List> for a long list",
    table: '<view className="grid">',
    p: "<text>",
    label: "<text>",
    pre: '<text className="font-mono whitespace-pre">',
    code: '<span className="font-mono"> inside <text>',
    strong: '<span className="font-bold"> inside <text>',
    b: '<span className="font-bold"> inside <text>',
    em: '<span className="italic"> inside <text>',
    i: '<span className="italic"> inside <text>',
    a: "<button to> for a block that navigates, or <link> inside <text>",
    img: "<image>",
    svg: "<vector>",
    hr: '<view className="h-px bg-line">',
    br: '"\\n" inside <text className="whitespace-pre-line">',
    audio: "lx.audio from Logic"
  };
  for (let level = 1; level <= 6; level++) {if(__lx_load(__lx_abort,0))throw __lx_abort;boxes[`h${level}`] = `<text role="heading" aria-level={${level}}>`;}
  function tagHint(tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return Object.hasOwn(boxes, tag) ? `; use ${boxes[tag]}` : "";
  }
  var gridOnly = {
    flexWrap: "; grid items wrap into rows by themselves (use grid-cols-[repeat(auto-fit,minmax(\u2026,1fr))])",
    flexDirection: "; use grid-flow-col to fill columns first"
  };
  var gridRefuses = (props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props.find((prop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.hasOwn(gridOnly, prop)})};
  function gridProblem(name2, prop) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return `VIEW_CLASS_ELEMENT: ${name2} does not apply to <view className="grid">${gridOnly[prop]}`;
  }
  function classElementProblem(name2, prop, tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let hint = "";
    if (prop === "justifyItems" && layouts.has(tag)) hint = "; on a flex element center with items-center justify-center";
    else if (prop === "flexDirection" && tag === "scroll") hint = '; a <scroll> lays its children in a column: scroll sideways with overflow-x-auto and put a <view className="flex-row"> inside';
    else if (container.has(prop) && !layouts.has(tag)) hint = "; layout classes go on the element that holds it";
    else hint = appliesTo(prop);
    return `VIEW_CLASS_ELEMENT: ${name2} does not apply to <${tag}>${hint}`;
  }
  function appliesTo(prop) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const takers = Object.keys(elements).filter((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return elements[name2].style.includes(prop)});
    return takers.length && takers.length <= 3 ? `; it applies to ${takers.map((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `<${elements[name2].component ?? name2}>`}).join(", ")}` : "";
  }

  // src/style/gradient.js
  var directions = ["top", "right", "bottom", "left", "top-right", "bottom-right", "bottom-left", "top-left"];
  var geometry = { linear: ["direction", "angle"], radial: ["shape", "size", "radii", "at"], conic: ["from", "at"] };
  var sizes = ["closest-side", "closest-corner", "farthest-side", "farthest-corner"];
  var angle = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && Number.isFinite(value) && Math.abs(value) <= 36e3};
  function normalizeGradient(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return value;
    const invalid6 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw Error("VIEW_GRADIENT: invalid gradient");
    };
    if (!value || typeof value !== "object" || Array.isArray(value)) invalid6();
    const kind = value.kind ?? "linear";
    const keys2 = geometry[kind] ?? invalid6();
    const pair = (v, low2, high2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.isArray(v) && v.length === 2 && v.every((n) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof n === "number" && Number.isFinite(n) && n > low2 && n <= high2})};
    if (Object.keys(value).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["kind", "colorSpace", "stops", "layerSize", "layerPosition", ...keys2].includes(key)}) || value.layerSize !== void 0 && !pair(value.layerSize, 0, 16) || value.layerPosition !== void 0 && !pair(value.layerPosition, -16.0001, 16) || value.direction !== void 0 && !directions.includes(value.direction) || value.angle !== void 0 && !angle(value.angle) || value.direction !== void 0 && value.angle !== void 0 || value.from !== void 0 && !angle(value.from) || value.shape !== void 0 && !["circle", "ellipse"].includes(value.shape) || value.size !== void 0 && !sizes.includes(value.size) || value.radii !== void 0 && (value.size !== void 0 || value.shape !== void 0 || !Array.isArray(value.radii) || value.radii.length !== 2 || value.radii.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v !== "number" || !Number.isFinite(v) || v <= 0 || v > 16})) || value.at !== void 0 && (!Array.isArray(value.at) || value.at.length !== 2 || value.at.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v !== "number" || !Number.isFinite(v) || Math.abs(v) > 16})) || value.colorSpace !== void 0 && !["srgb", "oklab"].includes(value.colorSpace) || !Array.isArray(value.stops) || value.stops.length < 2 || value.stops.length > 16) invalid6();
    const [low, high] = kind === "linear" ? [-16, 16] : kind === "radial" ? [0, 16] : [0, 1];
    let previous = -Infinity;
    const stops = value.stops.map((stop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!stop || typeof stop !== "object" || Array.isArray(stop) || Object.keys(stop).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key !== "offset" && key !== "color"}) || typeof stop.offset !== "number" || !Number.isFinite(stop.offset) || stop.offset < low || stop.offset > high || stop.offset < previous) invalid6();
      previous = stop.offset;
      return { offset: stop.offset, color: lowerColor(stop.color, "a gradient stop", { current: false }) };
    });
    const result2 = kind === "linear" ? {} : { kind };
    for (const key of [...keys2, "layerSize", "layerPosition"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (value[key] !== void 0) result2[key] = Array.isArray(value[key]) ? [...value[key]] : value[key];}
    return { ...result2, colorSpace: value.colorSpace ?? "srgb", stops };
  }

  // src/style/font.js
  var genericFamilies = Object.freeze([
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "emoji",
    "math",
    "fangsong"
  ]);
  var GENERIC = new Set(genericFamilies);
  var genericWire = Object.freeze({
    "sans-serif": "sans",
    serif: "serif",
    monospace: "mono",
    "system-ui": "ui-sans",
    "ui-sans-serif": "ui-sans",
    "ui-serif": "ui-serif",
    "ui-monospace": "ui-mono",
    "ui-rounded": "ui-rounded",
    emoji: "sans",
    cursive: "serif",
    fantasy: "serif",
    math: "serif",
    fangsong: "serif"
  });
  var WIDE = /* @__PURE__ */ new Set(["inherit", "initial", "unset", "revert", "revert-layer", "default"]);
  var SYSTEM = /* @__PURE__ */ new Set(["caption", "icon", "menu", "message-box", "small-caption", "status-bar"]);
  var stretchKeywords = Object.freeze({
    "ultra-condensed": 50,
    "extra-condensed": 62.5,
    condensed: 75,
    "semi-condensed": 87.5,
    normal: 100,
    "semi-expanded": 112.5,
    expanded: 125,
    "extra-expanded": 150,
    "ultra-expanded": 200
  });
  var SIZE_KEYWORDS = { "xx-small": 3 / 5, "x-small": 3 / 4, small: 8 / 9, medium: 1, large: 6 / 5, "x-large": 3 / 2, "xx-large": 2, "xxx-large": 3 };
  var ABSOLUTE = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
  var RELATIVE = /* @__PURE__ */ new Set(["em", "rem", "%"]);
  var ANGLE2 = { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };
  var FAMILY_LIMIT = 4;
  var DEFAULT_OBLIQUE = 14;
  var Refusal2 = class extends Error {
    constructor(kind, message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(message);
      this.kind = kind;
    }
  };
  var invalid2 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw new Refusal2("invalid", message);
  };
  var unsupported2 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw new Refusal2("unsupported", message);
  };
  var refusal = (error, code = "VIEW_FONT") => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!(error instanceof Refusal2)) throw error;
    return { kind: error.kind, message: `${code}: ${error.message}` };
  };
  var dimension = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = /^([+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?)([a-z%]*)$/i.exec(text);
    return match && { value: Number(match[1]), unit: match[2].toLowerCase() };
  };
  function length(text, what, { unitless = false } = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parsed = dimension(text);
    if (!parsed) return void 0;
    const { value, unit } = parsed;
    if (value < 0) invalid2(`${what} cannot be negative: ${text}`);
    if (unit === "") {
      if (unitless) return { value, unit: "" };
      if (value === 0) return { value: 0, unit: "px" };
      invalid2(`${what} needs a unit: ${text}px`);
    }
    if (ABSOLUTE[unit]) return { value: round(value * ABSOLUTE[unit]), unit: "px" };
    if (RELATIVE.has(unit)) return { value, unit };
    unsupported2(`${what} in ${unit} is not supported; use px, pt, em, rem or %`);
  }
  function sizeOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const word2 = text.toLowerCase();
    if (SIZE_KEYWORDS[word2]) return { value: SIZE_KEYWORDS[word2], unit: "rem", keyword: word2 };
    if (word2 === "smaller") return { value: 1 / 1.2, unit: "em", keyword: word2 };
    if (word2 === "larger") return { value: 1.2, unit: "em", keyword: word2 };
    return length(text, "a font size");
  }
  function lineHeightOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (text.toLowerCase() === "normal") return "normal";
    const value = length(text, "a line height", { unitless: true });
    if (!value) invalid2(`'${text}' is not a line height; use normal, a number, a length or a percentage`);
    return value;
  }
  function weightOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const word2 = String(text).toLowerCase();
    if (word2 === "normal") return 400;
    if (word2 === "bold") return 700;
    if (word2 === "bolder" || word2 === "lighter") return word2;
    const parsed = typeof text === "number" ? { value: text, unit: "" } : dimension(word2);
    if (!parsed || parsed.unit) return void 0;
    if (!(parsed.value >= 1 && parsed.value <= 1e3)) invalid2(`font weight ${text} is outside 1-1000`);
    return parsed.value;
  }
  function angleOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parsed = dimension(text);
    if (!parsed || !ANGLE2[parsed.unit]) return void 0;
    const degrees = parsed.value * ANGLE2[parsed.unit];
    if (degrees < -90 || degrees > 90) invalid2(`an oblique angle is -90deg to 90deg, not ${text}`);
    return round(degrees);
  }
  function stretchOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const word2 = text.toLowerCase();
    if (word2 in stretchKeywords) return stretchKeywords[word2];
    const parsed = dimension(word2);
    if (!parsed || parsed.unit !== "%") return void 0;
    if (parsed.value < 0) invalid2(`font stretch cannot be negative: ${text}`);
    return parsed.value;
  }
  var IDENT = /^-?(?:[a-zA-Z_\u0080-\uffff]|\\.)(?:[\w\u0080-\uffff-]|\\.)*$/;
  function familiesOf(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entries2 = [];
    let i = 0;
    const source3 = text.trim();
    if (!source3) invalid2("a font needs a family, such as sans-serif");
    while (i <= source3.length) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      while (/\s/.test(source3[i] ?? "")) {if(__lx_load(__lx_abort,0))throw __lx_abort;i++;}
      let entry;
      if (source3[i] === '"' || source3[i] === "'") {
        const quote2 = source3[i];
        let end3 = i + 1, name2 = "";
        while (end3 < source3.length && source3[end3] !== quote2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (source3[end3] === "\\") end3++;
          name2 += source3[end3++] ?? "";
        }
        if (end3 >= source3.length) invalid2("an unclosed quote in the font family");
        if (!name2) invalid2("an empty font family name");
        entry = { name: name2, generic: false, quoted: true };
        i = end3 + 1;
        while (/\s/.test(source3[i] ?? "")) {if(__lx_load(__lx_abort,0))throw __lx_abort;i++;}
      } else {
        const end3 = source3.indexOf(",", i);
        const words3 = source3.slice(i, end3 < 0 ? source3.length : end3).trim().split(/\s+/).filter(Boolean);
        if (!words3.length) invalid2("an empty entry in the font family list");
        for (const word2 of words3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (!IDENT.test(word2)) invalid2(`'${word2}' is not a family name; quote it, as in "${words3.join(" ")}"`);
          if (WIDE.has(word2.toLowerCase())) invalid2(`'${word2}' cannot be a family name; quote it to mean a font`);
        }
        const lower = words3[0].toLowerCase();
        entry = words3.length === 1 && GENERIC.has(lower) ? { name: lower, generic: true } : { name: words3.join(" "), generic: false };
        i = end3 < 0 ? source3.length : end3;
      }
      entries2.push(entry);
      if (i >= source3.length) break;
      if (source3[i] !== ",") invalid2(`expected ',' between font families`);
      i++;
      if (i >= source3.length || !source3.slice(i).trim()) invalid2("a trailing comma in the font family list");
    }
    if (entries2.length > FAMILY_LIMIT) unsupported2(`a font family list takes up to ${FAMILY_LIMIT} entries`);
    return entries2;
  }
  function styleOf(words3, at) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const word2 = words3[at].toLowerCase();
    if (word2 === "italic" || word2 === "normal") return { style: word2, used: 1 };
    if (word2 !== "oblique") return void 0;
    const angle2 = words3[at + 1] !== void 0 ? angleOf(words3[at + 1]) : void 0;
    return { style: "oblique", obliqueAngle: angle2 ?? DEFAULT_OBLIQUE, used: angle2 === void 0 ? 1 : 2 };
  }
  var CACHE_SIZE2 = 256;
  var cache2 = /* @__PURE__ */ new Map();
  var remember2 = (text, result2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.freeze(result2);
    result2.families?.forEach(Object.freeze);
    if (result2.families) Object.freeze(result2.families);
    if (result2.size) Object.freeze(result2.size);
    if (typeof result2.lineHeight === "object") Object.freeze(result2.lineHeight);
    if (cache2.size >= CACHE_SIZE2) cache2.delete(cache2.keys().next().value);
    cache2.set(text, result2);
    return result2;
  };
  function parseFont(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof text !== "string") return { kind: "invalid", message: `VIEW_FONT: a font is a string, not ${typeof text}` };
    const hit = cache2.get(text);
    if (hit) return hit;
    let result2;
    try {
      result2 = shorthand(text);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      result2 = refusal(error);
    }
    return remember2(text, result2);
  }
  function shorthand(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const source3 = text.trim();
    const single = source3.toLowerCase();
    if (SYSTEM.has(single)) unsupported2(`the system font '${single}' differs per platform; write a size and family, as in 13px system-ui`);
    if (WIDE.has(single)) invalid2(`'${single}' is not a font`);
    const head = /^[^"',]*/.exec(source3)[0];
    const words3 = head.split(/\s+|(?=\/)|(?<=\/)/).filter(Boolean);
    const font = { kind: "font", style: "normal", variantCaps: "normal", weight: 400, stretch: 100, size: void 0, lineHeight: "normal", families: void 0 };
    const seen = /* @__PURE__ */ new Set();
    let at = 0, normals = 0;
    const once = (slot2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (seen.has(slot2)) invalid2(`the font ${slot2} is given twice`);
      seen.add(slot2);
    };
    for (; at < words3.length; at++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const word2 = words3[at], lower = word2.toLowerCase();
      if (lower === "normal") {
        normals++;
        continue;
      }
      const style2 = styleOf(words3, at);
      if (style2) {
        once("style");
        font.style = style2.style;
        if (style2.obliqueAngle !== void 0) font.obliqueAngle = style2.obliqueAngle;
        at += style2.used - 1;
        continue;
      }
      if (lower === "small-caps") {
        once("variant");
        font.variantCaps = "small-caps";
        continue;
      }
      if (["all-small-caps", "petite-caps", "all-petite-caps", "unicase", "titling-caps"].includes(lower))
        invalid2(`the font shorthand takes small-caps only; set fontVariantCaps: '${lower}' separately`);
      if (lower in stretchKeywords) {
        once("stretch");
        font.stretch = stretchKeywords[lower];
        continue;
      }
      const weight = /^(bold|bolder|lighter)$/.test(lower) || /^[+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?$/.test(word2) && word2 !== "0" ? weightOf(word2) : void 0;
      if (weight !== void 0) {
        once("weight");
        font.weight = weight;
        continue;
      }
      break;
    }
    if (seen.size + normals > 4) invalid2("the font shorthand takes at most four style, variant, weight and stretch values");
    const sizeWord = words3[at];
    if (sizeWord === void 0) invalid2(`a font needs a size and a family, as in 16px ${source3 || "sans-serif"}`);
    const size = sizeOf(sizeWord);
    if (!size) invalid2(`'${sizeWord}' is not a font size; a font is [style] [weight] <size> <family>, as in 16px ${sizeWord}`);
    font.size = size;
    at++;
    if (words3[at] === "/") {
      if (words3[at + 1] === void 0) invalid2("a line height follows the /");
      font.lineHeight = lineHeightOf(words3[at + 1]);
      at += 2;
    }
    const consumed = words3.slice(0, at);
    let index = 0;
    for (const word2 of consumed) {if(__lx_load(__lx_abort,0))throw __lx_abort;index = source3.indexOf(word2, index) + word2.length;}
    font.families = familiesOf(source3.slice(index));
    if (!/^\s/.test(source3.slice(index)) && !/^["']/.test(source3.slice(index))) invalid2("a space separates the font size from the family");
    return font;
  }
  var LONGHANDS = {
    fontStyle(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const words3 = String(value).trim().split(/\s+/);
      const style2 = styleOf(words3, 0);
      if (!style2 || style2.used !== words3.length) invalid2(`fontStyle takes normal, italic or oblique [angle], not ${JSON.stringify(value)}`);
      return style2.style === "oblique" ? { style: "oblique", obliqueAngle: style2.obliqueAngle } : { style: style2.style };
    },
    fontVariantCaps(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const word2 = String(value).trim().toLowerCase();
      if (word2 === "normal" || word2 === "small-caps" || word2 === "all-small-caps") return word2;
      if (["petite-caps", "all-petite-caps", "unicase", "titling-caps"].includes(word2)) unsupported2(`fontVariantCaps '${word2}' is not supported; use small-caps or all-small-caps`);
      invalid2(`fontVariantCaps takes normal, small-caps or all-small-caps, not ${JSON.stringify(value)}`);
    },
    fontWeight(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const weight = typeof value === "number" || typeof value === "string" ? weightOf(typeof value === "string" ? value.trim() : value) : void 0;
      if (weight === void 0) invalid2(`fontWeight takes 1-1000, normal, bold, bolder or lighter, not ${JSON.stringify(value)}`);
      return weight;
    },
    fontStretch(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const stretch = typeof value === "string" ? stretchOf(value.trim()) : void 0;
      if (stretch === void 0) invalid2(`fontStretch takes a percentage or a keyword such as condensed, not ${JSON.stringify(value)}`);
      return stretch;
    },
    fontSize(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof value === "number") {
        if (!(value >= 0) || !Number.isFinite(value)) invalid2(`fontSize must be a non-negative number of px, not ${value}`);
        return { value, unit: "px" };
      }
      const size = typeof value === "string" ? sizeOf(value.trim()) : void 0;
      if (!size) invalid2(`fontSize takes px, pt, em, rem, % or a keyword such as large, not ${JSON.stringify(value)}`);
      return size;
    },
    lineHeight(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof value === "number") {
        if (!(value >= 0) || !Number.isFinite(value)) invalid2(`lineHeight must be a non-negative number, not ${value}`);
        return { value, unit: "" };
      }
      return lineHeightOf(String(value).trim());
    },
    fontFamily(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof value !== "string") invalid2("fontFamily is a string");
      return familiesOf(value);
    }
  };
  function parseFontLonghand(property, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parse = LONGHANDS[property];
    if (!parse) return { kind: "invalid", message: `VIEW_FONT: ${property} is not a font property` };
    try {
      return { kind: "value", value: parse(value) };
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return refusal(error, "VIEW_FONT");
    }
  }
  function resolveWeight(weight, parent = 400) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (weight === "bolder") return parent < 350 ? 400 : parent < 550 ? 700 : parent < 900 ? 900 : parent;
    if (weight === "lighter") return parent < 100 ? parent : parent < 550 ? 100 : parent < 750 ? 400 : 700;
    return weight;
  }
  function resolveSize(size, emPx, remPx = 16) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return size.unit === "px" ? size.value : size.unit === "rem" ? size.value * remPx : size.unit === "%" ? size.value / 100 * emPx : size.value * emPx;
  }
  function round(n) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return Math.round(n * 1e4) / 1e4;
  }
  var quote = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `"${name2.replace(/(["\\])/g, "\\$1")}"`};
  var sizeText = (size) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return size.keyword ?? `${round(size.value)}${size.unit}`};
  function serializeFont(font, { lineHeight = true, emPx, remPx = 16, parentWeight } = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parts2 = [];
    if (font.style === "italic") parts2.push("italic");
    if (font.style === "oblique") parts2.push(font.obliqueAngle === DEFAULT_OBLIQUE ? "oblique" : `oblique ${font.obliqueAngle}deg`);
    if (font.variantCaps === "small-caps") parts2.push("small-caps");
    const weight = parentWeight === void 0 ? font.weight : resolveWeight(font.weight, parentWeight);
    if (weight !== 400) parts2.push(weight === 700 ? "bold" : String(weight));
    if (font.stretch !== 100) {
      const keyword = Object.keys(stretchKeywords).find((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return stretchKeywords[name2] === font.stretch});
      parts2.push(keyword ?? `${font.stretch}%`);
    }
    let size = emPx === void 0 ? sizeText(font.size) : `${round(resolveSize(font.size, emPx, remPx))}px`;
    if (lineHeight && font.lineHeight !== "normal") size += `/${round(font.lineHeight.value)}${font.lineHeight.unit}`;
    parts2.push(size);
    parts2.push(font.families.map((family2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return family2.quoted || !family2.generic && GENERIC.has(family2.name.toLowerCase()) ? quote(family2.name) : family2.name}).join(", "));
    return parts2.join(" ");
  }

  // src/style/lower.js
  var finite = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && Number.isFinite(value)};
  var percent = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "string" && /^(?:\d+(?:\.\d+)?|\.\d+)%$/.test(value) ? Number(value.slice(0, -1)) : void 0};
  var shorthand2 = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.isArray(style[name2]?.wire)};
  var logical = {
    margin: ["marginInlineStart", "marginInlineEnd"],
    padding: ["paddingInlineStart", "paddingInlineEnd"],
    inset: ["insetInlineStart", "insetInlineEnd"],
    marginInline: ["marginLeft", "marginRight"],
    paddingInline: ["paddingLeft", "paddingRight"],
    insetInline: ["left", "right"],
    borderWidth: ["borderInlineStartWidth", "borderInlineEndWidth"],
    borderRadius: ["borderStartStartRadius", "borderStartEndRadius", "borderEndStartRadius", "borderEndEndRadius"]
  };
  var longhands = Object.fromEntries(Object.entries(style).filter(([name2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return shorthand2(name2)}).map(([name2, entry]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [name2, [...Object.keys(style).filter((other) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !shorthand2(other) && entry.wire.includes(style[other].wire)}), ...logical[name2] ?? []]]}));
  var sides = [
    ["marginInlineStart", "marginLeft", "marginRight"],
    ["marginInlineEnd", "marginRight", "marginLeft"],
    ["paddingInlineStart", "paddingLeft", "paddingRight"],
    ["paddingInlineEnd", "paddingRight", "paddingLeft"],
    ["insetInlineStart", "left", "right"],
    ["insetInlineEnd", "right", "left"],
    ["borderInlineStartWidth", "borderLeftWidth", "borderRightWidth"],
    ["borderInlineEndWidth", "borderRightWidth", "borderLeftWidth"],
    ["borderStartStartRadius", "borderTopLeftRadius", "borderTopRightRadius"],
    ["borderStartEndRadius", "borderTopRightRadius", "borderTopLeftRadius"],
    ["borderEndStartRadius", "borderBottomLeftRadius", "borderBottomRightRadius"],
    ["borderEndEndRadius", "borderBottomRightRadius", "borderBottomLeftRadius"]
  ];
  var aliases = (direction) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const map = {};
    for (const [flow, ltr, rtl] of sides) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const physical = direction === "rtl" ? rtl : ltr;
      (map[flow] ?? (map[flow] = [])).push(physical);
      (map[physical] ?? (map[physical] = [])).push(flow);
    }
    return map;
  };
  var aliasesByDirection = { ltr: aliases("ltr"), rtl: aliases("rtl") };
  function resetLonghands(result2, layer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const name2 of Object.keys(layer))
      {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const longhand of longhands[name2] ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!(longhand in layer)) delete result2[longhand];}}
  }
  function mergeStyle(direction, ...layers) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = {};
    const alias = aliasesByDirection[direction] ?? aliasesByDirection.ltr;
    for (const layer of layers) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!layer) continue;
      for (const name2 of Object.keys(layer)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        for (const longhand of longhands[name2] ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!(longhand in layer)) delete result2[longhand];}
        for (const other of alias[name2] ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!(other in layer)) delete result2[other];}
      }
      Object.assign(result2, layer);
    }
    return result2;
  }
  function admitStyle(tag, style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const accepted = kindOf(tag).style;
    for (const name2 of Object.keys(style2)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!has(style, name2)) throw Error(`VIEW_STYLE: unknown style property ${name2}`);
      if (!accepted.includes(name2)) throw Error(`VIEW_STYLE: ${name2} is not supported on <${tag}>${appliesTo(name2)}`);
    }
  }
  function invalid3(name2, value, takes) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let got;
    if (typeof value === "number") got = String(value);
    else {
      try {
        got = (JSON.stringify(value) ?? typeof value).slice(0, 40);
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
        got = typeof value;
      }
    }
    throw Error(`VIEW_STYLE_VALUE: ${name2} takes ${takes}; got ${got}`);
  }
  var isStep = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.isArray(value) && value.length === 3 && Number.isInteger(value[0]) && scales[value[0]] !== void 0 && finite(value[1]) && finite(value[2])};
  var fold = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isStep(value) && finite(scaleDefaults[value[0]]) ? value[1] * scaleDefaults[value[0]] + value[2] : value};
  var times = (value, factor) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isStep(value) ? [value[0], value[1] * factor, value[2] * factor] : value * factor};
  function length2(name2, value, { signed: signed2 = false, max = limits.styleNumber, clamp: clamp2 = max === limits.styleNumber } = {}, warn6) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (isStep(value)) {
      if (!signed2 && value[1] < 0 && value[2] <= 0) invalid3(name2, value, "a step that resolves to 0 or more");
      return value;
    }
    const min = signed2 ? -max : 0;
    if (!finite(value)) invalid3(name2, value, `a number from ${min} to ${max}`);
    if (value > max || value < min) {
      if (!clamp2) invalid3(name2, value, `a number from ${min} to ${max}`);
      const bound = value < min ? min : max;
      warn6?.(name2, `VIEW_STYLE_VALUE: ${name2} takes a number from ${min} to ${max}; got ${value}; clamped to ${bound}`);
      return bound;
    }
    return value;
  }
  function dimension2(name2, value, env, out, key, warn6) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const ch = typeof value === "string" && value.match(/^(\d+(?:\.\d+)?)ch$/);
    if (ch) {
      if (!["width", "minWidth", "maxWidth"].includes(key)) invalid3(name2, value, "points, a percentage or vw/vh; ch sizes widths only");
      out[`${key}Ch`] = length2(name2, Number(ch[1]), { max: 4096 }, warn6);
      return;
    }
    const viewport = typeof value === "string" && value.match(/^(\d+(?:\.\d+)?)(vw|vh)$/);
    if (viewport) {
      const insets = env?.insets ?? {}, keyboard = env?.keyboard?.height ?? 0;
      const extent = viewport[2] === "vw" ? env?.viewport?.width - (insets.left ?? 0) - (insets.right ?? 0) : env?.viewport?.height - (insets.top ?? 0) - Math.max(insets.bottom ?? 0, keyboard);
      if (!finite(extent)) invalid3(name2, value, "vw/vh only once the page has a viewport");
      out[key] = length2(name2, extent * Number(viewport[1]) / 100, void 0, warn6);
    } else if (percent(value) !== void 0) out[`${key}Percent`] = length2(name2, percent(value), void 0, warn6);
    else if (value === "auto" && key === "height") out.heightAuto = 1;
    else if (value === "auto" && key === "width") {
    } else if (["fit-content", "max-content", "min-content"].includes(value) && ["width", "height", "minWidth", "minHeight", "maxWidth", "maxHeight"].includes(key)) out[`${key}Keyword`] = value;
    else out[key] = length2(name2, value, void 0, warn6);
  }
  var alignment = { "flex-start": "start", "flex-end": "end" };
  var justification = { "flex-start": "start", "flex-end": "end", "space-between": "between", "space-around": "around", "space-evenly": "evenly" };
  var safeBits = { justify: 1, align: 2, alignSelf: 4, alignContent: 8, justifyItems: 16, justifySelf: 32 };
  function aligned(name2, key, value, names, safe) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "string" && value.startsWith("safe ")) {
      value = value.slice(5);
      if (!["center", "end", "flex-end"].includes(value)) invalid3(name2, `safe ${value}`, "safe center, safe end or safe flex-end");
      safe.bits |= safeBits[key];
    }
    return option(name2, key, names[value] ?? value);
  }
  function option(name2, key, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!fieldOptions[key]?.includes(value)) invalid3(name2, value, `one of ${fieldOptions[key]?.join(", ")}`);
    return value;
  }
  var fontValue = (name2, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parsed = parseFontLonghand(name2, value);
    if (parsed.kind !== "value") throw Error(parsed.message.replace(/^VIEW_FONT: /, `VIEW_FONT: ${name2}: `));
    return parsed.value;
  };
  function family(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const families = fontValue("fontFamily", value);
    const faces = [];
    let generic;
    for (const entry of families) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (entry.generic) {
        generic = genericWire[entry.name];
        break;
      }
      if (!declaredFamily(entry.name)) dropValue(`VIEW_FONT: ${entry.name} is not declared with @font-face; ${name2} skipped it`);
      else if (!faces.includes(entry.name)) faces.push(entry.name);
    }
    return [...faces, generic ?? "sans"].join(",");
  }
  function fontLonghands(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const font = parseFont(value);
    if (font.kind !== "font") throw Error(font.message.replace(/^VIEW_FONT: /, "VIEW_FONT: font: "));
    const measure = ({ value: value2, unit, keyword }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keyword ?? (unit === "" ? value2 : `${value2}${unit}`)};
    return {
      fontStyle: font.style === "oblique" ? `oblique ${font.obliqueAngle}deg` : font.style,
      fontVariantCaps: font.variantCaps,
      fontWeight: font.weight,
      fontStretch: `${font.stretch}%`,
      fontSize: measure(font.size),
      lineHeight: font.lineHeight === "normal" ? "normal" : measure(font.lineHeight),
      fontFamily: font.families.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.generic ? entry.name : JSON.stringify(entry.name)}).join(", ")
    };
  }
  function fontSizeOf(value, parent, warn6) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (isStep(value) || typeof value === "number") {
      if (!isStep(value) && finite(value) && value <= 0) invalid3("fontSize", value, "a number above 0");
      return length2("fontSize", value, void 0, warn6);
    }
    const size = fontValue("fontSize", value);
    const lowered2 = size.unit === "px" ? size.value : size.unit === "rem" ? size.value * 16 : times(parent, size.unit === "%" ? size.value / 100 : size.value);
    if (!isStep(lowered2) && !(lowered2 > 0)) invalid3("fontSize", value, "a size above 0");
    return length2("fontSize", lowered2, void 0, warn6);
  }
  function backdrop(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return [0, 1];
    const match = typeof value === "string" && value.trim().match(/^(?:blur\((\d+(?:\.\d+)?)px\))?\s*(?:saturate\((\d+(?:\.\d+)?)(%?)\))?$/);
    if (!match || match[1] === void 0 && match[2] === void 0) invalid3(name2, value, "none, blur(<px>) and/or saturate(<n>)");
    const blur = match[1] === void 0 ? 0 : Number(match[1]);
    const saturation = match[2] === void 0 ? 1 : Number(match[2]) / (match[3] ? 100 : 1);
    if (blur > 64 || saturation > 16) invalid3(name2, value, "a blur up to 64px and a saturation up to 16");
    return [blur, saturation];
  }
  function tracks(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "string" || value.length > 1024 || !/^[a-z0-9\s().,%-]+$/.test(value)) invalid3(name2, value, "a track list such as repeat(3, 1fr) or 120px 1fr");
    return value.trim().replace(/\s+/g, " ");
  }
  function gridEdge(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const text = typeof value === "number" ? String(value) : typeof value === "string" ? value.trim().replace(/\s+/g, " ") : "";
    if (!/^(?:auto|-?[1-9]\d?|span [1-9]\d?)$/.test(text)) invalid3(name2, value, "auto, a line from -99 to 99 (not 0), or span 1 to 99");
    return text;
  }
  function gridLine(name2, value, lines) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const axis = name2.startsWith("gridColumn") ? "Column" : "Row";
    const line = lines[axis] ?? (lines[axis] = {});
    if (name2.endsWith("Start")) line.start = gridEdge(name2, value);
    else if (name2.endsWith("End")) line.end = gridEdge(name2, value);
    else {
      const parts2 = String(value).split("/");
      if (parts2.length > 2) invalid3(name2, value, "start / end");
      line.shorthand = [gridEdge(name2, parts2[0]), parts2[1] === void 0 ? "auto" : gridEdge(name2, parts2[1])];
    }
  }
  var translateLength = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finite(value) ? Math.abs(value) <= limits.styleNumber : typeof value === "string" && /^-?(?:\d+(?:\.\d+)?|\.\d+)%$/.test(value) && Math.abs(parseFloat(value)) <= 1e3};
  function transformPart(name2, value, out) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const pair = (check2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const parts2 = Array.isArray(value) ? value : [value, name2 === "scale" ? value : 0];
      if (parts2.length !== 2 || !parts2.every(check2)) invalid3(name2, value, name2 === "scale" ? "a factor or [x, y], each up to 1000" : `points or a percentage, or [x, y] of them, up to ${limits.styleNumber} points or 1000%`);
      return [...parts2];
    };
    if (name2 === "translate") out.translate = pair(translateLength);
    else if (name2 === "scale") out.scale = pair((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finite(v) && Math.abs(v) <= 1e3});
    else if (name2 === "rotate") {
      if (!finite(value) || Math.abs(value) > 36e3) invalid3(name2, value, "degrees from -36000 to 36000");
      out.rotate = value;
    } else {
      if (!Array.isArray(value) || value.length !== 2 || !value.every((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finite(v) && Math.abs(v) <= 16})) invalid3(name2, value, "[x, y] as box fractions from -16 to 16");
      out.origin = [...value];
    }
  }
  var numericGroups = [["ordinal"], ["slashed-zero"], ["lining-nums", "oldstyle-nums"], ["proportional-nums", "tabular-nums"], ["diagonal-fractions", "stacked-fractions"]];
  function numericVariant(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "normal") return value;
    const tokens2 = typeof value === "string" ? value.trim().split(/\s+/) : [];
    const picked = numericGroups.map((group) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return tokens2.filter((token2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return group.includes(token2)})});
    if (!tokens2.length || picked.some((group) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return group.length > 1}) || picked.flat().length !== tokens2.length) invalid3(name2, value, `normal, or at most one of each of ${numericGroups.map((group) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return group.join("/")}).join(", ")}`);
    return picked.flat().join(" ");
  }
  function maskValue(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return void 0;
    const fail4 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return invalid3("maskImage", value, "'none' or 1..4 layers of { to: 'top'|'bottom'|'left'|'right', stops: 2..16 { alpha: 0..1, offset | px } }")};
    const position = (stop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return stop.offset !== void 0 !== (stop.px !== void 0) && (stop.offset === void 0 || finite(stop.offset) && Math.abs(stop.offset) <= 16) && (stop.px === void 0 || finite(stop.px) && Math.abs(stop.px) <= limits.styleNumber)};
    if (!Array.isArray(value) || !value.length || value.length > 4 || value.some((layer) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !layer || !["top", "bottom", "left", "right"].includes(layer.to) || Object.keys(layer).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["to", "stops"].includes(key)}) || !Array.isArray(layer.stops) || layer.stops.length < 2 || layer.stops.length > 16 || layer.stops.some((stop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !stop || Object.keys(stop).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["alpha", "offset", "px"].includes(key)}) || !finite(stop.alpha) || stop.alpha < 0 || stop.alpha > 1 || !position(stop)})})) fail4();
    return value.map(({ to, stops }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ to, stops: stops.map(({ alpha, offset, px }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return offset === void 0 ? { px, alpha } : { offset, alpha }}) })});
  }
  function transitionValue(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === "none") return void 0;
    const fail4 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return invalid3("transition", value, `'none' or { properties: 1..${options["transition-property"].length} of ${options["transition-property"].join("|")}, durationMs: 1..${limits.transitionMs} or duration step, delayMs?: 0..${limits.transitionMs}, easing?: 'linear'|'step-end'|[x1,y1,x2,y2]|{ spring: 0..0.9 }|ease step }`)};
    if (!value || typeof value !== "object" || Object.keys(value).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["properties", "durationMs", "delayMs", "easing"].includes(key)})) fail4();
    const { properties, delayMs = 0 } = value;
    let { durationMs, easing = [0.4, 0, 0.2, 1] } = value;
    const step2 = (ref, family2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return isStep(ref) && scales[ref[0]].family === family2 && ref[1] === 1 && ref[2] === 0};
    const durationStep = step2(durationMs, "duration"), easingStep = step2(easing, "ease");
    if (durationStep) durationMs = 1;
    if (easingStep) easing = "linear";
    if (!Array.isArray(properties) || !properties.length || properties.length > options["transition-property"].length || new Set(properties).size !== properties.length || properties.some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !options["transition-property"].includes(name2)}) || !finite(durationMs) || durationMs <= 0 || durationMs > limits.transitionMs || !finite(delayMs) || delayMs < 0 || delayMs > limits.transitionMs || !(easing === "linear" || easing === "step-end" || Array.isArray(easing) && easing.length === 4 && easing.every(finite) || easing && typeof easing === "object" && Object.keys(easing).join() === "spring" && finite(easing.spring) && easing.spring >= 0 && easing.spring <= 0.9)) fail4();
    return { properties, durationMs: durationStep ? value.durationMs : durationMs, delayMs, easing: easingStep ? value.easing : easing };
  }
  function animation(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === null) return void 0;
    if (!value || typeof value !== "object" || Array.isArray(value)) throw Error("VIEW_ANIMATION: expected definition");
    const encoded = JSON.stringify(value, (_, item) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof item === "number" && !Number.isFinite(item) || ["undefined", "function", "symbol", "bigint"].includes(typeof item))
        throw Error("VIEW_ANIMATION: invalid payload value");
      return item;
    });
    if (utf8Bytes(encoded, 32768) > 32768) throw Error("VIEW_ANIMATION: wire budget exceeded");
    return JSON.parse(encoded);
  }
  function objectPosition(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parts2 = typeof value === "string" ? value.trim().split(/\s+/) : [];
    const horizontal = { left: 0, right: 1 }, vertical = { top: 0, bottom: 1 };
    const fraction = (part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (part === "center") return 0.5;
      const match = /^(-?(?:\d*\.)?\d+)%$/.exec(part);
      if (!match || Math.abs(Number(match[1])) > 1600) invalid3("objectPosition", part, "center, left/right/top/bottom or a percentage up to 1600%");
      return Number(match[1]) / 100;
    };
    if (parts2.length === 1) {
      const [part] = parts2;
      return part in vertical ? [0.5, vertical[part]] : [part in horizontal ? horizontal[part] : fraction(part), 0.5];
    }
    if (parts2.length !== 2) invalid3("objectPosition", value, "one or two positions");
    let [x, y] = parts2;
    if (x in vertical || y in horizontal) [x, y] = [y, x];
    if (x in vertical || y in horizontal) invalid3("objectPosition", value, "one horizontal and one vertical position");
    return [x in horizontal ? horizontal[x] : fraction(x), y in vertical ? vertical[y] : fraction(y)];
  }
  var refusable = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return /^VIEW_(?:STYLE_VALUE|COLOR|FONT|SHADOW|GRADIENT):/.test(error?.message ?? "")};
  var refusedRing = { inner: { width: 2, color: "#ff3b30" } };
  function lowerStyle(tag, style2, env, inherited2 = { fontSize: 14 }, warn6, refuse) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    admitStyle(tag, style2);
    const out = {};
    const refused3 = /* @__PURE__ */ new Set();
    const attempt = (name2, lower) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      try {
        lower();
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!refuse || !refusable(error)) throw error;
        refused3.add(name2);
        refuse(name2, error.message);
      }
    };
    if (style2.font !== void 0) attempt("font", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const longhands2 = fontLonghands(style2.font);
      const expanded = { ...style2 };
      delete expanded.font;
      const accepted = kindOf(tag).style;
      for (const longhand in longhands2) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (style2[longhand] === void 0 && accepted.includes(longhand)) expanded[longhand] = longhands2[longhand];}
      style2 = expanded;
    });
    if (style2.font !== void 0) {
      style2 = { ...style2 };
      delete style2.font;
    }
    let fontSize = inherited2.fontSize;
    if (style2.fontSize !== void 0) attempt("fontSize", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      fontSize = fontSizeOf(style2.fontSize, inherited2.fontSize, warn6);
    });
    let fontWeight = inherited2.fontWeight;
    let lineHeight = inherited2.lineHeight;
    const transform = {}, lines = {}, safe = { bits: 0 };
    const names = Object.keys(style2).sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Number(shorthand2(b)) - Number(shorthand2(a))});
    for (const name2 of names) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (refused3.has(name2)) continue;
      attempt(name2, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return lowerProperty(name2)});
    }
    function lowerProperty(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = style2[name2], entry = style[name2], key = entry.wire;
      switch (entry.lower) {
        case "dimension":
          dimension2(name2, value, env, out, key, warn6);
          break;
        case "margin": {
          const lowered2 = value === "auto" ? value : length2(name2, value, { signed: true }, warn6);
          for (const side2 of [key].flat()) {if(__lx_load(__lx_abort,0))throw __lx_abort;out[side2] = lowered2;}
          break;
        }
        case "inset": {
          const pct = percent(value);
          let lowered2 = value;
          if (value !== "anchor(center)") {
            const clamped = length2(name2, pct !== void 0 ? pct : value, { signed: true }, warn6);
            lowered2 = pct !== void 0 ? `${clamped}%` : clamped;
          }
          for (const side2 of [key].flat()) {if(__lx_load(__lx_abort,0))throw __lx_abort;out[side2] = lowered2;}
          break;
        }
        case "length": {
          const lowered2 = length2(name2, value, void 0, warn6);
          for (const side2 of [key].flat()) {if(__lx_load(__lx_abort,0))throw __lx_abort;out[side2] = lowered2;}
          break;
        }
        case "z-index":
          if (!Number.isInteger(value) || Math.abs(value) > 1e4) invalid3(name2, value, "a whole number from -10000 to 10000");
          out[key] = value;
          break;
        case "text-scale-max":
          if (!finite(value) || value < 1 || value > 10) invalid3(name2, value, "a number from 1 to 10");
          out[key] = value;
          break;
        case "grid-template":
          if (Number.isInteger(value) && value >= 1 && value <= limits.gridTracks) out[key] = `repeat(${value}, minmax(0, 1fr))`;
          else out[key] = tracks(name2, value);
          break;
        case "grid-auto":
          out[key] = tracks(name2, value);
          break;
        case "grid-flow":
          out[key] = option(name2, key, typeof value === "string" ? value.trim().replace(/\s+/, "-") : value);
          break;
        case "grid-line":
          gridLine(name2, value, lines);
          break;
        case "order":
          if (!Number.isInteger(value) || Math.abs(value) > 1e4) invalid3(name2, value, "a whole number from -10000 to 10000");
          out[key] = value;
          break;
        case "align-content":
          out[key] = aligned(name2, key, value, justification, safe);
          break;
        case "line-clamp":
          if (!Number.isInteger(value) || value < 1 || value > 1024) invalid3(name2, value, "a whole number of lines from 1 to 1024");
          out[key] = value;
          break;
        case "number":
          out[key] = length2(name2, value, void 0, warn6);
          break;
        case "opacity":
          if (!finite(value) || value < 0 || value > 1) invalid3(name2, value, "a number from 0 to 1");
          out[key] = value;
          break;
        case "font-size":
          out[key] = fontSize;
          break;
        case "font-weight":
          fontWeight = out[key] = resolveWeight(fontValue(name2, value), inherited2.fontWeight ?? 400);
          break;
        case "font-style": {
          const slant = fontValue(name2, value);
          out[key] = slant.style === "oblique" ? `oblique ${slant.obliqueAngle}` : slant.style;
          break;
        }
        case "font-stretch": {
          const stretch = fontValue(name2, value);
          out[key] = Math.min(200, Math.max(50, stretch));
          break;
        }
        case "font-variant-caps":
          out[key] = fontValue(name2, value);
          break;
        case "color": {
          out[key] = lowerColor(value, name2);
          break;
        }
        case "gradient":
          out[key] = normalizeGradient(value);
          break;
        case "shadow":
          out[key] = normalizeShadows(value);
          break;
        case "ring":
          out[key] = normalizeRing(value);
          break;
        case "backdrop":
          [out[key[0]], out[key[1]]] = backdrop(name2, value);
          break;
        case "animation": {
          const lowered2 = animation(value);
          if (lowered2 !== void 0) out[key] = lowered2;
          break;
        }
        case "transform":
          transformPart(name2, value, transform);
          break;
        case "transition": {
          const lowered2 = transitionValue(value);
          if (lowered2 !== void 0) out[key] = lowered2;
          break;
        }
        case "mask": {
          const lowered2 = maskValue(value);
          if (lowered2 !== void 0) out[key] = lowered2;
          break;
        }
        case "filter": {
          if (value === "none") {
            out[key] = 0;
            break;
          }
          const blur = typeof value === "string" && value.trim().match(/^blur\((\d+(?:\.\d+)?)px\)$/);
          if (!blur || Number(blur[1]) > 64) invalid3(name2, value, "none or blur(<px>) up to 64px");
          out[key] = Number(blur[1]);
          break;
        }
        case "aspect-ratio":
          if (value === "auto") break;
          if (!finite(value) || value <= 0 || value > 1e4) invalid3(name2, value, "auto or a ratio above 0 up to 10000");
          out[key] = value;
          break;
        case "font-variant-numeric":
          out[key] = numericVariant(name2, value);
          break;
        case "basis": {
          if (value === "auto") {
            out[key] = value;
            break;
          }
          const pct = percent(value);
          const clamped = length2(name2, pct !== void 0 ? pct : value, void 0, warn6);
          out[key] = pct !== void 0 ? `${clamped}%` : clamped;
          break;
        }
        case "snap-type": {
          const axis = String(value).trim().split(/\s+/)[0];
          out[key] = option(name2, key, axis);
          break;
        }
        case "option":
          if (name2 === "userSelect" && ["input", "textarea"].includes(tag)) throw Error("VIEW_STYLE: editors select their text already; userSelect is for static text");
          out[key] = option(name2, key, value);
          break;
        case "alignment":
          out[key] = aligned(name2, key, value, alignment, safe);
          break;
        case "justification":
          out[key] = aligned(name2, key, value, justification, safe);
          break;
        case "family":
          out[key] = family(name2, value);
          break;
        case "line-height":
          if (isStep(value)) lineHeight = value;
          else if (typeof value === "string" && value.trim().toLowerCase() === "normal") lineHeight = "normal";
          else if (typeof value === "string") {
            const height = fontValue(name2, value);
            if (height.unit === "") lineHeight = { multiplier: height.value };
            else lineHeight = length2(name2, height.unit === "px" ? height.value : height.unit === "rem" ? height.value * 16 : times(fontSize, height.unit === "%" ? height.value / 100 : height.value), void 0, warn6);
            if (lineHeight.multiplier !== void 0 && !(lineHeight.multiplier > 0 && lineHeight.multiplier <= limits.lineHeightMultiplier))
              invalid3(name2, value, `a multiplier above 0 up to ${limits.lineHeightMultiplier}`);
          } else if (finite(value) && value > 0 && value <= limits.lineHeightMultiplier) lineHeight = { multiplier: value };
          else if (finite(value) && lineHeightProblem(value)) {
            warn6?.(name2, `${lineHeightProblem(value)}; clamped to ${limits.lineHeightMultiplier}`);
            lineHeight = { multiplier: limits.lineHeightMultiplier };
          } else invalid3(name2, value, `normal, a multiplier above 0 up to ${limits.lineHeightMultiplier}, or a length`);
          break;
        case "letter-spacing": {
          const em = typeof value === "string" && value.match(/^(-?\d+(?:\.\d+)?)em$/);
          const pixels3 = em ? times(fontSize, Number(em[1])) : value;
          out[key] = length2(name2, pixels3, { signed: true, max: 1024 });
          break;
        }
        case "scroll-axis":
          if (value !== "auto" || style2.overflowX !== void 0 && style2.overflowY !== void 0) invalid3(name2, value, "auto, on one axis only");
          out[key] = name2 === "overflowX" ? "horizontal" : "vertical";
          break;
        case "fit":
          if (!(tag === "vector" ? ["contain", "fill"] : ["cover", "contain", "fill"]).includes(value)) invalid3(name2, value, tag === "vector" ? "contain or fill" : "cover, contain or fill");
          out[key] = value;
          break;
        case "object-position":
          out[key] = objectPosition(value);
          break;
        case "part":
          out[key] = partRecord(name2, value, env);
          break;
        default:
          throw Error(`VIEW_STYLE: ${name2} has no native lowering`);
      }
    }
    if (refused3.size && marksDropped() && kindOf(tag).style.includes("ring")) out.ring = normalizeRing(refusedRing);
    if (Object.keys(transform).length) out.transform = transform;
    if (safe.bits) out.alignSafe = safe.bits;
    for (const axis of ["Column", "Row"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const line = lines[axis];
      if (!line || !Object.keys(line).length) continue;
      const start = line.start ?? line.shorthand?.[0] ?? "auto", end3 = line.end ?? line.shorthand?.[1] ?? "auto";
      out[`grid${axis}`] = end3 === "auto" ? start : `${start} / ${end3}`;
    }
    if (lineHeight === "normal") {
      if (style2.lineHeight !== void 0) out.lineHeight = 0;
    } else if (style2.lineHeight !== void 0 || lineHeight && typeof lineHeight === "object" && !isStep(lineHeight)) {
      let pixels3 = lineHeight?.multiplier !== void 0 ? times(fontSize, lineHeight.multiplier) : lineHeight;
      if (!isStep(pixels3)) {
        if (!(pixels3 > 0)) invalid3("lineHeight", pixels3, `a height above 0 up to ${limits.styleNumber} points`);
        if (pixels3 > limits.styleNumber) {
          warn6?.("lineHeight", `VIEW_STYLE_VALUE: lineHeight takes a height above 0 up to ${limits.styleNumber} points; got ${pixels3}; clamped to ${limits.styleNumber}`);
          pixels3 = limits.styleNumber;
        }
      }
      out.lineHeight = pixels3;
    }
    for (const key in out) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = out[key];
      if (!isStep(value)) continue;
      const { name: name2, family: family2 } = scales[value[0]];
      if (!scaledFields[family2].includes(key)) throw Error(`VIEW_SCALE: ${key} does not take the theme step ${name2}; it takes ${Object.entries(scaledFields).filter(([, keys2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keys2.includes(key)}).map(([family3]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return family3}).join(", ") || "no step"}`);
    }
    return { fields: out, typography: { fontSize, lineHeight, ...fontWeight === void 0 ? {} : { fontWeight } } };
  }
  function partRecord(name2, value, env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!value || typeof value !== "object" || Array.isArray(value)) invalid3(name2, value, "a style object");
    value = Object.fromEntries(Object.entries(value).map(([key, item]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [key, key === "width" || key === "height" ? fold(item) : item]}));
    for (const key of ["width", "height"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (value[key] !== void 0 && !(finite(value[key]) && value[key] >= 0 && value[key] <= 1024)) invalid3(`${name2}.${key}`, value[key], "a number from 0 to 1024");}
    const pairs = [];
    for (const [key, lowered2] of Object.entries(lowerStyle("view", value, env).fields))
      {if(__lx_load(__lx_abort,0))throw __lx_abort;pairs.push(field[key], lowered2);}
    return pairs;
  }
  function paintOnly(state2, tag, style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    admitStyle(tag, style2);
    for (const name2 of Object.keys(style2))
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!style[name2].paint) throw Error(`VIEW_STYLE: ${state2}: supports paint properties only, not ${name2}`);}
  }

  // src/style/classes.js
  var byName = /* @__PURE__ */ new Map();
  var cache3 = /* @__PURE__ */ new Map();
  var states = ["focus", "focusVisible", "active", "hover", "disabled", "readOnly", "starting", "exit", "hasChecked", "hasDisabled", "focusWithin", "groupActive", "sideTop", "sideBottom", "sideStart", "sideEnd"];
  var parts = ["track", "range", "secondary", "thumb"];
  var variantNames = { focusVisible: "focus-visible", readOnly: "read-only", hasChecked: "has-checked", hasDisabled: "has-disabled", focusWithin: "focus-within", groupActive: "group-active", sideTop: "side-top", sideBottom: "side-bottom", sideStart: "side-start", sideEnd: "side-end", children: "space-*/divide-*", every: "*" };
  var geometryKeys = { linear: ["direction", "angle"], radial: ["shape", "size", "at"], conic: ["from", "at"] };
  function copy(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (Array.isArray(value)) return value.map(copy);
    if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([key, item]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [key, copy(item)]}));
    return value;
  }
  var classGeneration = 0;
  var themed = false;
  var classesReadTheme = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return themed};
  var sized = false;
  var classesReadSizeClass = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sized};
  var viewportSized = false;
  var classesReadViewport = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return viewportSized};
  var NO_FIELDS = Object.freeze([]);
  var VIEWPORT_FIELDS = Object.freeze(["viewport", "insets", "safeArea", "keyboard", "hinge"]);
  var viewportUnit = /\d(?:vw|vh)\b/;
  function usesViewportUnits(style2, depth = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!style2 || typeof style2 !== "object" || depth > 4) return false;
    for (const key in style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = style2[key];
      if (typeof value === "string" ? viewportUnit.test(value) : usesViewportUnits(value, depth + 1)) return true;
    }
    return false;
  }
  var fieldsByClass = /* @__PURE__ */ new Map();
  function classEnvFields(className) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let fields3 = fieldsByClass.get(className);
    if (fields3) return fields3;
    const out = /* @__PURE__ */ new Set();
    for (const name2 of className.split(/\s+/)) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const rule of byName.get(name2) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const when = rule.when;
      if (when?.appearance !== void 0) out.add("appearance");
      if (when?.sizeClass !== void 0) out.add("sizeClass");
      if (when?.reducedMotion !== void 0) out.add("reducedMotion");
      if (when?.highContrast !== void 0) out.add("highContrast");
      if (when?.minWidth !== void 0 || when?.maxWidth !== void 0) out.add("viewport");
      if (usesViewportUnits(rule.style)) for (const field2 of VIEWPORT_FIELDS) {if(__lx_load(__lx_abort,0))throw __lx_abort;out.add(field2);}
    }}
    fields3 = out.size ? Object.freeze([...out]) : NO_FIELDS;
    if (fieldsByClass.size >= 4096) fieldsByClass.delete(fieldsByClass.keys().next().value);
    fieldsByClass.set(className, fields3);
    return fields3;
  }
  var nodeReadsByClass = /* @__PURE__ */ new Map();
  function classNodeReads(className) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let reads = nodeReadsByClass.get(className);
    if (reads !== void 0) return reads;
    reads = 0;
    for (const name2 of className.split(/\s+/)) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const rule of byName.get(name2) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const when = rule.when;
      if (when?.structure) reads |= 1;
      if (when?.data) reads |= 2;
      if (when?.indeterminate) reads |= 4;
    }}
    if (nodeReadsByClass.size >= 4096) nodeReadsByClass.delete(nodeReadsByClass.keys().next().value);
    nodeReadsByClass.set(className, reads);
    return reads;
  }
  var configured = [];
  var configuredClasses = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return configured};
  function configureClasses(compiled) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    configured = compiled;
    classGeneration++;
    byName = /* @__PURE__ */ new Map();
    cache3.clear();
    sizedNames.clear();
    fieldsByClass.clear();
    nodeReadsByClass.clear();
    themed = compiled.some((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.appearance !== void 0});
    sized = compiled.some((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.sizeClass !== void 0});
    viewportSized = compiled.some((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.minWidth !== void 0 || rule.when?.maxWidth !== void 0 || usesViewportUnits(rule.style)});
    compiled.forEach((rule, order) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!byName.has(rule.name)) byName.set(rule.name, []);
      byName.get(rule.name).push({ ...copy(rule), order });
    });
  }
  function applies(rule, env, checked2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { appearance, minWidth, maxWidth, direction, sizeClass } = rule.when ?? {};
    if (appearance && (env.appearance ?? "light") !== appearance) return false;
    if (direction && (env.direction ?? "ltr") !== direction) return false;
    if (sizeClass && (env.sizeClass ?? "compact") !== sizeClass) return false;
    if (rule.when?.structure && !(env.structure ?? []).includes(rule.when.structure)) return false;
    if (rule.when?.checked && !checked2) return false;
    if (rule.when?.indeterminate && env.indeterminate !== true) return false;
    if (rule.when?.data) {
      const [name2, value] = rule.when.data, own2 = env.data?.[name2];
      if (own2 === void 0 || value !== void 0 && own2 !== value) return false;
    }
    if (rule.when?.reducedMotion !== void 0 && env.reducedMotion === true !== rule.when.reducedMotion) return false;
    if (rule.when?.highContrast !== void 0 && env.highContrast === true !== rule.when.highContrast) return false;
    if (minWidth !== void 0 && !(env.viewport?.width >= minWidth)) return false;
    if (maxWidth !== void 0 && !(env.viewport?.width < maxWidth)) return false;
    return true;
  }
  var pixels = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${value}px`};
  function cascade(rules, meta) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const style2 = {}, gradient2 = {}, shadow = {}, backdrop2 = {}, transform = {}, motion = {}, mask = {};
    let numeric = {};
    for (const rule of rules) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (rule.style) resetLonghands(style2, rule.style);
      Object.assign(style2, copy(rule.style));
      if (meta && rule.style?.lineHeight !== void 0) meta.pairedLeading = rule.pairedLeading === true;
      Object.assign(motion, rule.motion);
      Object.assign(transform, rule.transform);
      if (rule.numeric?.normal || rule.numeric?.fixed) numeric = { ...rule.numeric };
      else if (rule.numeric) numeric = { ...numeric, ...rule.numeric, normal: false, fixed: void 0 };
      Object.assign(gradient2, rule.gradient);
      Object.assign(shadow, rule.shadow);
      Object.assign(backdrop2, rule.backdrop);
      Object.assign(mask, rule.mask);
    }
    const filter = backdrop2.mode === "fixed" ? backdrop2.fixed : backdrop2.mode === "variables" ? backdrop2 : void 0;
    if (filter && (filter.blur != null || filter.saturation != null))
      style2.backdropFilter = `blur(${pixels(filter.blur ?? 0)}) saturate(${filter.saturation ?? 1})`;
    const properties = [.../* @__PURE__ */ new Set([...motion.properties ?? [], ...motion.layout ? ["layout"] : [], ...motion.size ? ["size"] : []])];
    if (properties.length) style2.transition = {
      properties,
      durationMs: motion.duration ?? motion.durationDefault ?? 150,
      delayMs: motion.delay ?? 0,
      easing: copy(motion.easing ?? motion.easingDefault ?? [0.4, 0, 0.2, 1])
    };
    else if (motion.properties) style2.transition = "none";
    else if (meta && (motion.duration !== void 0 || motion.easing !== void 0))
      meta.release = { durationMs: motion.duration ?? 300, easing: copy(motion.easing ?? [0.4, 0, 0.2, 1]) };
    if (mask.none) style2.maskImage = "none";
    else if (mask.fixed) style2.maskImage = copy(mask.fixed);
    else if (mask.edges) {
      const layers = ["top", "bottom", "left", "right"].filter((side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return mask[side2]}).map((side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ to: side2, stops: [
        { alpha: mask[`${side2}-from-color`] ?? 1, ...mask[`${side2}-from-position`] ?? { offset: 0 } },
        { alpha: mask[`${side2}-to-color`] ?? 0, ...mask[`${side2}-to-position`] ?? { offset: 1 } }
      ] })});
      if (layers.length) style2.maskImage = layers;
    }
    if (numeric.normal) style2.fontVariantNumeric = "normal";
    else if (numeric.fixed) style2.fontVariantNumeric = numeric.fixed;
    else if (numeric.enabled) {
      const keywords = [numeric.ordinal, numeric.slashedZero, numeric.figure, numeric.spacing, numeric.fraction].filter(Boolean);
      style2.fontVariantNumeric = keywords.length ? keywords.join(" ") : "normal";
    }
    if (transform.translate) style2.translate = [transform.translateX ?? 0, transform.translateY ?? 0];
    if (transform.scale) style2.scale = [transform.scaleX ?? 1, transform.scaleY ?? 1];
    if (gradient2.enabled !== void 0) {
      style2.backgroundImage = "none";
      if (gradient2.enabled && gradient2.fixed) style2.backgroundImage = copy(gradient2.fixed);
      else if (gradient2.enabled && gradient2.source && (gradient2.source !== "via" || gradient2.via)) {
        const stops = [{ offset: gradient2.fromOffset ?? 0, color: gradient2.fromColor ?? "#00000000" }];
        if (gradient2.via) stops.push({ offset: gradient2.viaOffset ?? 0.5, color: gradient2.viaColor ?? "#00000000" });
        stops.push({ offset: gradient2.toOffset ?? 1, color: gradient2.toColor ?? "#00000000" });
        for (let i = 1; i < stops.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;stops[i].offset = Math.max(stops[i - 1].offset, stops[i].offset);}
        const kind = gradient2.kind ?? "linear";
        const { colorSpace = "srgb", ...geometry2 } = gradient2.position ?? {};
        if (Object.keys(geometry2).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !geometryKeys[kind].includes(key)}))
          throw Error(`VIEW_GRADIENT: ${kind} gradients do not take ${Object.keys(geometry2).join(", ")}`);
        if (kind === "linear" && geometry2.angle === void 0 && geometry2.direction === void 0) geometry2.direction = "bottom";
        style2.backgroundImage = { ...kind === "linear" ? {} : { kind }, ...geometry2, colorSpace, stops };
      }
    }
    if (shadow.enabled) {
      style2.boxShadow = (shadow.composite === false ? shadow.fixedLayers ?? [] : shadow.layers ?? []).map(({ useColor, ...layer }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
        ...layer,
        color: useColor && shadow.color !== void 0 ? shadow.color : layer.color
      })});
      if (style2.boxShadow.length > 8) throw Error("VIEW_STYLE: too many box shadows");
      const ring = {};
      if (shadow.composite !== false && shadow.ringWidth > 0) {
        ring.outer = { width: shadow.ringWidth, offset: shadow.ringOffset ?? 0, color: shadow.ringColor ?? "currentColor" };
        if (shadow.ringOffsetColor !== void 0) ring.outer.offsetColor = shadow.ringOffsetColor;
      }
      if (shadow.composite !== false && shadow.insetRingWidth > 0)
        ring.inner = { width: shadow.insetRingWidth, color: shadow.insetRingColor ?? "currentColor" };
      style2.ring = ring.outer || ring.inner ? ring : "none";
    }
    return style2;
  }
  var sizedNames = /* @__PURE__ */ new Map();
  function classesUseSizeClass(className) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!sized || typeof className !== "string") return false;
    let uses = sizedNames.get(className);
    if (uses === void 0) {
      uses = className.split(/\s+/).some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return byName.get(name2)?.some((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.sizeClass !== void 0}) ?? false});
      if (sizedNames.size > 4096) sizedNames.clear();
      sizedNames.set(className, uses);
    }
    return uses;
  }
  function partitionClasses(className, pick2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const picked = [], rest = [];
    for (const name2 of typeof className === "string" ? className.split(/\s+/).filter(Boolean) : [])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;(byName.get(name2)?.some(pick2) ? picked : rest).push(name2);}
    return [picked.join(" "), rest.join(" ")];
  }
  function changed(full, base) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const delta = {};
    for (const [key, value] of Object.entries(full)) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (JSON.stringify(value) !== JSON.stringify(base[key])) delta[key] = value;}
    return delta;
  }
  function resolveClasses(className, env = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (className === void 0) return void 0;
    if (typeof className !== "string") throw Error("VIEW_CLASS: className must be a string");
    if (className.length > 16384) throw Error("VIEW_CLASS: className exceeds 16384 characters");
    const reads = classNodeReads(className);
    const environment = `${env.appearance ?? "light"}|${env.viewport?.width}|${env.viewport?.height}|${env.sizeClass ?? ""}|${env.direction ?? "ltr"}|${reads & 1 ? (env.structure ?? []).join(",") : ""}|${env.reducedMotion === true}|${env.highContrast === true}|${reads & 2 && env.data ? JSON.stringify(env.data) : ""}|${reads & 4 ? env.indeterminate === true : ""}`;
    const key = `${environment}\0${className}`;
    if (cache3.has(key)) return copy(cache3.get(key));
    const result2 = cascadeFor(className, env, false);
    if (result2.checkable) {
      const on = cascadeFor(className, env, true);
      for (const state2 of [...states.filter((state3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return state3 !== "disabled" && state3 !== "readOnly"}), "children", "every", "backdrop"])
        {if(__lx_load(__lx_abort,0))throw __lx_abort;if (JSON.stringify(on[state2]) !== JSON.stringify(result2[state2]))
          throw Error(`VIEW_CLASS: ${className}: checked: and ${variantNames[state2] ?? state2}: style the same part; a state of a checked part is not supported`);}
      result2.checked = {
        base: changed(on.base, result2.base),
        disabled: changed(on.disabled ?? on.base, result2.disabled ?? result2.base),
        readOnly: changed(on.readOnly ?? on.base, result2.readOnly ?? result2.base)
      };
    }
    delete result2.checkable;
    if (cache3.size >= 1024) cache3.delete(cache3.keys().next().value);
    cache3.set(key, copy(result2));
    return result2;
  }
  function cascadeFor(className, env, checked2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const matched = [];
    let checkable = false;
    const tokens2 = className.split(/\s+/).filter(Boolean);
    const position = new Map(tokens2.map((name2, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [name2, index]}));
    for (const name2 of position.keys()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const rules = byName.get(name2);
      if (!rules) throw Error(`VIEW_CLASS: ${name2} was not compiled; use complete utility names in source`);
      for (const rule of rules) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (rule.error) throw Error(`VIEW_CLASS: ${name2}: ${rule.error.message}`);
        if (rule.when?.checked && applies(rule, env, true)) checkable = true;
        if (applies(rule, env, checked2)) matched.push({ ...rule, position: position.get(name2) });
      }
    }
    const specific = (rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Number(!!rule.when?.state) + Number(!!rule.when?.checked)};
    matched.sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return specific(a) - specific(b) || a.order - b.order});
    const slots2 = /* @__PURE__ */ new Map();
    matched.forEach((rule, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const variant = JSON.stringify(rule.when ?? {});
      if (!slots2.has(variant)) slots2.set(variant, []);
      slots2.get(variant).push(index);
    });
    const ordered = [...matched];
    for (const indices of slots2.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const group = indices.map((index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return matched[index]}).sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a.position - b.position || a.order - b.order});
      indices.forEach((index, at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        ordered[index] = group[at];
      });
    }
    matched.splice(0, matched.length, ...ordered);
    const own2 = matched.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !rule.when?.children && !rule.when?.every && !rule.when?.part});
    const plain4 = own2.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !rule.when?.state});
    const meta = {};
    const base = cascade(plain4, meta);
    const result2 = { base, ...meta.pairedLeading ? { pairedLeading: true } : {}, ...meta.release ? { release: meta.release } : {} };
    for (const state2 of states) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const extra = own2.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.state === state2});
      if (!extra.length) continue;
      const full = cascade([...plain4, ...extra]);
      result2[state2] = state2 === "disabled" || state2 === "readOnly" ? full : changed(full, base);
    }
    for (const part of parts) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const rules = matched.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.part === part});
      if (!rules.length) continue;
      const key = `${part}Part`, plainPart = rules.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !rule.when.state});
      const rest = cascade(plainPart);
      if (Object.keys(rest).length) base[key] = rest;
      for (const state2 of ["focusVisible", "active", "hover", "disabled", "readOnly"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const extra = rules.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when.state === state2});
        if (!extra.length) continue;
        const full = cascade([...plainPart, ...extra]);
        if (state2 === "disabled" || state2 === "readOnly") (result2[state2] ?? (result2[state2] = { ...base }))[key] = full;
        else if (JSON.stringify(full) !== JSON.stringify(rest)) (result2[state2] ?? (result2[state2] = {}))[key] = full;
      }
      for (const state2 of ["disabled", "readOnly"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (result2[state2] && !result2[state2][key] && base[key]) result2[state2][key] = base[key];}
    }
    const backdrop2 = own2.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.state === "backdrop"});
    if (backdrop2.length) {
      const plainBackdrop = backdrop2.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !rule.when.presence});
      const backdropBase = cascade(plainBackdrop);
      result2.backdrop = { base: backdropBase };
      const motion = Object.assign({}, ...plainBackdrop.map((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.motion ?? {}}));
      const timing = {
        ...motion.duration !== void 0 ? { durationMs: motion.duration } : {},
        ...motion.delay !== void 0 ? { delayMs: motion.delay } : {},
        ...motion.easing !== void 0 ? { easing: copy(motion.easing) } : {}
      };
      if (Object.keys(timing).length) result2.backdrop.timing = timing;
      for (const presence of ["starting", "exit"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const extra = backdrop2.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when.presence === presence});
        if (extra.length) result2.backdrop[presence] = changed(cascade([...plainBackdrop, ...extra]), backdropBase);
      }
    }
    const children = matched.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.children});
    if (children.length) result2.children = cascade(children);
    const every = matched.filter((rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.every});
    if (every.length) result2.every = cascade(every);
    if (checkable) result2.checkable = true;
    return result2;
  }

  // src/runtime/fold.js
  function foldInsets(env, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const hinge = env?.hinge, viewport = env?.viewport;
    if (!hinge || !viewport) return null;
    if (hinge.orientation === "vertical") {
      return rtl ? { top: 0, right: 0, bottom: 0, left: Math.max(0, hinge.x + hinge.width) } : { top: 0, right: Math.max(0, viewport.width - hinge.x), bottom: 0, left: 0 };
    }
    return { top: Math.max(0, hinge.y + hinge.height), right: 0, bottom: 0, left: 0 };
  }
  function clearOfFold(insets, fold2, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!fold2) return insets;
    const edge = (side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.max(insets?.[side2] ?? 0, fold2[side2])};
    const grown = { top: edge("top"), right: edge("right"), bottom: edge("bottom"), left: edge("left") };
    return { ...grown, inlineStart: rtl ? grown.right : grown.left, inlineEnd: rtl ? grown.left : grown.right };
  }

  // src/runtime/cancelable.js
  function cancelable(fields3, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const state2 = { prevented: false, open: true };
    const event = Object.freeze({
      ...fields3,
      get defaultPrevented() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.prevented;
      },
      preventDefault() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (state2.open) state2.prevented = true;
        else globalThis.__lingxiaWarn?.(`VIEW_HANDLER: preventDefault() in ${what} came after it returned, so the default went ahead; call it before any await`);
      }
    });
    return { event, state: state2 };
  }
  function refuseBoolean(result2, what, refusal2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof result2 === "boolean")
      failHandler(`VIEW_HANDLER: ${what} returned ${result2}; it returns nothing: call event.preventDefault() to ${refusal2}`);
  }

  // src/runtime/toplayer.js
  var panelMark = Symbol("top-layer panel");
  var dragClose = Symbol("drag close");
  var scrimMark = Symbol("drag scrim");
  var spotlightMark = Symbol("spotlight");
  var presenceStyle = Symbol("backdrop presence");
  var backdropOwner = Symbol("backdrop owner");
  var popoverScope = Symbol("popover scope");
  var closers = /* @__PURE__ */ new Set(["any", "closerequest", "none"]);
  var layerZ = 9e3;
  var uncontrolled = /* @__PURE__ */ new Set();
  var anchors = /* @__PURE__ */ new Map();
  var opened = /* @__PURE__ */ new Map();
  var refused = /* @__PURE__ */ new Set();
  var resting = /* @__PURE__ */ new Map();
  var invoker = null;
  var sequence = 0;
  var submenus = /* @__PURE__ */ new Map();
  function resetTopLayer() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    uncontrolled = /* @__PURE__ */ new Set();
    anchors = /* @__PURE__ */ new Map();
    opened = /* @__PURE__ */ new Map();
    refused = /* @__PURE__ */ new Set();
    resting = /* @__PURE__ */ new Map();
    invoker = null;
    sequence = 0;
    submenus = /* @__PURE__ */ new Map();
  }
  function collected() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    return (_a2 = render.candidate).topLayer ?? (_a2.topLayer = { entries: [], popovers: /* @__PURE__ */ new Map(), invokers: [], interests: [] });
  }
  function layerMark() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = render.candidate.topLayer;
    return top ? [top.entries.length, top.popovers.size, top.invokers.length, top.interests.length] : [0, 0, 0, 0];
  }
  function layerSince(mark2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = render.candidate.topLayer;
    if (!top) return void 0;
    if (top.entries.length !== mark2[0]) return null;
    if (top.popovers.size === mark2[1] && top.invokers.length === mark2[2] && top.interests.length === mark2[3]) return void 0;
    const popovers = [...top.popovers].slice(mark2[1]).map(([id, entry]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [id, { ...entry, open: false }]});
    return { popovers, invokers: top.invokers.slice(mark2[2]), interests: top.interests.slice(mark2[3]) };
  }
  function layerStill(layer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [id, entry] of layer.popovers) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!entry.controlled && uncontrolled.has(id)) return false;}
    return true;
  }
  function replayLayer(layer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = collected();
    for (const [id, entry] of layer.popovers) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (top.popovers.has(id)) throw Error(`VIEW_ID: two popovers have the id "${id}"`);
      top.popovers.set(id, { ...entry });
      anchors.delete(id);
      submenus.delete(id);
    }
    for (const entry of layer.invokers) {if(__lx_load(__lx_abort,0))throw __lx_abort;top.invokers.push(entry);}
    for (const entry of layer.interests) {if(__lx_load(__lx_abort,0))throw __lx_abort;top.interests.push(entry);}
  }
  function admitted(identity2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = collected();
    if (top.entries.length >= limits.topLayer) {
      if (!refused.has(identity2)) {
        refused.add(identity2);
        report(Error(`VIEW_BUDGET: more than ${limits.topLayer} dialogs and popovers open; ${identity2} stays closed`));
      }
      return false;
    }
    refused.delete(identity2);
    if (!opened.has(identity2)) opened.set(identity2, ++sequence);
    return true;
  }
  function placement(props, env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const set = { ...resolveClasses(props.className, env)?.base, ...props.style };
    const margins = {};
    for (const side2 of ["Top", "Bottom", "Left", "Right"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const inline2 = side2 === "Left" || side2 === "Right";
      if (set[`margin${side2}`] === void 0 && !(inline2 && (set.marginInlineStart !== void 0 || set.marginInlineEnd !== void 0)))
        margins[`margin${side2}`] = "auto";
    }
    return margins;
  }
  var rtlOf = (parent, env) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (parent.direction ?? env?.direction) === "rtl"};
  function layerWith(style2, identity2, env, ...children) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return h("view", { style: { position: "absolute", top: 0, left: 0, right: 0, bottom: env?.keyboard?.height ?? 0, zIndex: layerZ + opened.get(identity2) % 1e3, ...style2 } }, ...children);
  }
  var sides2 = ["Top", "Right", "Bottom", "Left"];
  function barInsets(env, modal, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const fold2 = modal ? foldInsets(env, rtl) : null;
    const insets = fold2 ? clearOfFold(modal && env?.safeArea || env?.insets, fold2, rtl) : modal && env?.safeArea || env?.insets;
    if (!insets) return null;
    return {
      Top: insets.top ?? 0,
      Right: insets.right ?? 0,
      Left: insets.left ?? 0,
      Bottom: Math.max(0, (insets.bottom ?? 0) - (env.keyboard?.height ?? 0))
    };
  }
  var zero = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === 0 || Array.isArray(value) && value[1] === 0 && value[2] === 0};
  function inlineField(set, prefix, side2, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const logical2 = `${prefix}InlineStart`, other = `${prefix}InlineEnd`;
    const mapped = side2 === "Left" !== rtl ? logical2 : other;
    return set[mapped] !== void 0 ? mapped : `${prefix}${side2}`;
  }
  function docked(set, env, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const viewport = env?.viewport;
    const full = (size, max, extent) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return set[size] === "100%" && (set[max] === void 0 || typeof set[max] === "number" && extent !== void 0 && set[max] >= extent)};
    const reaches = {
      Top: full("height", "maxHeight", viewport?.height),
      Bottom: full("height", "maxHeight", viewport?.height),
      Left: full("width", "maxWidth", viewport?.width),
      Right: full("width", "maxWidth", viewport?.width)
    };
    const inline2 = (side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return side2 === "Left" || side2 === "Right"};
    const inset = (side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return set[side2.toLowerCase()] ?? (inline2(side2) ? set[side2 === "Left" !== rtl ? "start" : "end"] : void 0)};
    const meets = (side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return zero(set[inline2(side2) ? inlineField(set, "margin", side2, rtl) : `margin${side2}`]) || set.position === "absolute" && zero(inset(side2))};
    const spans2 = (side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return inline2(side2) ? set.height === "100%" || set.position === "absolute" && zero(inset("Top")) && zero(inset("Bottom")) : set.width === "100%" || set.position === "absolute" && zero(inset("Left")) && zero(inset("Right"))};
    return new Set(sides2.filter((side2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reaches[side2] || meets(side2) && spans2(side2)}));
  }
  function dock(props, env, rtl, modal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const insets = barInsets(env, modal, rtl);
    if (!insets) return { layer: {}, panel: {} };
    const fold2 = modal ? foldInsets(env, rtl) : null;
    const set = { ...resolveClasses(props.className, { ...env, direction: rtl ? "rtl" : "ltr" })?.base, ...props.style };
    const edges = docked(set, env, rtl);
    const layer = {}, panel = {};
    for (const side2 of sides2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!edges.has(side2) || fold2?.[side2.toLowerCase()]) {
        layer[`padding${side2}`] = insets[side2];
        continue;
      }
      if (!insets[side2]) continue;
      const field2 = side2 === "Left" || side2 === "Right" ? inlineField(set, "padding", side2, rtl) : `padding${side2}`;
      const own2 = set[field2] ?? set.padding ?? 0;
      if (typeof own2 === "number") panel[field2] = own2 + insets[side2];
      else if (Array.isArray(own2)) panel[field2] = [own2[0], own2[1], own2[2] + insets[side2]];
    }
    return { layer, panel };
  }
  var backdropTiming = { durationMs: 200, delayMs: 0, easing: [0, 0, 0.58, 1] };
  function backdropOf(classes) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = classes?.base?.transition;
    const timing = { ...own2 && typeof own2 === "object" ? { durationMs: own2.durationMs, delayMs: own2.delayMs, easing: own2.easing } : backdropTiming, ...classes?.backdrop?.timing };
    const fades = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return classes?.[name2] && Object.keys(classes[name2]).length ? { opacity: 0 } : {}};
    return {
      style: { opacity: 1, backgroundColor: "scrim", transition: { properties: ["opacity"], ...timing }, ...classes?.backdrop?.base },
      presence: { starting: { ...fades("starting"), ...classes?.backdrop?.starting }, exit: { ...fades("exit"), ...classes?.backdrop?.exit } }
    };
  }
  function expand(tag, props, children, identity2, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (props[panelMark]) return void 0;
    if (tag === "dialog") return dialog(props, children, identity2, parent);
    if (tag === "popover") return popover(props, children, identity2, parent);
    return void 0;
  }
  function common(props, parent, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (parent.inControl) throw Error(`VIEW_BUTTON: a ${what} cannot sit inside a pressable control`);
    if (props.open !== void 0 && typeof props.open !== "boolean") throw Error("VIEW_PROP: open must be boolean");
    if (props.onOpenChange !== void 0 && typeof props.onOpenChange !== "function") throw Error("VIEW_PROP: onOpenChange takes a function");
    if (props.onCloseRequest !== void 0 && typeof props.onCloseRequest !== "function") throw Error("VIEW_PROP: onCloseRequest takes a function");
    if (props.bind === void 0) return void 0;
    const cell = cellOf(props.bind);
    if (!cell || render.candidate.locals.get(cell.key) !== cell.cell || typeof props.bind.value !== "boolean" || props.open !== void 0)
      throw Error(`VIEW_PROP: bind on a ${what} takes a mounted boolean useLocal cell, without open`);
    return props.bind;
  }
  function dialog(props, children, identity2, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const binding = common(props, parent, "<dialog>");
    const { open: open3, bind: bind2, onOpenChange, onCloseRequest, closedBy = "closerequest", ...rest } = props;
    if (open3 === void 0 && binding === void 0) throw Error("VIEW_PROP: a <dialog> takes open or bind; nothing else opens it");
    if (!closers.has(closedBy)) throw Error('VIEW_PROP: closedBy must be "any", "closerequest" or "none"');
    if (closedBy === "none" && onCloseRequest !== void 0) throw Error('VIEW_PROP: a <dialog closedBy="none"> takes no close request, so it has no onCloseRequest');
    const opening = !opened.has(identity2);
    if (!(binding ? binding.value : open3) || !admitted(identity2)) return null;
    const bound = rest.drag !== void 0 && rest.snapBind !== void 0 ? cellOf(rest.snapBind) : void 0;
    if (opening && bound && typeof bound.cell.value === "number") resting.set(identity2, { ...bound, index: bound.cell.value });
    const close2 = (reason) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (keptOpen(onCloseRequest, reason)) {
        const kept2 = reason === "drag" && resting.get(identity2);
        if (kept2 && rest.snapBind) rest.snapBind.set(kept2.index);
        return;
      }
      binding?.set(false);
      onOpenChange?.(false);
    };
    collected().entries.push({ identity: identity2, kind: "dialog", sequence: opened.get(identity2), close: closedBy === "none" ? null : close2 });
    noteViewportRead();
    noteEnv("*");
    const env = envOf(render.view);
    const backdrop2 = backdropOf(resolveClasses(props.className, env));
    const testId = props["data-testid"];
    const docking = dock(rest, env, rtlOf(parent, env), true);
    return {
      node: layerWith(
        docking.layer,
        identity2,
        env,
        h("button", {
          key: "backdrop",
          "aria-hidden": true,
          "data-testid": testId && `${testId}-backdrop`,
          onClick: closedBy === "any" ? () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return close2("backdrop")} : () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          },
          ...rest.drag !== void 0 ? { [scrimMark]: true } : {},
          [presenceStyle]: backdrop2.presence,
          style: { position: "absolute", top: 0, left: 0, right: 0, bottom: 0, ...backdrop2.style }
        }),
        h("dialog", { ...rest, key: "panel", [panelMark]: true, [backdropOwner]: true, [popoverScope]: parent.popovers ?? [], ...closedBy === "none" ? {} : { [dragClose]: close2 }, style: { ...placement(rest, env), ...rest.style, ...docking.panel } }, ...children)
      ),
      finish: (result2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        result2.wire.push(["topLayer", 1]);
      }
    };
  }
  function popover(props, children, identity2, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const binding = common(props, parent, "<popover>");
    const { mode = "auto", id, open: open3, bind: bind2, onOpenChange, onCloseRequest, closedBy, closeAfterMs, openDelayMs, closeDelayMs, autoFocus, anchor: anchorProp, spotlight, ...rest } = props;
    const kind = mode === "auto" || mode === "manual" || mode === "hint" ? mode : null;
    if (!kind) throw Error('VIEW_PROP: popover mode is "auto", "manual" or "hint"');
    if (closedBy !== void 0 && (kind !== "manual" || closedBy !== "closerequest" && closedBy !== "none"))
      throw Error('VIEW_PROP: closedBy on a popover is "closerequest" or "none", on mode="manual"; an auto popover always takes close requests');
    if (closedBy === "closerequest" && closeAfterMs !== void 0)
      throw Error('VIEW_PROP: a toast (closeAfterMs) never takes Escape or back; drop closedBy="closerequest"');
    const requests2 = kind !== "manual" || closedBy === "closerequest";
    if (!requests2 && onCloseRequest !== void 0)
      throw Error('VIEW_PROP: onCloseRequest belongs on a popover that takes close requests; a manual one opts in with closedBy="closerequest"');
    if (typeof id !== "string" || !id.length || id.length > 256) throw Error("VIEW_ID: a popover needs an id of 1..256 characters");
    if (anchorProp !== void 0 && (typeof anchorProp !== "string" || !anchorProp.length || anchorProp.length > 256 || /\s/.test(anchorProp)))
      throw Error("VIEW_ID: anchor names an element id");
    const [, anchorId, anchorPart] = anchorProp === void 0 ? [] : /^(.+?)(?::(caret|selection))?$/.exec(anchorProp);
    if (closeAfterMs !== void 0 && (kind !== "manual" || !Number.isInteger(closeAfterMs) || closeAfterMs < 1 || closeAfterMs > 6e4))
      throw Error('VIEW_PROP: closeAfterMs takes 1..60000 ms on a <popover mode="manual">');
    for (const [name2, value] of [["openDelayMs", openDelayMs], ["closeDelayMs", closeDelayMs]])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (value !== void 0 && (kind !== "hint" || !Number.isInteger(value) || value < 0 || value > 1e4))
        throw Error(`VIEW_PROP: ${name2} takes 0..10000 ms on a <popover mode="hint">`);}
    if (autoFocus !== void 0 && typeof autoFocus !== "boolean") throw Error("VIEW_PROP: a popover's autoFocus is a boolean");
    if (autoFocus === false && rest["aria-modal"]) throw Error("VIEW_PROP: a modal popover keeps focus inside it, so it takes focus on opening; autoFocus={false} belongs on a non-modal one");
    if (autoFocus === false && rest.role === "menu") throw Error("VIEW_PROP: a menu takes focus on opening, so its arrow keys reach the items; autoFocus={false} belongs on a dialog popover");
    if (autoFocus !== void 0 && kind === "hint") throw Error('VIEW_PROP: a hint never takes focus; autoFocus belongs on a popover of mode "auto" or "manual"');
    if (spotlight !== void 0 && (typeof spotlight !== "number" || !(spotlight >= 0 && spotlight <= 64)))
      throw Error("VIEW_PROP: spotlight is the hole's padding around the anchor, 0..64 points");
    if (spotlight !== void 0 && kind === "hint") throw Error('VIEW_PROP: a hint never dims the page; spotlight belongs on a popover of mode "auto" or "manual"');
    if (rest.drag !== void 0 && kind === "hint") throw Error('VIEW_PROP: a hint closes as the pointer leaves; drag belongs on a popover of mode "auto" or "manual"');
    const top = collected();
    if (top.popovers.has(id)) throw Error(`VIEW_ID: two popovers have the id "${id}"`);
    const controlled = open3 !== void 0 || binding !== void 0;
    const shown2 = binding ? binding.value : controlled ? open3 : uncontrolled.has(id);
    const scope2 = parent.popovers ?? [];
    const delay = openDelayMs !== void 0 || closeDelayMs !== void 0 ? { ...openDelayMs !== void 0 ? { open: openDelayMs } : {}, ...closeDelayMs !== void 0 ? { close: closeDelayMs } : {} } : void 0;
    const entry = { kind, controlled, binding, onOpenChange, open: false, ancestors: scope2, anchorId, ...delay ? { delay } : {}, ...rest.role === "menu" ? { menu: true } : {} };
    top.popovers.set(id, entry);
    if (!shown2 || !admitted(identity2)) {
      anchors.delete(id);
      submenus.delete(id);
      return null;
    }
    entry.open = true;
    if (!anchors.has(id)) anchors.set(id, invoker?.id === id ? invoker.identity : null);
    const anchor = anchorId ?? anchors.get(id);
    if (spotlight !== void 0 && !anchor) throw Error(`VIEW_PROP: spotlight cuts its hole around the popover's anchor; give it anchor="<id>" or open it from a popoverTarget`);
    const closeRequest = !requests2 ? null : (reason) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!keptOpen(onCloseRequest, reason)) toggle(id, false);
    };
    top.entries.push({ identity: identity2, kind, sequence: opened.get(identity2), close: closeRequest });
    noteViewportRead();
    noteEnv("*");
    const env = envOf(render.view);
    const docking = anchor ? { layer: {}, panel: {} } : dock(rest, env, rtlOf(parent, env));
    const lit = kind === "auto" && !submenus.has(id);
    const caught = lit || spotlight !== void 0;
    const classes = caught ? resolveClasses(rest.className, env) : void 0;
    const backdrop2 = classes?.backdrop || spotlight !== void 0 ? backdropOf(classes) : null;
    const dim = spotlight !== void 0 ? backdrop2.style : { ...backdrop2?.style, backgroundColor: "transparent", ...classes?.backdrop?.base };
    const style2 = anchor ? { ...rest.style, position: "absolute", top: 0, left: 0 } : { ...placement(rest, env), ...rest.style, ...docking.panel };
    const testId = props["data-testid"];
    const node = layerWith(
      docking.layer,
      identity2,
      env,
      caught && h("button", {
        key: "backdrop",
        "aria-hidden": true,
        "data-testid": testId && `${testId}-backdrop`,
        onClick: lit ? () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return closeRequest("outside")} : () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        },
        ...backdrop2 ? { [presenceStyle]: backdrop2.presence } : {},
        ...spotlight !== void 0 ? { [spotlightMark]: spotlight } : {},
        ...rest.drag !== void 0 ? { [scrimMark]: true } : {},
        style: { position: "absolute", top: 0, left: 0, right: 0, bottom: 0, ...backdrop2 ? dim : { backgroundColor: "transparent" } }
      }),
      h("popover", { ...rest, id, key: "panel", [panelMark]: true, ...caught ? { [backdropOwner]: true } : {}, ...closeRequest && rest.drag !== void 0 ? { [dragClose]: closeRequest } : {}, [popoverScope]: [...scope2, id], style: style2 }, ...children)
    );
    return {
      node,
      finish: (result2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        result2.wire.push(["topLayer", requests2 ? 1 : 2]);
        if (kind === "hint") result2.wire.push(["hint", 1]);
        if (closeAfterMs !== void 0) result2.wire.push(["closeAfterMs", closeAfterMs]);
        const panel = result2.children.find((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return child.props?.key === "panel"});
        if (anchor && panel) panel.wire.push(["anchorTo", anchorName(id) + (anchorPart ? `:${anchorPart}` : "")]);
        if (autoFocus === false && panel) panel.wire.push(["noAutoFocus", 1]);
      }
    };
  }
  var anchorName = (id) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `--lx-popover-${id}`};
  function keptOpen(onCloseRequest, reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!onCloseRequest) return false;
    const request = cancelable({ reason, timeStamp: Date.now() }, "onCloseRequest");
    const result2 = onCloseRequest(request.event);
    request.state.open = false;
    refuseBoolean(result2, "onCloseRequest", "keep it open");
    return request.state.prevented;
  }
  function toggle(id, next, from) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = page.committed?.topLayer;
    const entry = top?.popovers.get(id);
    if (!entry || entry.open === next) return false;
    if (next && entry.kind !== "manual") {
      const kept2 = /* @__PURE__ */ new Set([...entry.ancestors, ...from?.scope ?? [], ...menuChain(from?.menu)]);
      for (const [other, state2] of top.popovers)
        {if(__lx_load(__lx_abort,0))throw __lx_abort;if (other !== id && state2.open && (state2.kind === "hint" || entry.kind === "auto" && state2.kind === "auto") && !kept2.has(other))
          toggle(other, false);}
    }
    if (next) {
      invoker = from ? { id, identity: from.identity } : null;
      if (from?.menu !== void 0) submenus.set(id, from.menu);
      else submenus.delete(id);
    } else {
      for (const [child, parent] of [...submenus]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (parent === id) toggle(child, false);}
      submenus.delete(id);
    }
    settle(id, entry, next);
    return true;
  }
  function settle(id, entry, next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    entry.open = next;
    if (entry.binding) entry.binding.set(next);
    else if (!entry.controlled) {
      if (next) uncontrolled.add(id);
      else uncontrolled.delete(id);
      page.invalidated = true;
    }
    entry.onOpenChange?.(next);
  }
  function menuChain(id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const chain = [];
    for (let at = id; at !== void 0 && !chain.includes(at); at = submenus.get(at)) {if(__lx_load(__lx_abort,0))throw __lx_abort;chain.push(at);}
    return chain;
  }
  function closeAfterExpired(id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = page.committed?.topLayer?.popovers.get(id);
    return entry?.kind === "manual" && entry.open ? toggle(id, false) : false;
  }
  function closePassing() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = page.committed?.topLayer;
    let changed2 = false;
    for (const [id, state2] of [...top?.popovers ?? []].reverse())
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (state2.open && state2.kind !== "manual") changed2 = toggle(id, false) || changed2;}
    return changed2;
  }
  function ownedPopovers() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = render.candidate?.topLayer ?? page.committed?.topLayer;
    return top ? [...top.popovers].filter(([id, entry]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.open && (entry.anchorId || anchors.get(id))}).map(([id]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return id}) : [];
  }
  function closeOrphans(ids2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = render.candidate?.topLayer ?? page.committed?.topLayer;
    for (const id of Array.isArray(ids2) ? ids2 : []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const entry = top?.popovers.get(id);
      if (!entry?.open) continue;
      submenus.delete(id);
      settle(id, entry, false);
    }
  }
  function dismissHints(keep2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = page.committed?.topLayer;
    if (!top || !Array.isArray(keep2)) return false;
    let changed2 = false;
    for (const [id, state2] of top.popovers) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (state2.kind === "hint" && state2.open && !keep2.includes(id)) changed2 = toggle(id, false) || changed2;}
    return changed2;
  }
  function invokerHandler(props, identity2, scope2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { popoverTarget: target, onClick, role, keepOpen } = props;
    if (keepOpen !== void 0 && typeof keepOpen !== "boolean") throw Error("VIEW_PROP: keepOpen is a boolean");
    if (target !== void 0) {
      if (typeof target !== "string" || !target.length) throw Error("VIEW_ID: popoverTarget names a popover id");
      collected().invokers.push({ target, identity: identity2, scope: scope2 });
    }
    if (role === "menuitem" && !scope2.length) throw Error('VIEW_PROP: role="menuitem" belongs inside a popover menu');
    if (target === void 0 && (role !== "menuitem" || keepOpen)) return onClick;
    return (event) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      onClick?.(event);
      const menu = role === "menuitem" ? scope2[scope2.length - 1] : void 0;
      if (target !== void 0) toggle(target, !page.committed?.topLayer?.popovers.get(target)?.open, { identity: identity2, scope: scope2, menu });
      else for (const id of menuChain(menu)) {if(__lx_load(__lx_abort,0))throw __lx_abort;toggle(id, false);}
    };
  }
  function interestTrigger(props, identity2, scope2, hoverOnly = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const target = props.interestFor;
    if (target === void 0) return;
    if (typeof target !== "string" || !target.length || target.length > 256 || /\s/.test(target)) throw Error("VIEW_ID: interestFor names a popover id");
    collected().interests.push({ target, identity: identity2, scope: scope2, ...hoverOnly ? { hoverOnly } : {} });
  }
  function interest(target, nth, show6) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = page.committed?.topLayer?.interests.filter((candidate) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return candidate.target === target})[nth];
    return entry ? toggle(target, show6, { identity: entry.identity, scope: entry.scope }) : false;
  }
  function finishTopLayer(tree) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    const top = render.candidate.topLayer;
    for (const identity2 of [...opened.keys()]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (top?.entries.some((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.identity === identity2})) continue;
      opened.delete(identity2);
      const rest = resting.get(identity2);
      if (rest) {
        resting.delete(identity2);
        ((_a2 = render.candidate).dragResets ?? (_a2.dragResets = [])).push(rest);
      }
    }
    if (top) wireInvokers(top, tree);
  }
  function finishTopLayerRow(row) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const top = render.candidate?.topLayer;
    if (top) wireInvokers(top, row);
  }
  var decorations = /* @__PURE__ */ new WeakMap();
  var sameDecoration = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a.length === b.length && a.every((entry, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry[0] === b[i][0] && entry[1] === b[i][1]})};
  function wireInvokers(top, tree) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const path = [];
    const decorate = (node, entries2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const old = decorations.get(node.wire) ?? [];
      if (sameDecoration(old, entries2)) return;
      for (const entry of old) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = node.wire.indexOf(entry);
        if (at >= 0) node.wire.splice(at, 1);
      }
      for (const entry of entries2) {if(__lx_load(__lx_abort,0))throw __lx_abort;node.wire.push(entry);}
      decorations.set(node.wire, entries2);
      for (const at of path) {if(__lx_load(__lx_abort,0))throw __lx_abort;dropSlice(at);}
    };
    const invokers = new Map(top.invokers.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [entry.identity, entry]}));
    const interests = new Map(top.interests.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [entry.identity, entry]}));
    const named6 = /* @__PURE__ */ new Map();
    for (const [id, entry] of top.popovers) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (entry.open && entry.anchorId) named6.set(entry.anchorId, [...named6.get(entry.anchorId) ?? [], id]);}
    const hoverOnly = new Set(top.interests.filter((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.hoverOnly}).map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.identity}));
    const silent = new Set([...top.popovers].filter(([id, entry]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.open && entry.kind === "hint" && hoverOnly.has(anchors.get(id))}).map(([id]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return id}));
    const walk = (node) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      path.push(node);
      const entries2 = [];
      const names = [];
      const anchored = named6.size && typeof node.props?.id === "string" ? named6.get(node.props.id) : void 0;
      if (anchored !== void 0) for (const id of anchored) {if(__lx_load(__lx_abort,0))throw __lx_abort;names.push(anchorName(id));}
      const interest2 = interests.get(node.identity);
      if (interest2) {
        const target = top.popovers.get(interest2.target);
        if (!target) throw Error(`VIEW_ID: interestFor "${interest2.target}" names no popover on this page`);
        if (target.delay) entries2.push(["interestDelay", target.delay]);
        if (target.open && !interest2.hoverOnly && node.props["aria-describedby"] === void 0) entries2.push(["ariaDescribedBy", interest2.target]);
        if (!invokers.has(node.identity) && target.open && !target.anchorId && anchors.get(interest2.target) === node.identity)
          names.push(anchorName(interest2.target));
      }
      const entry = invokers.get(node.identity);
      if (entry && (node.element === "button" || node.element === "link")) {
        const target = top.popovers.get(entry.target);
        if (!target) throw Error(`VIEW_ID: popoverTarget "${entry.target}" names no popover on this page`);
        if (node.props.accessibilityState?.expanded === void 0) entries2.push(["ariaExpanded", +target.open]);
        if (target.menu && !String(node.props.role ?? "").startsWith("menuitem")) entries2.push(["menuTrigger", 1]);
        if (target.open && !target.anchorId && anchors.get(entry.target) === node.identity) names.push(anchorName(entry.target));
      }
      if (names.length) entries2.push(["anchorName", [...new Set(names)].join("\n")]);
      if (node.element === "popover" && silent.has(node.props?.id) && !node.props.ariaHidden) entries2.push(["ariaHidden", 1]);
      if (node.wire) decorate(node, entries2);
      for (const child of node.children ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;walk(child);}
      path.pop();
    };
    walk(tree);
  }
  function closeTopmost(reason = "escape") {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entries2 = (page.committed?.topLayer?.entries ?? []).filter((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.kind !== "manual" || entry.close});
    const top = [...entries2].sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return b.sequence - a.sequence})[0];
    if (!top?.close) return false;
    top.close(reason);
    return true;
  }

  // src/runtime/overlay.js
  var timers = [];
  var nextToken = 1;
  var wakes = /* @__PURE__ */ new Map();
  function overlayTimer(token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const wake = wakes.get(token2);
    if (!wake) return false;
    wakes.delete(token2);
    return wake() === true;
  }
  function escapeOverlay(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return closeTopmost(typeof reason === "string" ? reason : "escape");
  }
  function requestWake(ms, fire2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const token2 = nextToken++;
    wakes.set(token2, fire2);
    timers.push([token2, Math.round(ms)]);
    mark(TIMERS);
  }
  function takeOverlayTimers() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = timers;
    timers = [];
    unmark(TIMERS);
    return JSON.stringify(result2);
  }
  function resetOverlays() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    timers = [];
    wakes = /* @__PURE__ */ new Map();
  }

  // src/runtime/snap.js
  var CEILING_MS = 400;
  var settled2 = /* @__PURE__ */ new Map();
  function resetSnaps() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    settled2 = /* @__PURE__ */ new Map();
  }
  var clock2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Date.now()};
  function controlledSnap(key, index) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (settled2.size === 0) return index;
    const record3 = settled2.get(key);
    if (!record3) return index;
    if (index === record3.index || index !== record3.from) {
      settled2.delete(key);
      return index;
    }
    if (!record3.sent) {
      record3.sent = true;
      if (!open(record3)) render.candidate.invalidateAfterCommit = true;
      return record3.index;
    }
    if (open(record3)) return record3.index;
    settled2.delete(key);
    return index;
  }
  function open(record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (record3.ids.length === 0 || record3.rejected || clock2() >= record3.deadline) return false;
    if (record3.ids.some(actionPending)) return true;
    return render.view?.data === record3.data;
  }
  function snapSettled(key, index, current3, heard) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (index === current3) {
      settled2.delete(key);
      return;
    }
    const first = actionSerial();
    try {
      heard?.();
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const ids2 = [];
      for (let serial = first; serial < actionSerial(); serial++) {if(__lx_load(__lx_abort,0))throw __lx_abort;ids2.push(serial);}
      const record3 = { index, from: current3, ids: ids2, rejected: false, sent: false, data: page.committed?.view?.data, deadline: clock2() + CEILING_MS };
      settled2.set(key, record3);
      page.invalidated = true;
      if (ids2.length) requestWake(CEILING_MS, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (settled2.get(key) !== record3) return false;
        page.invalidated = true;
        return true;
      });
    }
  }
  function snapActionSettled(serial, ok) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (settled2.size === 0) return;
    for (const record3 of settled2.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!record3.ids.includes(serial)) continue;
      if (!ok) record3.rejected = true;
      if (!record3.ids.some(actionPending)) record3.data = page.committed?.view?.data;
      page.invalidated = true;
    }
  }

  // src/runtime/actions.js
  var actionPage = "";
  var probes = /* @__PURE__ */ new Set(["then", "toJSON", "constructor", "prototype", "__proto__", "toString", "valueOf", "inspect", "nodeType", "tagName", "$$typeof", "asymmetricMatch", "_isMockFunction", "@@__IMMUTABLE_ITERABLE__@@", "@@__IMMUTABLE_RECORD__@@"]);
  var catalog = (built, arrived2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new Proxy(Object.freeze(built), {
    get(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!arrived2 || typeof key === "symbol" || has(target, key) || probes.has(key)) return target[key];
      throw Error(`VIEW_ACTION: \`${key}\` is not an action of ${actionPage || "this page"}: the build did not see it`);
    }
  })};
  function setActionPage(page2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof page2 === "string") actionPage = page2;
  }
  var actions = catalog(/* @__PURE__ */ Object.create(null), false);
  var actionEpoch = 0;
  var nextRequest = 1;
  var requests = [];
  var actionErrors = [];
  var queue = (request) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    requests.push(request);
    mark(REQUESTS);
  };
  var pendingActions = /* @__PURE__ */ new Map();
  var activeChannels = /* @__PURE__ */ new Map();
  var actionModes = /* @__PURE__ */ new WeakMap();
  var actionNames = /* @__PURE__ */ new WeakMap();
  var closedChannels = Object.freeze({ open() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    throw Error("VIEW_CHANNEL: bridge not ready");
  } });
  var channels2 = closedChannels;
  function report(error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (actionErrors.length < 32) {
      actionErrors.push(String(error).slice(0, 2048));
      mark(ERRORS);
    }
  }
  var handlerFailure = "";
  var loud = true;
  function setLoudFailures(on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    loud = on === true;
  }
  function loudFailures() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return loud;
  }
  function failHandler(message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (loud) {
      handlerFailure || (handlerFailure = message.slice(0, 2048));
      mark(FAILURE);
    } else report(message);
  }
  function takeHandlerFailure() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = handlerFailure;
    handlerFailure = "";
    unmark(FAILURE);
    return result2;
  }
  function reportHandlerFailure(site, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (requests.length >= 512) return;
    const isError = error instanceof Error;
    queue({
      kind: "failure",
      prop: site ? String(site[0]) : "",
      testId: site && typeof site[2] === "string" ? site[2] : null,
      action: typeof error?.action === "string" ? error.action : null,
      name: isError ? error.name : "Error",
      message: (isError ? error.uiMessage ?? error.message : String(error)).slice(0, 2048)
    });
  }
  var leaveGuards = createLeaveGuards(callLeaveHost, report, (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return failHandler(message)});
  function currentActions() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return { actions, channels: channels2 };
  }
  function actionInfo(action) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const name2 = actionNames.get(action);
    return name2 !== void 0 && has(actions, name2) && actions[name2] === action ? { name: name2, mode: actionModes.get(action) } : void 0;
  }
  function cancelActions() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    actionEpoch++;
    leaveGuards.reset();
    sentTitle = void 0;
    const pending3 = [...pendingActions.values()];
    pendingActions.clear();
    requests = [];
    actions = catalog(/* @__PURE__ */ Object.create(null), false);
    const oldChannels = [...activeChannels.values()];
    activeChannels.clear();
    channels2 = closedChannels;
    for (const { reject } of pending3) {if(__lx_load(__lx_abort,0))throw __lx_abort;reject(bridgeError("E_ABORT", "Page reset"));}
    for (const entry of oldChannels) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const error = bridgeError("E_ABORT", "Page reset");
      entry.reject(error);
      entry.channel.reject(error);
    }
  }
  function resetActions() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    cancelActions();
    actionErrors = [];
    handlerFailure = "";
  }
  var pressEvents = /* @__PURE__ */ new WeakSet();
  var made2 = (event) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.freeze(event);
    pressEvents.add(event);
    return event;
  };
  var stamp = (timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof timeStamp === "number" ? timeStamp : Date.now()};
  var timeEvent = (timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return made2({ timeStamp: stamp(timeStamp) })};
  var clickSources = /* @__PURE__ */ new Set(["touch", "mouse", "pen", "keyboard", "assistive"]);
  var pressEvent = (timeStamp, click) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const event = {
      timeStamp: stamp(timeStamp),
      shiftKey: click?.shiftKey === true,
      altKey: click?.altKey === true,
      metaKey: click?.metaKey === true,
      ctrlKey: click?.ctrlKey === true,
      detail: Number.isInteger(click?.detail) && click.detail > 0 ? click.detail : 1,
      source: clickSources.has(click?.source) ? click.source : "touch"
    };
    const text = click?.text;
    if (text && typeof text.id === "string" && Number.isInteger(text.offset)) event.text = Object.freeze({ id: text.id, offset: text.offset });
    return made2(event);
  };
  var isSignal = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof globalThis.AbortSignal === "function" && value instanceof globalThis.AbortSignal};
  function callArguments(args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (args.length > 2) throw Error("VIEW_ACTION: expected (payload?, { signal? })");
    let [params, options3] = args;
    if (args.length === 1 && isPlainObject(params) && Object.keys(params).length === 1 && isSignal(params.signal)) [params, options3] = [void 0, params];
    if (pressEvents.has(params)) params = void 0;
    if (options3 !== void 0 && !(isPlainObject(options3) && Object.keys(options3).every((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key === "signal"}) && (options3.signal === void 0 || isSignal(options3.signal))))
      throw Error("VIEW_ACTION: call options are { signal?: AbortSignal }");
    return { params, signal: options3?.signal };
  }
  function admit(what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (pendingActions.size + activeChannels.size >= 256 || requests.length >= 256) throw Error(`VIEW_LIMIT: too many pending ${what}`);
  }
  var ActionPromise = class extends Promise {
    static get [Symbol.species]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return Promise;
    }
    then(onFulfilled, onRejected) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this.handled = true;
      return super.then(onFulfilled, onRejected);
    }
  };
  var kindOf2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === null ? "null" : typeof value === "number" ? String(value) : typeof value !== "object" ? typeof value : Array.isArray(value) ? "array" : value.constructor?.name ?? "object"};
  function payload(value, refuse, path, depth, budget, ancestors) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (depth > 64) throw Error("VIEW_LOCAL: value too deep");
    if ((budget.left -= typeof value === "string" ? jsonStringBytes(value, budget.left) : 8) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
    if (value === null || typeof value === "string" || typeof value === "boolean") return value;
    if (typeof value === "number" && Number.isFinite(value)) return value;
    const array = Array.isArray(value);
    const isObj = !array && isPlainObject(value);
    if (array || isObj) {
      const here = path ? path.startsWith("[") ? `argument${path}` : `argument.${path}` : "argument";
      if (ancestors.has(value)) {
        throw Error(`${codeOf(budget.what)}: ${budget.who} payload field ${here} refers back to ${ancestors.get(value)}; send a value without cycles`);
      }
      ancestors.set(value, here);
      try {
        if (array) return Object.freeze(Array.from(value, (v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v === void 0 ? null : payload(v, refuse, `${path}[${i}]`, depth + 1, budget, ancestors)}));
        const out = {};
        for (const [k, v] of Object.entries(value)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (v === void 0) continue;
          if ((budget.left -= jsonStringBytes(k, budget.left) + 1) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
          const nextPath = /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k) ? path ? `${path}.${k}` : k : `${path}[${JSON.stringify(k)}]`;
          const item = payload(v, refuse, nextPath, depth + 1, budget, ancestors);
          if (k === "__proto__") Object.defineProperty(out, k, { value: item, writable: true, enumerable: true, configurable: true });
          else out[k] = item;
        }
        return Object.freeze(out);
      } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
        ancestors.delete(value);
      }
    }
    throw refuse(path, kindOf2(value));
  }
  var codeOf = (what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return what === "read" ? "VIEW_READ" : what === "action" ? "VIEW_ACTION" : "VIEW_CHANNEL"};
  var bounded = (value, what, who) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return payload(
    value,
    (path, kind) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Error(`${codeOf(what)}: ${who} payload ${path ? `field ${path}` : "value"} is not JSON (${kind})`)},
    "",
    0,
    { left: 65536, what, who },
    /* @__PURE__ */ new Map()
  )};
  var callParams = (value, what, who) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === void 0 ? void 0 : bounded(value, what, who)};
  var show2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "number") return String(value);
    try {
      return (JSON.stringify(value) ?? typeof value).slice(0, 40);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return typeof value;
    }
  };
  function configureActions(metadata) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("configure actions");
    const names = metadata?.__names, modes = metadata?.__modes;
    if (!Array.isArray(names) || names.length > 256 || !modes || typeof modes !== "object" || names.some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof name2 !== "string" || !name2 || name2.length > 256 || !has(modes, name2) || !["call", "stream"].includes(modes[name2])}) || new Set(names).size !== names.length)
      throw Error(`VIEW_ACTION: action catalog takes { __names: 0..256 unique non-empty strings (<= 256 chars), __modes: Record<name, 'call'|'stream'> }; got ${show2(metadata)}`);
    cancelActions();
    const epoch3 = actionEpoch, built = /* @__PURE__ */ Object.create(null);
    const reportLive = (cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (epoch3 === actionEpoch) report(cause);
    };
    for (const name2 of names) {if(__lx_load(__lx_abort,0))throw __lx_abort;built[name2] = (...args) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      outsideRender("action");
      if (epoch3 !== actionEpoch) throw bridgeError("E_ABORT", "Stale page action");
      const { params: input, signal } = callArguments(args);
      admit("actions");
      const params = input !== void 0 ? bounded(input, "action", name2) : void 0;
      const id = `ui-action:${nextRequest++}`;
      const encoded = { kind: "req", id, method: name2, params };
      const cancel = (cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!pendingActions.has(id)) return false;
        if (requests.length >= 512) throw Error("VIEW_LIMIT: too many pending cancellations");
        queue({ kind: "cancel", id });
        const entry = pendingActions.get(id);
        pendingActions.delete(id);
        entry.reject(cause);
        return true;
      };
      let canceled = false;
      const onAbort = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        canceled = true;
        cancel(signal.reason);
      };
      const release2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return signal?.removeEventListener("abort", onAbort)};
      if (modes[name2] === "stream") {
        const stream = createStream(id, (cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return cancel(cause ?? bridgeError("E_ABORT", "Stream canceled"))}, reportLive, bridgeError);
        if (signal?.aborted) {
          stream.reject(signal.reason);
          return stream.handle;
        }
        pendingActions.set(id, { ...stream, sequence: -1 });
        queue(encoded);
        if (signal) {
          signal.addEventListener("abort", onAbort, { once: true });
          Promise.prototype.then.call(stream.handle.result, release2, release2);
        }
        return stream.handle;
      }
      let settle5;
      const promise = new ActionPromise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        settle5 = { resolve, reject };
      });
      pendingActions.set(id, {
        resolve(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          release2();
          settle5.resolve(value);
        },
        reject(cause) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          release2();
          if (cause instanceof Error && cause.action === void 0) cause.action = name2;
          settle5.reject(cause);
          Promise.resolve().then(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!promise.handled && !canceled && cause?.code !== "E_ABORT") {
              reportLive(`Unhandled rejection of action '${name2}': ${cause?.message ?? String(cause)}`);
            }
          });
        }
      });
      Promise.prototype.then.call(promise, void 0, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      });
      if (signal?.aborted) {
        pendingActions.delete(id);
        settle5.reject(signal.reason);
        return promise;
      }
      queue(encoded);
      signal?.addEventListener("abort", onAbort, { once: true });
      return promise;
    };}
    for (const name2 of names) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      actionModes.set(built[name2], modes[name2]);
      actionNames.set(built[name2], name2);
    }
    actions = catalog(built, true);
    channels2 = Object.freeze({
      open(topic, params) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("channel");
        if (epoch3 !== actionEpoch) throw bridgeError("E_ABORT", "Stale page channel");
        if (typeof topic !== "string" || !has(built, topic) || topic.includes(".") || modes[topic] !== "call")
          throw Error("VIEW_CHANNEL: expected a page channel handler");
        admit("channels");
        const id = `ui-channel:${nextRequest++}`;
        const encoded = { kind: "ch.open", id, topic, params: params === void 0 ? void 0 : bounded(params, "channel", topic) };
        let outgoing = 0;
        const channel = createChannel(id, (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          outsideRender("channel send");
          const entry = activeChannels.get(id);
          if (epoch3 !== actionEpoch || !entry?.open) throw bridgeError("BRIDGE_STREAM_CLOSED", "Channel is closed");
          if (requests.length >= 256) throw Error("VIEW_LIMIT: too many pending channel frames");
          queue({ kind: "ch.data", id, seq: outgoing, payload: bounded(payload2, "channel", topic) });
          outgoing++;
        }, (failed2, cause) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          outsideRender("channel close");
          if (!activeChannels.has(id)) return;
          const wire = !cause ? failed2 === void 0 ? void 0 : closeError(failed2) : throwableCode2(cause.code) ? { code: cause.code, message: cause.message, ...cause.reason === void 0 ? {} : { reason: cause.reason } } : { code: "E_INTERNAL", message: cause.message, data: { code: cause.code, message: cause.message } };
          if (requests.length >= 512) throw Error("VIEW_LIMIT: too many pending cancellations");
          queue(wire === void 0 ? { kind: "ch.close", id } : { kind: "ch.close", id, error: wire });
          activeChannels.delete(id);
          if (cause) channel.reject(cause);
          else channel.closedHere(wire && Object.freeze(bridgeError(wire.code, wire.message, wire.data, wire.reason)));
        }, reportLive, bridgeError);
        const promise = new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return activeChannels.set(id, { channel, resolve, reject, open: false, sequence: -1 })});
        promise.catch(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        });
        queue(encoded);
        return promise;
      }
    });
  }
  function callLeaveHost(method, params) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("leave control");
    if (!["navigation.setLeaveGuard", "navigation.leave", "navigation.setTitle"].includes(method)) throw Error("VIEW_LEAVE: invalid control");
    admit("actions");
    const id = `ui-action:${nextRequest++}`;
    const quiet = method === "navigation.setTitle";
    const promise = new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return pendingActions.set(id, { resolve, reject, quiet })});
    promise.catch(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    });
    queue({ kind: "req", id, method: `host.${method}`, params });
    return promise;
  }
  function requestNavigation(to) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("link");
    admit("actions");
    const id = `ui-action:${nextRequest++}`;
    const promise = new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return pendingActions.set(id, { resolve, reject })});
    promise.catch(report);
    queue({ kind: "req", id, method: "nav.go", params: bounded(to, "link") });
  }
  var sentTitle;
  function syncPageTitle(title) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const next = typeof title === "string" ? title : null;
    if (next === sentTitle || sentTitle === void 0 && next === null) return;
    sentTitle = next;
    try {
      callLeaveHost("navigation.setTitle", { title: next }).catch(report);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      report(error);
    }
  }
  function requestLeave(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("leave request");
    leaveGuards.request(reason);
  }
  function takeViewEvents() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = requests;
    requests = [];
    unmark(REQUESTS);
    return result2;
  }
  var hasViewEvents = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return requests.length > 0};
  var frameCaps = { req: (m) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return m.method.startsWith("host.") ? "host" : "page"}, "ch.open": () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "page"} };
  function takeActionRequests() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return takeViewEvents().map((message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const frame = { v: 2, ...message };
      if (frameCaps[message.kind]) frame.cap = frameCaps[message.kind](message);
      return JSON.stringify(frame);
    });
  }
  var automationResults = [];
  var result = (entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    automationResults.push(entry);
    mark(AUTOMATION);
  };
  var automationError = (call2, error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return result({ call: call2, error: {
    code: typeof error?.code === "string" ? error.code : "VIEW_ACTION",
    message: String(error?.message ?? error)
  } })};
  function automationAction(call2, name2, payload2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const action = typeof name2 === "string" && has(actions, name2) ? actions[name2] : void 0;
    if (!action) return automationError(call2, { code: "VIEW_ACTION", message: `no page action ${JSON.stringify(name2)}` });
    if (actionModes.get(action) !== "call") return automationError(call2, { code: "VIEW_ACTION", message: `${name2} streams; automation calls only call actions` });
    try {
      (payload2 === void 0 ? action() : action(payload2)).then(
        (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return result({ call: call2, value: value === void 0 ? null : value })},
        (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return automationError(call2, error)}
      );
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      automationError(call2, error);
    }
  }
  function takeAutomationResults() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = automationResults;
    automationResults = [];
    unmark(AUTOMATION);
    return JSON.stringify(result2);
  }
  function takeActionErrors() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = actionErrors;
    actionErrors = [];
    unmark(ERRORS);
    return result2;
  }
  function actionSerial() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return nextRequest;
  }
  function actionPending(serial) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return pendingActions.has(`ui-action:${serial}`);
  }
  function hasActionEpoch(epoch3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return epoch3 === actionEpoch;
  }
  function actionEpochNow() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return actionEpoch;
  }
  function closeError(failed2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { code, message, reason, data } = failed2 ?? {};
    if (typeof code !== "string" || code.length > 256 || message !== void 0 && (typeof message !== "string" || message.length > 2048) || reason !== void 0 && (typeof reason !== "string" || reason.length > 256))
      throw Error("VIEW_CHANNEL: close takes { code: string, message?: string, reason?: string, data? }");
    if (loud && !throwableCode2(code))
      throw Error(`VIEW_CHANNEL: '${code}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_`);
    return { code, message: message ?? code, ...reason === void 0 ? {} : { reason }, ...data === void 0 ? {} : { data: bounded(data, "channel", "close") } };
  }
  var failure = ({ error }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const code = error?.code, message = typeof error?.message === "string" ? error.message : void 0;
    if (typeof code !== "string") return bridgeError("E_INTERNAL", message);
    if (!codeShaped(code)) return bridgeError("E_INTERNAL", message, Object.freeze({ code, ...message === void 0 ? {} : { message } }));
    return bridgeError(
      code,
      message,
      error?.data === void 0 ? void 0 : immutable(error.data),
      typeof error?.reason === "string" ? error.reason : void 0
    );
  };
  function receiveActionResponse(frame) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("response");
    if (frame?.v === 2 && ["ch.ack", "ch.data", "ch.close"].includes(frame.kind)) return receiveChannelFrame(frame);
    if (frame?.v !== 2 || !["res", "event"].includes(frame.kind) || typeof frame.id !== "string" || frame.kind === "res" && typeof frame.ok !== "boolean" || frame.kind === "event" && (!Number.isSafeInteger(frame.seq) || frame.seq < 0))
      throw Error(`VIEW_ACTION: response takes { v: 2, kind: 'res'|'event', id: string, ok: boolean | seq: integer >= 0 }; got ${show2(frame)}`);
    const pending3 = pendingActions.get(frame.id);
    if (!pending3) return false;
    if (frame.kind === "event") {
      if (!pending3.push) throw Error("VIEW_STREAM: event for unary action");
      if (frame.seq <= pending3.sequence || pending3.sequence === -1 && frame.seq !== 0)
        throw Error("VIEW_STREAM: invalid sequence");
      const value2 = immutable(frame.payload ?? null);
      pending3.sequence = frame.seq;
      pending3.push(value2);
      return true;
    }
    const value = frame.ok ? immutable(frame.result ?? null) : failure(frame);
    pendingActions.delete(frame.id);
    if (frame.ok) pending3.resolve(value);
    else pending3.reject(value);
    snapActionSettled(Number(frame.id.slice("ui-action:".length)), frame.ok);
    return !pending3.quiet;
  }
  function receiveChannelFrame(frame) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof frame.id !== "string" || frame.kind === "ch.ack" && typeof frame.ok !== "boolean" || frame.kind === "ch.data" && (!Number.isSafeInteger(frame.seq) || frame.seq < 0) || frame.kind === "ch.close" && frame.error !== void 0 && typeof frame.error?.code !== "string")
      throw Error(`VIEW_CHANNEL: frame takes { v: 2, kind: 'ch.ack'|'ch.data'|'ch.close', id: string, ok?: boolean, seq?: integer >= 0, error?: { code: string, message?: string, reason?: string, data? } }; got ${show2(frame)}`);
    const entry = activeChannels.get(frame.id);
    if (!entry) return false;
    if (frame.kind === "ch.ack") {
      if (entry.open) throw Error("VIEW_CHANNEL: duplicate acknowledgement");
      if (frame.ok) {
        entry.open = true;
        entry.resolve(entry.channel.handle);
      } else {
        const cause = failure(frame);
        activeChannels.delete(frame.id);
        entry.reject(cause);
        entry.channel.reject(cause);
      }
      return true;
    }
    if (!entry.open) throw Error("VIEW_CHANNEL: frame before acknowledgement");
    if (frame.kind === "ch.close") {
      activeChannels.delete(frame.id);
      entry.channel.finish(frame.error === void 0 ? void 0 : failure(frame));
    } else {
      if (frame.seq <= entry.sequence || entry.sequence === -1 && frame.seq !== 0)
        throw Error("VIEW_CHANNEL: invalid sequence");
      const value = immutable(frame.payload ?? null);
      entry.sequence = frame.seq;
      entry.channel.push(value);
    }
    return true;
  }

  // src/runtime/abort.js
  var named2 = (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof globalThis.DOMException === "function") return new globalThis.DOMException(message, name2);
    const error = Error(message);
    error.name = name2;
    return error;
  };
  var token = Symbol("AbortSignal");
  var slots = /* @__PURE__ */ new WeakMap();
  var signals = /* @__PURE__ */ new WeakMap();
  function slot(signal, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = slots.get(signal);
    if (!own2) throw TypeError(`${what}: not an AbortSignal`);
    return own2;
  }
  var created = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new AbortSignal(token)};
  var listenerError = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const thrown2 = sited(error);
    reportHandlerFailure(["abort", "listener", null], thrown2);
    failHandler(`VIEW_HANDLER: an abort listener threw: ${thrown2 instanceof Error ? thrown2.message : String(thrown2)}`);
  };
  function dispatch(signal, own2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const event = Object.freeze({ type: "abort", target: signal, currentTarget: signal, eventPhase: 2, bubbles: false, cancelable: false, defaultPrevented: false, isTrusted: true });
    for (const entry of own2.listeners.slice()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (entry.removed || entry.type !== "abort") continue;
      if (entry.once) remove(own2, entry);
      const fn = entry.callback;
      try {
        if (typeof fn === "function") fn.call(signal, event);
        else if (fn && typeof fn.handleEvent === "function") fn.handleEvent(event);
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        listenerError(error);
      }
    }
  }
  function remove(own2, entry) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    entry.removed = true;
    const at = own2.listeners.indexOf(entry);
    if (at >= 0) own2.listeners.splice(at, 1);
  }
  function finish2(signal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = slots.get(signal);
    for (const source3 of own2.sources ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;slots.get(source3).dependents?.delete(signal);}
    own2.sources = null;
    const algorithms = own2.algorithms;
    own2.algorithms = [];
    for (const algorithm of algorithms) {if(__lx_load(__lx_abort,0))throw __lx_abort;algorithm();}
    dispatch(signal, own2);
  }
  function abortSignal(signal, reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = slots.get(signal);
    if (own2.aborted) return;
    own2.aborted = true;
    own2.reason = reason === void 0 ? named2("AbortError", "This operation was aborted") : reason;
    const dependents = [];
    for (const dependent of own2.dependents ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const theirs = slots.get(dependent);
      if (theirs.aborted) continue;
      theirs.aborted = true;
      theirs.reason = own2.reason;
      dependents.push(dependent);
    }
    own2.dependents = null;
    finish2(signal);
    for (const dependent of dependents) {if(__lx_load(__lx_abort,0))throw __lx_abort;finish2(dependent);}
  }
  var capture = (options3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof options3 === "boolean" ? options3 : !!options3?.capture};
  var AbortSignal = class {
    constructor(key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (key !== token) throw TypeError("Illegal constructor");
      slots.set(this, { aborted: false, reason: void 0, listeners: [], algorithms: [], sources: null, dependents: null, handler: null });
    }
    get aborted() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return slot(this, "AbortSignal.aborted").aborted;
    }
    get reason() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return slot(this, "AbortSignal.reason").reason;
    }
    throwIfAborted() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = slot(this, "AbortSignal.throwIfAborted");
      if (own2.aborted) throw own2.reason;
    }
    get onabort() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return slot(this, "AbortSignal.onabort").handler?.callback ?? null;
    }
    set onabort(fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = slot(this, "AbortSignal.onabort");
      if (typeof fn !== "function") {
        if (own2.handler) remove(own2, own2.handler);
        own2.handler = null;
      } else if (own2.handler) own2.handler.callback = fn;
      else own2.listeners.push(own2.handler = { type: "abort", callback: fn, capture: false, once: false, removed: false });
    }
    addEventListener(type2, callback, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = slot(this, "AbortSignal.addEventListener");
      if (callback == null || own2.aborted) return;
      const settings = typeof options3 === "object" && options3 !== null ? options3 : {};
      const stop = settings.signal;
      if (stop !== void 0 && slot(stop, "addEventListener: signal").aborted) return;
      type2 = String(type2);
      const flag = capture(options3);
      if (own2.listeners.some((entry2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry2 !== own2.handler && entry2.type === type2 && entry2.callback === callback && entry2.capture === flag})) return;
      const entry = { type: type2, callback, capture: flag, once: !!settings.once, removed: false };
      own2.listeners.push(entry);
      if (stop !== void 0) slots.get(stop).algorithms.push(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return remove(own2, entry)});
    }
    removeEventListener(type2, callback, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = slot(this, "AbortSignal.removeEventListener");
      type2 = String(type2);
      const flag = capture(options3);
      const entry = own2.listeners.find((entry2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry2 !== own2.handler && entry2.type === type2 && entry2.callback === callback && entry2.capture === flag});
      if (entry) remove(own2, entry);
    }
    /** An already aborted signal. */
    static abort(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const signal = created();
      const own2 = slots.get(signal);
      own2.aborted = true;
      own2.reason = reason === void 0 ? named2("AbortError", "This operation was aborted") : reason;
      return signal;
    }
    /** Aborts with a `TimeoutError` after `ms` of the page's shown time. */
    static timeout(ms) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof ms !== "number" || !Number.isFinite(ms) || ms < 0) throw TypeError("AbortSignal.timeout: ms must be a non-negative finite number");
      const signal = created();
      pageTimer(ms, "AbortSignal.timeout", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return abortSignal(signal, named2("TimeoutError", "The operation timed out"))});
      return signal;
    }
    /** Aborts with the reason of the first of `signals` to abort. */
    static any(signals2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      var _a2;
      if (signals2 == null || typeof signals2[Symbol.iterator] !== "function") throw TypeError("AbortSignal.any: expected an iterable of AbortSignals");
      const list2 = [...signals2];
      for (const signal of list2) {if(__lx_load(__lx_abort,0))throw __lx_abort;slot(signal, "AbortSignal.any");}
      const result2 = created();
      const own2 = slots.get(result2);
      const first = list2.find((signal) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return slots.get(signal).aborted});
      if (first) {
        own2.aborted = true;
        own2.reason = slots.get(first).reason;
        return result2;
      }
      own2.sources = /* @__PURE__ */ new Set();
      for (const signal of list2) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const source3 of slots.get(signal).sources ?? [signal]) {if(__lx_load(__lx_abort,0))throw __lx_abort;own2.sources.add(source3);}}
      for (const source3 of own2.sources) {if(__lx_load(__lx_abort,0))throw __lx_abort;((_a2 = slots.get(source3)).dependents ?? (_a2.dependents = /* @__PURE__ */ new Set())).add(result2);}
      return result2;
    }
  };
  Object.defineProperty(AbortSignal.prototype, Symbol.toStringTag, { value: "AbortSignal", configurable: true });
  var AbortController2 = class {
    constructor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      signals.set(this, created());
    }
    get signal() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const signal = signals.get(this);
      if (!signal) throw TypeError("AbortController.signal: not an AbortController");
      return signal;
    }
    abort(reason) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      abortSignal(this.signal, reason);
    }
  };
  Object.defineProperty(AbortController2.prototype, Symbol.toStringTag, { value: "AbortController", configurable: true });
  if (typeof globalThis.AbortController !== "function") {
    for (const [name2, value] of [["AbortController", AbortController2], ["AbortSignal", AbortSignal]])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;Object.defineProperty(globalThis, name2, { value, writable: true, configurable: true, enumerable: false });}
  }
  function useAbortSignal() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_HOOK: useAbortSignal takes no arguments");
    const key = hookKey("useAbortSignal");
    const { cell } = cellOf(local2(key, null, "signal"));
    cell.unmount ?? (cell.unmount = unmountSignal());
    render.candidate.resources.set(cell, { resource: cell.unmount, definition: null });
    return cell.unmount.signal;
  }
  function abortReason(message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return bridgeError("E_ABORT", message);
  }
  function unmountSignal() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const controller = new globalThis.AbortController();
    return {
      signal: controller.signal,
      commit() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        controller.abort(abortReason("The component unmounted"));
      }
    };
  }

  // src/runtime/resources.js
  var aborted = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error?.code === "E_ABORT"};
  var settle2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value ?? null};
  function readResource(state2, report2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let definition, mounted = false, ticket = 0, stream, call2, snapshot = state2.value;
    const update = (patch) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      snapshot = { ...snapshot, ...patch };
      state2.set(snapshot);
    };
    const stop = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const old = stream;
      stream = void 0;
      old?.cancel();
      const calling = call2;
      call2 = void 0;
      calling?.abort(abortReason("The read was superseded"));
    };
    const failed2 = (current3, error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (mounted && current3 === ticket) update({ status: "failed", stale: snapshot.value !== null, error: resourceError(error, report2) });
    };
    const reload = async () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!mounted || !definition.action || definition.paused) return;
      stop();
      const current3 = ++ticket;
      update({ status: "pending", stale: snapshot.value !== null, error: null, result: null });
      const params = definition.params === void 0 ? [] : [definition.params];
      if (!definition.stream) {
        const controller = call2 = new AbortController();
        try {
          const value = await definition.action(definition.params, { signal: controller.signal });
          if (call2 === controller) call2 = void 0;
          if (mounted && current3 === ticket) update({ status: "done", stale: false, value: settle2(value), error: null });
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (call2 === controller) call2 = void 0;
          failed2(current3, error);
        }
        return;
      }
      try {
        const opened2 = stream = definition.action(...params);
        onStreamData(opened2, (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (mounted && current3 === ticket) update({ status: "streaming", stale: false, value: settle2(value) });
        });
        const result2 = await opened2.result;
        if (mounted && current3 === ticket) {
          stream = void 0;
          update({ status: "done", result: settle2(result2) });
        }
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (current3 === ticket) stream = void 0;
        failed2(current3, error);
      }
    };
    return {
      get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return snapshot;
      },
      reload,
      commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const changed2 = !definition || definition.action !== next.action || definition.key !== next.key || definition.paused !== next.paused;
        definition = next;
        mounted = true;
        if (!changed2) return;
        ticket++;
        stop();
        if (next.paused) {
          if (snapshot.status === "pending" || snapshot.status === "streaming") update({ status: "idle", stale: false });
        } else if (next.action) void reload();
        else update({ status: "idle", stale: false, value: null, result: null, error: null });
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        mounted = false;
        ticket++;
        stop();
      }
    };
  }
  var unmounted = (report2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze({ ok: false, error: resourceError(bridgeError("E_ABORT", "The component is no longer mounted"), report2) })};
  function actionResource(state2, report2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let definition, mounted = false, ticket = 0, stream, call2, snapshot = state2.value;
    const update = (patch) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      snapshot = { ...snapshot, ...patch };
      state2.set(snapshot);
    };
    const stop = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const old = stream, calling = call2;
      stream = call2 = void 0;
      old?.cancel();
      calling?.abort(abortReason("The call was canceled"));
      return old !== void 0 || calling !== void 0;
    };
    const failureOf = (error, signal) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!signal?.aborted) return resourceError(error, report2);
      if (signal.reason?.name === "TimeoutError") return resourceError(bridgeError("E_TIMEOUT", "The call timed out"), report2);
      return resourceError(aborted(error) ? error : abortReason("The call was canceled"), report2);
    };
    const runStream = async (current3, params, signal) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      update({ status: "pending", value: null, result: null, error: null });
      let local3;
      try {
        const opened2 = stream = definition.action(params, { signal });
        onStreamData(opened2, (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (!mounted || current3 !== ticket) return;
          if (definition.onData) {
            if (snapshot.status !== "streaming") update({ status: "streaming" });
            try {
              definition.onData(value);
            } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
              local3 = resourceError(error, report2);
              stop();
              ticket++;
              update({ status: "failed", error: local3 });
            }
          } else update({ status: "streaming", value: settle2(value) });
        });
        const result2 = settle2(await opened2.result);
        if (local3) return Object.freeze({ ok: false, error: local3 });
        if (mounted && current3 === ticket) {
          stream = void 0;
          update({ status: "done", result: result2 });
        }
        return Object.freeze({ ok: true, value: result2 });
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (local3) return Object.freeze({ ok: false, error: local3 });
        const failure2 = failureOf(error, signal);
        if (mounted && current3 === ticket) {
          stream = void 0;
          update(aborted(failure2) ? { status: "canceled" } : { status: "failed", error: failure2 });
        }
        return Object.freeze({ ok: false, error: failure2 });
      }
    };
    return {
      get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return snapshot;
      },
      async run(...args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const { params, signal: given } = callArguments(args);
        if (!mounted || !definition.action) return unmounted(report2);
        stop();
        const current3 = ++ticket;
        const controller = new AbortController();
        const signal = controller.signal;
        const forward = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return controller.abort(given.reason)};
        if (given?.aborted) forward();
        else given?.addEventListener("abort", forward, { once: true });
        try {
          if (definition.stream) return await runStream(current3, params, signal);
          call2 = controller;
          update({ status: "pending", value: null, error: null });
          try {
            const value = settle2(await definition.action(params, { signal }));
            if (call2 === controller) call2 = void 0;
            if (mounted && current3 === ticket) update({ status: "done", value });
            return Object.freeze({ ok: true, value });
          } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (call2 === controller) call2 = void 0;
            const failure2 = failureOf(error, signal);
            if (mounted && current3 === ticket) update(aborted(failure2) ? { status: "canceled" } : { status: "failed", error: failure2 });
            return Object.freeze({ ok: false, error: failure2 });
          }
        } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
          given?.removeEventListener("abort", forward);
        }
      },
      cancel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!stop()) return;
        ticket++;
        update({ status: "canceled" });
      },
      commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (definition && definition.action !== next.action) {
          ticket++;
          stop();
          update({ status: "idle", value: null, result: null, error: null });
        }
        definition = next;
        mounted = true;
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        mounted = false;
        ticket++;
        stop();
      }
    };
  }

  // src/runtime/channel-resource.js
  function channelResource(state2, report2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let definition, channel, ticket = 0, mounted = false, rendered;
    let snapshot = state2.value;
    const update = (patch) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      snapshot = { ...snapshot, ...patch };
      state2.set(snapshot);
    };
    const close2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      ticket++;
      const old = channel;
      channel = void 0;
      if (old || snapshot.status === "connecting") update({ status: "closed" });
      old?.close();
    };
    const connect = async () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!mounted || !definition.topic || snapshot.status === "connecting" || snapshot.status === "connected") return;
      const current3 = ++ticket;
      update({ status: "connecting", error: null });
      try {
        const opened2 = await definition.channels.open(definition.topic, definition.params);
        if (!mounted || current3 !== ticket) {
          opened2.close();
          return;
        }
        channel = opened2;
        update({ status: "connected" });
        opened2.onData((value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (!mounted || current3 !== ticket) return;
          if (definition.onData) definition.onData(value);
          else update({ value: value ?? null });
        });
        opened2.closed.then(({ error }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (mounted && current3 === ticket) {
            channel = void 0;
            if (error) update({ status: "failed", error: resourceError(error, report2) });
            else if (snapshot.status !== "failed") update({ status: "closed" });
          }
        });
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (mounted && current3 === ticket) {
          update({ status: "failed", error: resourceError(error, report2) });
        }
      }
    };
    const fresh2 = { status: "connecting", value: null, error: null };
    return {
      get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const ahead = render.active && rendered !== void 0 && definition && rendered !== sessionOf(definition);
        return ahead ? fresh2 : snapshot;
      },
      render(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        rendered = sessionOf(next);
      },
      connect,
      close: close2,
      send(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!mounted || !channel) throw bridgeError("BRIDGE_STREAM_CLOSED", "Channel is closed");
        channel.send(value);
      },
      commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const changed2 = !definition || definition.topic !== next.topic || definition.key !== next.key || definition.channels !== next.channels;
        const newSession = !definition || sessionOf(definition) !== sessionOf(next);
        definition = next;
        rendered = void 0;
        if (changed2) {
          try {
            close2();
          } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            report2(error);
          }
          if (newSession && (snapshot.value !== null || snapshot.error !== null)) update({ value: null, error: null });
          mounted = true;
          connect().catch(report2);
        }
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        mounted = false;
        try {
          close2();
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          report2(error);
        }
      }
    };
  }
  var sessionOf = ({ topic, key }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${topic}\0${key}`};

  // src/runtime/hot-swap.js
  var enabled = false;
  var saved = null;
  var composed = /* @__PURE__ */ new WeakMap();
  function compose(fn, seen) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (seen.has(fn)) return "";
    seen.add(fn);
    let signature = fn.__lxsig;
    let hooks = [];
    try {
      hooks = typeof fn.__lxhooks === "function" ? fn.__lxhooks() : [];
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
    }
    for (const hook of hooks) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (typeof hook === "function" && typeof hook.__lxsig === "string") signature += `
${compose(hook, seen)}`;}
    return signature;
  }
  function signatureOf(fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!enabled || typeof fn !== "function" || typeof fn.__lxsig !== "string") return void 0;
    let signature = composed.get(fn);
    if (signature === void 0) composed.set(fn, signature = compose(fn, /* @__PURE__ */ new Set()));
    return signature;
  }
  function enterScope(scope2, fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    const signature = signatureOf(fn);
    const before = signature === void 0 ? void 0 : page.swap?.signatures.get(scope2);
    if (before !== void 0 && before !== signature) ((_a2 = render.candidate).fresh ?? (_a2.fresh = [])).push(scope2);
    return signature;
  }
  function freshScope(scope2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const fresh2 = render.candidate?.fresh;
    if (!fresh2) return false;
    for (const prefix of fresh2) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (scope2 === prefix || scope2.startsWith(prefix) && scope2[prefix.length] === "/") return true;}
    return false;
  }
  function begin() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const signatures = /* @__PURE__ */ new Map();
    for (const [key, cell] of page.locals) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (typeof cell.sig === "string") signatures.set(JSON.parse(key)[0], cell.sig);}
    saved = {
      globals: Reflect.ownKeys(globalThis).map((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [key, Object.getOwnPropertyDescriptor(globalThis, key)]}),
      classes: configuredClasses(),
      fonts: configuredFonts(),
      sourceMap: configuredSourceMap(),
      swap: page.swap,
      candidate: render.candidate,
      pending: page.pending,
      updates: new Map(page.updates),
      names: takeComponentNames()
    };
    page.swap = { signatures };
  }
  var same3 = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a.value === b.value && a.get === b.get && a.set === b.set && a.writable === b.writable && a.enumerable === b.enumerable && a.configurable === b.configurable};
  function rollback() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!saved) return;
    const { globals, classes, fonts, sourceMap: sourceMap2, swap, candidate, pending: pending3, updates, names } = saved;
    saved = null;
    const before = new Map(globals);
    for (const key of Reflect.ownKeys(globalThis)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (before.has(key)) continue;
      try {
        delete globalThis[key];
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      }
    }
    for (const [key, descriptor] of globals) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = Object.getOwnPropertyDescriptor(globalThis, key);
      if (now3 && same3(now3, descriptor)) continue;
      try {
        Object.defineProperty(globalThis, key, descriptor);
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      }
    }
    configureClasses(classes);
    configureFonts(...fonts);
    configureSourceMap(sourceMap2);
    restoreComponentNames(names);
    page.swap = swap;
    render.candidate = candidate;
    page.pending = pending3;
    page.updates.clear();
    for (const [cell, value] of updates) {if(__lx_load(__lx_abort,0))throw __lx_abort;page.updates.set(cell, value);}
  }
  function settle3() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    saved = null;
  }
  function enableHotSwap() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    enabled = true;
    globalThis.__lingxiaHotSwap ?? (globalThis.__lingxiaHotSwap = Object.freeze({ begin, rollback, settle: settle3 }));
  }

  // src/runtime/hooks.js
  var SIZE_CLASS_CONTEXT_ID = "@lingxia/view:SizeClassScope";
  var SizeClassContext = createContext(null);
  Object.defineProperty(SizeClassContext, "__lxid", { value: SIZE_CLASS_CONTEXT_ID });
  function SizeClassScope({ value, children }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value !== "compact" && value !== "regular")
      throw Error('VIEW_PROP: SizeClassScope value must be "compact" or "regular"');
    return h(SizeClassContext.Provider, { value }, children);
  }
  function scopedSizeClass(contexts2 = render.contexts, track2 = true) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = lookup(contexts2, SIZE_CLASS_CONTEXT_ID);
    if (!entry) return void 0;
    if (track2) noteContext(SIZE_CLASS_CONTEXT_ID, SizeClassContext, entry.value);
    return entry.value;
  }
  var bindings = /* @__PURE__ */ new WeakMap();
  function cellOf(binding) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return bindings.get(binding);
  }
  function hookIn(key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.hookPath.push(key);
  }
  function hookOut(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    render.hookPath.pop();
    return value;
  }
  function hookKey(what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active || render.scope === null) throw Error(`VIEW_SCOPE: ${what} outside render`);
    const { candidate, scope: scope2, hookPath } = render;
    let key;
    if (hookPath.length) key = hookPath.join("/");
    else {
      const counts = candidate.hookOrder ?? (candidate.hookOrder = /* @__PURE__ */ new Map());
      const order = counts.get(scope2) ?? 0;
      counts.set(scope2, order + 1);
      key = `~${order}`;
    }
    const site = `${scope2}\0${key}`;
    if (candidate.hookSites.has(site))
      throw Error(`VIEW_HOOK: ${what} at ${JSON.stringify(key)} ran twice in one render of ${scope2}; call a function that holds hooks once, or make it a component`);
    candidate.hookSites.add(site);
    return key;
  }
  function local2(key, initial2, kind = "") {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active || render.scope === null || typeof key !== "string" || !key || key.length > 1024)
      throw Error("VIEW_SCOPE: invalid local state");
    const { candidate, scope: scope2 } = render;
    const id = JSON.stringify(kind ? [scope2, kind, key] : [scope2, key]);
    const kept2 = page.swap !== null && freshScope(scope2) ? void 0 : render.lookupLocals?.get(id) ?? page.locals.get(id) ?? page.pending.get(id);
    const cell = candidate.locals.get(id) ?? kept2 ?? newCell(initial2);
    candidate.locals.set(id, cell);
    for (const collector of render.collectors) {if(__lx_load(__lx_abort,0))throw __lx_abort;collector.set(id, cell);}
    if (cell.binding) return cell.binding;
    const binding = cell.binding = Object.freeze({
      get value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (render.active) noteRead(cell);
        return page.updates.has(cell) ? page.updates.get(cell) : cell.value;
      },
      set(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("state mutation");
        if (page.locals.get(id) !== cell && render.candidate?.locals.get(id) !== cell) return;
        if (typeof value === "function") value = value(page.updates.has(cell) ? page.updates.get(cell) : cell.value);
        page.updates.set(cell, immutable(value, 0, true));
        cell.echo = void 0;
        cell.writes = (cell.writes ?? 0) + 1;
      }
    });
    bindings.set(binding, { key: id, cell });
    return binding;
  }
  function newCell(initial2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const cell = { value: immutable(initial2, 0, true) };
    if (render.sig !== void 0) cell.sig = render.sig;
    return cell;
  }
  function editorEcho(binding, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    binding.set(value);
    const entry = bindings.get(binding);
    if (entry && typeof value === "string") entry.cell.echo = value;
  }
  function editorText(binding) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { cell } = bindings.get(binding);
    const value = page.updates.has(cell) ? page.updates.get(cell) : cell.value;
    return { value, own: value === cell.value || value === cell.echo, writes: cell.writes ?? 0 };
  }
  function editorWrite(binding, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { cell } = bindings.get(binding);
    page.updates.set(cell, immutable(value, 0, true));
  }
  function useRef(initial2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length !== 1) throw Error("VIEW_LOCAL: useRef takes (initial)");
    const { cell } = bindings.get(local2(hookKey("useRef"), null));
    return cell.ref ?? (cell.ref = Object.seal({ current: initial2 }));
  }
  function useLocal(initial2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length !== 1) throw Error("VIEW_LOCAL: useLocal takes (initial)");
    return local2(hookKey("useLocal"), initial2);
  }
  function hashId(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let a = 2166136261, b = 2538058380;
    for (let i = 0; i < text.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const c = text.charCodeAt(i);
      a = Math.imul(a ^ c, 16777619) >>> 0;
      b = Math.imul(b ^ c, 16777619) >>> 0;
    }
    return a.toString(36) + b.toString(36);
  }
  function useId() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const text = `${render.scope}\0${hookKey("useId")}`;
    let id = ids.get(text);
    if (id === void 0) {
      if (ids.size >= 4096) ids.delete(ids.keys().next().value);
      ids.set(text, id = `lx-${hashId(text)}`);
    }
    return id;
  }
  var siteName = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `lx-${hashId(`${render.scope}\0${key}`)}`};
  var ids = /* @__PURE__ */ new Map();
  function hasLocalUpdates() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return page.updates.size > 0 || page.invalidated === true;
  }
  function useView() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active) throw Error("VIEW_SCOPE: useView outside render");
    return viewTracked(authorView(render.view));
  }
  var authorViews = /* @__PURE__ */ new WeakMap();
  function authorView(view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!view2 || typeof view2 !== "object") return view2;
    let author = authorViews.get(view2);
    if (!author) authorViews.set(view2, author = Object.freeze({ data: view2.data, actions: view2.actions }));
    return author;
  }
  var trackedViews = /* @__PURE__ */ new WeakMap();
  function viewTracked(view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let proxy = trackedViews.get(view2);
    if (proxy) return proxy;
    const whole = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.readsView = true;
      noteView();
    };
    proxy = new Proxy(view2, {
      get(target, key, receiver) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        whole();
        return Reflect.get(target, key, receiver);
      },
      has(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        whole();
        return Reflect.has(target, key);
      },
      ownKeys(target) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        whole();
        return Reflect.ownKeys(target);
      },
      getOwnPropertyDescriptor(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        whole();
        return Reflect.getOwnPropertyDescriptor(target, key);
      },
      set() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        throw TypeError("VIEW_SCOPE: the View is read-only");
      },
      defineProperty() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        throw TypeError("VIEW_SCOPE: the View is read-only");
      },
      deleteProperty() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        throw TypeError("VIEW_SCOPE: the View is read-only");
      }
    });
    trackedViews.set(view2, proxy);
    return proxy;
  }
  function useEnv() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active) throw Error("VIEW_SCOPE: useEnv outside render");
    return fieldTracked(scopedEnv()?.env ?? render.view.env);
  }
  var tracked = /* @__PURE__ */ new WeakMap();
  function fieldTracked(env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!env || typeof env !== "object") return env;
    let proxy = tracked.get(env);
    if (!proxy) tracked.set(env, proxy = new Proxy(env, {
      get(target, key, receiver) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof key === "string" && !comparing) noteEnv(key);
        return Reflect.get(target, key, receiver);
      },
      has(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof key === "string" && !comparing) noteEnv(key);
        return Reflect.has(target, key);
      },
      ownKeys(target) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) noteEnv("*");
        return Reflect.ownKeys(target);
      }
    }));
    return proxy;
  }
  function scopedEnv() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const scoped = scopedSizeClass();
    const raw = envOf(render.view);
    if (!scoped || !raw || raw.sizeClass === scoped) return void 0;
    const base = Object.freeze({ ...raw, sizeClass: scoped });
    const env = rawEnvs.has(render.view) ? new Proxy(base, {
      get(target, key, receiver) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) markRead(key, true);
        return Reflect.get(target, key, receiver);
      },
      has(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) markRead(key, true);
        return Reflect.has(target, key);
      },
      ownKeys(target) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) {
          hostContextRead = true;
          appearanceRead = true;
          viewportRead = true;
          capsuleRead = true;
        }
        return Reflect.ownKeys(target);
      }
    }) : base;
    return { env, base };
  }
  function pageAction(action, code, modes) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (action === void 0 && !Object.keys(render.view.actions).length) return void 0;
    const info = typeof action === "function" ? actionInfo(action) : void 0;
    if (!info || !modes.includes(info.mode) || info.name.includes("."))
      throw Error(`${code}: expected ${modes.length > 1 ? "an" : "a unary"} action from view.actions`);
    return { action, name: info.name, stream: info.mode === "stream" };
  }
  function options2(value, keys2, code, shape) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === void 0) return {};
    if (!value || typeof value !== "object" || Array.isArray(value) || Object.keys(value).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !keys2.includes(key)}))
      throw Error(`${code}: expected ${shape}`);
    if (value.enabled !== void 0 && typeof value.enabled !== "boolean") throw Error(`${code}: enabled is a boolean`);
    if (value.onData !== void 0 && typeof value.onData !== "function") throw Error(`${code}: onData is a function`);
    return value;
  }
  function own(key, initial2, kind, create, definition) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const binding = local2(key, initial2, kind);
    const { key: id, cell } = bindings.get(binding);
    const state2 = { get value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return binding.value;
    }, set(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (page.locals.get(id) === cell || render.candidate?.locals.get(id) === cell) binding.set(value);
    } };
    const resource = page.resources.get(cell) ?? create(state2);
    render.candidate.resources.set(cell, { resource, definition });
    return resource;
  }
  var guard = (what, fn) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (...args) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender(what);
    return fn(...args);
  }};
  var inFlight = (status) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return status === "pending" || status === "streaming" || status === "connecting"};
  var views = /* @__PURE__ */ new WeakMap();
  function view(resource, fields3, methods) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let shapes = views.get(resource);
    if (!shapes) views.set(resource, shapes = /* @__PURE__ */ new Map());
    const shape = fields3.join();
    if (!shapes.has(shape)) shapes.set(shape, build(resource, fields3, methods()));
    return shapes.get(shape);
  }
  function build(resource, fields3, methods) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = {};
    for (const field2 of fields3) {if(__lx_load(__lx_abort,0))throw __lx_abort;Object.defineProperty(out, field2, { enumerable: true, get: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return resource.state[field2]} });}
    Object.defineProperty(out, "pending", { enumerable: true, get: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return inFlight(resource.state.status)} });
    return Object.freeze(Object.assign(out, methods));
  }
  function useRead(action, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useRead");
    if (arguments.length > 2) throw Error("VIEW_READ: useRead takes (action, { params, enabled })");
    const { params, enabled: enabled2 = true } = options2(settings, ["params", "enabled"], "VIEW_READ", "{ params?, enabled? }");
    const target = pageAction(action, "VIEW_READ", ["call", "stream"]);
    const payload2 = callParams(params, "read", target?.name ?? "useRead");
    const resource = own(
      key,
      { status: "idle", stale: false, value: null, result: null, error: null },
      "read",
      (state2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return readResource(state2, report)},
      { action: target?.action, stream: target?.stream, paused: !enabled2, params: payload2, key: JSON.stringify(payload2) }
    );
    return view(
      resource,
      target?.stream ? ["status", "stale", "value", "result", "error"] : ["status", "stale", "value", "error"],
      () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ reload: guard("read reload", resource.reload) })}
    );
  }
  function useAction(action, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useAction");
    if (arguments.length > 2) throw Error("VIEW_ACTION: useAction takes (action, { onData })");
    const target = pageAction(action, "VIEW_ACTION", ["call", "stream"]);
    const { onData } = options2(settings, target?.stream === false ? [] : ["onData"], "VIEW_ACTION", target?.stream === false ? "no options for a unary action" : "{ onData? }");
    const resource = own(key, { status: "idle", value: null, result: null, error: null }, "action", (state2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return actionResource(state2, report)}, { action: target?.action, stream: target?.stream, onData });
    const methods = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ run: guard("action run", resource.run), cancel: guard("action cancel", resource.cancel) })};
    if (!target?.stream) return view(resource, ["status", "value", "error"], methods);
    return view(resource, onData ? ["status", "result", "error"] : ["status", "value", "result", "error"], methods);
  }
  function useChannel(action, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useChannel");
    if (arguments.length > 2) throw Error("VIEW_CHANNEL: useChannel takes (action, { params, onData })");
    const { params: given, onData } = options2(settings, ["params", "onData"], "VIEW_CHANNEL", "{ params?, onData? }");
    const target = pageAction(action, "VIEW_CHANNEL", ["call"]);
    const params = callParams(given, "channel", target?.name ?? "useChannel");
    const resource = own(
      key,
      { status: "closed", value: null, error: null },
      "channel",
      (state2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return channelResource(state2, report)},
      { topic: target?.name, params, key: JSON.stringify(params), onData, channels: render.view.channels }
    );
    resource.render({ topic: target?.name, key: JSON.stringify(params) });
    return view(resource, onData ? ["status", "error"] : ["status", "value", "error"], () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
      connect: guard("channel resource mutation", resource.connect),
      close: guard("channel resource mutation", resource.close),
      send: guard("channel resource mutation", resource.send)
    })});
  }
  function useConfirmLeave(settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useConfirmLeave");
    const { enabled: enabled2 = true } = options2(settings, ["enabled"], "VIEW_LEAVE", "{ enabled? }");
    const resource = own(key, { leaving: null, error: null }, "leave", leaveGuards.resource, { enabled: enabled2 });
    if (views.has(resource)) return views.get(resource);
    const out = Object.freeze({
      get leaving() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return resource.state.leaving;
      },
      get error() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return resource.state.error;
      },
      leave: guard("leave mutation", resource.leave),
      stay: guard("leave mutation", resource.stay),
      request: guard("leave mutation", resource.request)
    });
    views.set(resource, out);
    return out;
  }
  function useBackHandler(onBack, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useBackHandler");
    if (typeof onBack !== "function") throw Error("VIEW_BACK: useBackHandler takes (onBack, { enabled })");
    const { enabled: enabled2 = true } = options2(settings, ["enabled"], "VIEW_BACK", "{ enabled? }");
    own(key, null, "back", leaveGuards.backHandler, { enabled: enabled2, onBack });
  }
  var hostContextKeys = /* @__PURE__ */ new Set(["sizeClass", "canDock"]);
  var hostContextRead = false;
  var appearanceKeys = /* @__PURE__ */ new Set(["appearance", "highContrast"]);
  var appearanceRead = false;
  var viewportRead = false;
  var capsuleRead = false;
  function noteViewportRead() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    viewportRead = true;
  }
  function markRead(key, scoped = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (hostContextKeys.has(key) && !(scoped && key === "sizeClass")) hostContextRead = true;
    if (appearanceKeys.has(key)) appearanceRead = true;
    if (key === "viewport") viewportRead = true;
    if (key === "capsule") capsuleRead = true;
  }
  var comparing = 0;
  function withoutReads(compare2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    comparing++;
    try {
      return compare2();
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      comparing--;
    }
  }
  var rawEnvs = /* @__PURE__ */ new WeakMap();
  var lastData;
  var lastRevision = null;
  function syncData(from, revision, ops) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (lastData === void 0 || lastRevision !== from) return false;
    try {
      lastData = applyPatch(lastData, ops);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      lastRevision = null;
      return false;
    }
    lastRevision = revision;
    return true;
  }
  function withLogicalEdges(edges, rtl) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!edges || typeof edges !== "object") return edges;
    const inlineStart = rtl ? edges.right : edges.left;
    const inlineEnd = rtl ? edges.left : edges.right;
    if (edges.inlineStart === inlineStart && edges.inlineEnd === inlineEnd) return edges;
    return Object.freeze({
      ...edges,
      inlineStart,
      inlineEnd
    });
  }
  var SUNDAY_REGIONS = /* @__PURE__ */ new Set(["AG", "AS", "BR", "BS", "BT", "BW", "BZ", "CA", "CO", "DM", "DO", "ET", "GT", "GU", "HK", "HN", "ID", "IL", "IN", "JM", "JP", "KE", "KH", "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ", "NI", "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY", "SA", "SG", "SV", "TH", "TT", "TW", "UM", "US", "VE", "VI", "WS", "YE", "ZA", "ZW"]);
  var SATURDAY_REGIONS = /* @__PURE__ */ new Set(["AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY"]);
  var TWELVE_HOUR_REGIONS = /* @__PURE__ */ new Set(["AE", "AU", "BD", "BH", "CA", "CO", "DO", "EG", "GT", "HK", "HN", "IN", "IQ", "JO", "KR", "KW", "MX", "MY", "NI", "NZ", "OM", "PA", "PH", "PK", "PR", "QA", "SA", "SV", "TW", "US", "VE"]);
  function localeRegion(locale) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parts2 = typeof locale === "string" ? locale.split(/[-_]/) : [];
    const language = (parts2[0] ?? "").toLowerCase();
    let script;
    for (let i = 1; i < parts2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const part = parts2[i];
      if (/^[A-Za-z]{2}$/.test(part)) return part.toUpperCase();
      if (part.length === 4) script = part.toLowerCase();
    }
    if (language === "zh") return script === "hant" ? "TW" : "CN";
    if (language === "ja") return "JP";
    if (language === "ko") return "KR";
    if (language === "he" || language === "iw") return "IL";
    if (language === "ar") return "EG";
    if (language === "hi") return "IN";
    if (language === "pt") return "BR";
    if (language === "en" || language === "") return "US";
    return "";
  }
  var localeDefaultsCache = /* @__PURE__ */ new Map();
  function localeDefaults(locale) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = typeof locale === "string" ? locale : "";
    let entry = localeDefaultsCache.get(key);
    if (entry === void 0) {
      const region = localeRegion(key);
      entry = {
        hourCycle: TWELVE_HOUR_REGIONS.has(region) ? "h12" : "h23",
        firstWeekday: SUNDAY_REGIONS.has(region) ? 7 : SATURDAY_REGIONS.has(region) ? 6 : 1
      };
      if (localeDefaultsCache.size >= 32) localeDefaultsCache.delete(localeDefaultsCache.keys().next().value);
      localeDefaultsCache.set(key, entry);
    }
    return entry;
  }
  var normalizedEnvs = /* @__PURE__ */ new WeakSet();
  function normalizeEnv(env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!env || typeof env !== "object" || normalizedEnvs.has(env)) return env;
    const rtl = env.direction === "rtl";
    const insets = env.insets ? withLogicalEdges(env.insets, rtl) : void 0;
    const safeArea = env.safeArea ? withLogicalEdges(env.safeArea, rtl) : insets;
    const hinge = env.hinge ?? null;
    const capsule = env.capsule ?? null;
    const reducedMotion = env.reducedMotion ?? (env.motionScale === 0 ? true : false);
    const highContrast = env.highContrast ?? false;
    const motionScale = env.motionScale ?? 1;
    const timeZone = env.timeZone ?? "UTC";
    let hourCycle = env.hourCycle;
    let firstWeekday = env.firstWeekday;
    if (hourCycle === void 0 || firstWeekday === void 0) {
      const defaults = localeDefaults(env.language);
      hourCycle ?? (hourCycle = defaults.hourCycle);
      firstWeekday ?? (firstWeekday = defaults.firstWeekday);
    }
    const textScale = env.textScale ?? 1;
    const canDock = env.canDock ?? false;
    const sizeClass = env.sizeClass ?? (env.viewport && typeof env.viewport.width === "number" ? env.viewport.width < 600 ? "compact" : "regular" : void 0);
    if (insets === env.insets && safeArea === env.safeArea && env.hinge === hinge && env.capsule === capsule && env.reducedMotion === reducedMotion && env.highContrast === highContrast && env.motionScale === motionScale && env.timeZone === timeZone && env.hourCycle === hourCycle && env.firstWeekday === firstWeekday && env.textScale === textScale && env.canDock === canDock && env.sizeClass === sizeClass) {
      normalizedEnvs.add(env);
      return env;
    }
    const out = {
      ...env,
      hinge,
      capsule,
      reducedMotion,
      highContrast,
      motionScale,
      timeZone,
      hourCycle,
      firstWeekday,
      textScale,
      canDock
    };
    if (insets !== void 0) out.insets = insets;
    if (safeArea !== void 0) out.safeArea = safeArea;
    if (sizeClass !== void 0) out.sizeClass = sizeClass;
    normalizedEnvs.add(out);
    return out;
  }
  function ensureNormalizedView(view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!view2 || typeof view2 !== "object" || rawEnvs.has(view2) || !view2.env || typeof view2.env !== "object") return view2;
    const env = normalizeEnv(view2.env);
    return env === view2.env ? view2 : { ...view2, env };
  }
  function createView(data, env, revision) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { actions: actions2, channels: channels3 } = currentActions();
    hostContextRead = false;
    const frozen2 = immutable(normalizeEnv(env));
    const watched = frozen2 && typeof frozen2 === "object" ? new Proxy(frozen2, {
      get(target, key, receiver) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) markRead(key);
        return Reflect.get(target, key, receiver);
      },
      has(target, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) markRead(key);
        return Reflect.has(target, key);
      },
      ownKeys(target) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!comparing) {
          hostContextRead = true;
          appearanceRead = true;
          viewportRead = true;
          capsuleRead = true;
        }
        return Reflect.ownKeys(target);
      }
    }) : frozen2;
    const view2 = Object.freeze({ data: data === void 0 ? lastData : shared(data, lastData), env: watched, actions: actions2, channels: channels3 });
    if (data !== void 0) lastRevision = typeof revision === "number" ? revision : null;
    lastData = view2.data;
    rawEnvs.set(view2, frozen2);
    return view2;
  }
  var envOf = (view2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (view2 && rawEnvs.get(view2)) ?? view2?.env};
  var envReads = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (hostContextRead || classesReadSizeClass() ? 1 : 0) | (appearanceRead || classesReadTheme() ? 2 : 0) | (clockStep() === 1e3 ? 4 : clockStep() ? 8 : 0) | (viewportRead || classesReadViewport() ? 16 : 0) | (capsuleRead ? 64 : 0)};
  function resetEnvReads() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    appearanceRead = false;
    viewportRead = false;
    capsuleRead = false;
  }

  // src/runtime/timers.js
  var { timerMs, everyMs, timers: maxTimers } = limits;
  var list = [];
  var seq = 0;
  var shown = 0;
  var turn = null;
  var sent;
  function clock3() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (turn !== null) return turn;
    const at = globalThis.__lingxiaShownTime?.();
    if (typeof at === "number" && at > shown) shown = at;
    return shown;
  }
  function publish() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (turn !== null) return;
    const due2 = list.length ? list[0].due : -1;
    if (due2 === sent) return;
    sent = due2;
    globalThis.__lingxiaTimersDue?.(due2);
  }
  function schedule(owner, ms) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    scheduleAt(owner, clock3() + ms);
  }
  function scheduleAt(owner, due2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = { due: due2, seq: seq++, owner };
    let at = list.length;
    while (at > 0 && list[at - 1].due > entry.due) {if(__lx_load(__lx_abort,0))throw __lx_abort;at--;}
    list.splice(at, 0, entry);
    owner.entry = entry;
    publish();
  }
  function unschedule(owner, quiet = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!owner.entry) return;
    const at = list.indexOf(owner.entry);
    if (at >= 0) list.splice(at, 1);
    owner.entry = null;
    if (!quiet) publish();
  }
  var show3 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      return (JSON.stringify(value) ?? typeof value).slice(0, 40);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return typeof value;
    }
  };
  function duration(ms, what, least) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof ms !== "number" || !Number.isFinite(ms) || ms < 0)
      throw Error(`VIEW_TIMER: ${what} takes a duration in ms from ${least} to ${timerMs}; got ${show3(ms)}`);
    const whole = Math.round(ms);
    if (whole > timerMs)
      throw Error(`VIEW_TIMER: ${what} waits at most ${timerMs} ms; for a longer wait keep the deadline and read useNow, or wait in Logic`);
    if (whole < least)
      throw Error(`VIEW_TIMER: useEvery repeats at most every ${everyMs} ms; got ${whole}. Faster repetition is motion: a transition, a spring, animate-* or a canvas paintFrame`);
    return whole;
  }
  function room(what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (list.length >= maxTimers)
      throw Error(`VIEW_TIMER: ${what}: the page already has ${maxTimers} timers pending`);
  }
  var messageOf = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error instanceof Error ? `${error.name === "Error" ? "" : `${error.name}: `}${error.message}` : String(error)};
  function call(owner, fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const before = new Map(page.updates);
    const fail4 = (thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const error = sited(thrown2);
      reportHandlerFailure([owner.kind, "timer", null], error);
      failHandler(`VIEW_HANDLER: ${owner.where} threw: ${messageOf(error)}`);
    };
    try {
      const epoch3 = actionEpochNow();
      const result2 = fn();
      if (result2 && typeof result2.then === "function") Promise.resolve(result2).catch((thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (hasActionEpoch(epoch3)) fail4(thrown2);
      });
    } catch (thrown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      page.updates.clear();
      for (const [cell, value] of before) {if(__lx_load(__lx_abort,0))throw __lx_abort;page.updates.set(cell, value);}
      fail4(thrown2);
    }
  }
  function reach(owner, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender(`timer ${what}`);
    if (owner.mounted) return true;
    if (!owner.warned && marksDropped()) {
      owner.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_TIMER: ${what}() on ${owner.where} did nothing: its component is not on the page`);
    }
    return false;
  }
  function setRunning(cell, on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (cell.value === on) page.updates.delete(cell);
    else page.updates.set(cell, on);
  }
  function oneShot(cell, where2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const timer = {
      kind: "useTimer",
      where: where2,
      entry: null,
      mounted: false,
      warned: false,
      fn: void 0,
      fire() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        setRunning(cell, false);
        const fn = timer.fn;
        timer.fn = void 0;
        if (fn) call(timer, fn);
      },
      commit() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        timer.mounted = true;
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        timer.mounted = false;
        timer.fn = void 0;
        unschedule(timer);
      }
    };
    timer.handle = Object.freeze({
      after(ms, fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const wait = duration(ms, "after", 0);
        if (fn !== void 0 && typeof fn !== "function") throw Error("VIEW_TIMER: after takes (ms, fn?) with fn a function");
        if (!reach(timer, "after")) return;
        if (!timer.entry) room("after");
        unschedule(timer, true);
        timer.fn = fn;
        schedule(timer, turn === null ? wait : Math.max(wait, everyMs));
        setRunning(cell, true);
      },
      cancel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!reach(timer, "cancel") || !timer.entry) return;
        unschedule(timer);
        timer.fn = void 0;
        setRunning(cell, false);
      },
      // Read in render, it re-renders the component when it changes.
      get running() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return cell.binding.value;
      }
    });
    return timer;
  }
  function useTimer() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_TIMER: useTimer takes no arguments");
    const key = hookKey("useTimer");
    const { cell } = cellOf(local2(key, false, "timer"));
    cell.timer ?? (cell.timer = oneShot(cell, `the useTimer ${JSON.stringify(key)} in ${render.scope}`));
    render.candidate.resources.set(cell, { resource: cell.timer, definition: null });
    return cell.timer.handle;
  }
  function repeat(where2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let definition = null;
    const every = {
      kind: "useEvery",
      where: where2,
      entry: null,
      mounted: false,
      fire() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        call(every, definition.fn);
        if (every.mounted && definition.enabled && !every.entry) schedule(every, definition.ms);
      },
      commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const restart = !every.mounted || next.ms !== definition.ms || next.enabled && !definition.enabled;
        definition = next;
        every.mounted = true;
        if (!next.enabled) unschedule(every);
        else if (restart || !every.entry) {
          unschedule(every, true);
          schedule(every, next.ms);
        }
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        every.mounted = false;
        unschedule(every);
      }
    };
    return every;
  }
  function useEvery(ms, fn, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useEvery");
    if (arguments.length < 2 || arguments.length > 3 || typeof fn !== "function") throw Error("VIEW_TIMER: useEvery takes (ms, fn, { enabled? })");
    if (settings !== void 0 && (!settings || typeof settings !== "object" || Array.isArray(settings) || Object.keys(settings).some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return name2 !== "enabled"})))
      throw Error("VIEW_TIMER: useEvery takes options { enabled? }");
    const enabled2 = settings?.enabled ?? true;
    if (typeof enabled2 !== "boolean") throw Error("VIEW_TIMER: enabled is a boolean");
    const wait = duration(ms, "useEvery", everyMs);
    const { cell } = cellOf(local2(key, null, "every"));
    cell.every ?? (cell.every = repeat(`the useEvery ${JSON.stringify(key)} in ${render.scope}`));
    if (enabled2 && !cell.every.entry) {
      const { candidate } = render;
      candidate.timerStarts = (candidate.timerStarts ?? 0) + 1;
      if (list.length + candidate.timerStarts > maxTimers) throw Error(`VIEW_TIMER: useEvery: the page already has ${maxTimers} timers pending`);
    }
    render.candidate.resources.set(cell, { resource: cell.every, definition: { ms: wait, fn, enabled: enabled2 } });
  }
  function pageEvery(ms, what, fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    room(what);
    let due2 = clock3() + ms;
    const owner = {
      kind: what,
      where: what,
      entry: null,
      live: true,
      fire() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        call(owner, fn);
        if (!owner.live || owner.entry) return;
        due2 = due2 + ms > clock3() ? due2 + ms : clock3() + ms;
        scheduleAt(owner, due2);
      }
    };
    scheduleAt(owner, due2);
    return () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      owner.live = false;
      unschedule(owner);
    };
  }
  function pageTimer(ms, what, fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const wait = duration(ms, what, 0);
    room(what);
    const owner = { kind: what, where: what, entry: null, fire() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      call(owner, fn);
    } };
    schedule(owner, turn === null ? wait : Math.max(wait, everyMs));
  }
  function runTimers(time2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("a timer turn");
    if (typeof time2 === "number" && Number.isFinite(time2) && time2 > shown) shown = time2;
    const target = clock3();
    let runs = 0;
    try {
      turn = target;
      while (list.length && list[0].due <= target) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const { owner } = list.shift();
        owner.entry = null;
        runs++;
        owner.fire();
      }
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      turn = null;
      publish();
    }
    return runs;
  }
  var timerDue = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return list.length ? list[0].due : -1};
  var timersChanged = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hasLocalUpdates() || hasViewEvents()};
  function resetTimers() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const { owner } of list) {if(__lx_load(__lx_abort,0))throw __lx_abort;owner.entry = null;}
    list = [];
    seq = 0;
    shown = 0;
    turn = null;
    sent = void 0;
    publish();
  }

  // src/runtime/press.js
  var held = null;
  function pressChange(identity2, callback) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (held?.identity === identity2) return;
    held = { identity: identity2, callback };
    return callback(true);
  }
  function releasePress() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!held) return false;
    const { callback } = held;
    held = null;
    const result2 = callback(false);
    if (result2 && typeof result2.then === "function") Promise.resolve(result2).catch(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    });
    return true;
  }
  var repeatMs = 100;
  var current2 = /* @__PURE__ */ new Map();
  var repeating = null;
  function repeatPress(handle2, click) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    endRepeat();
    const identity2 = page.callbacks.get(handle2)?.press?.identity;
    if (identity2 === void 0 || !current2.has(identity2)) return false;
    const stop = pageEvery(repeatMs, "a held repeat button", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return current2.get(identity2)?.(pressEvent(void 0, click));
    });
    repeating = { identity: identity2, stop };
    return true;
  }
  function endRepeat() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    repeating?.stop();
    repeating = null;
  }
  function refreshPresses(live3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    current2 = live3;
    if (held && live3.has(held.identity)) held.callback = live3.get(held.identity);
    if (repeating && !live3.has(repeating.identity)) endRepeat();
  }
  var waiting = /* @__PURE__ */ new Map();
  function changeEnd(identity2, value, end3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (waiting.has(identity2)) waiting.set(identity2, { value });
    else end3(value);
  }
  function pressEnd(identity2, pressed, end3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (pressed) {
      waiting.set(identity2, null);
      return;
    }
    const last2 = waiting.get(identity2);
    waiting.delete(identity2);
    if (last2) end3(last2.value);
  }
  var resetPresses = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    held = null;
    waiting = /* @__PURE__ */ new Map();
    endRepeat();
    current2 = /* @__PURE__ */ new Map();
  };

  // src/runtime/reveal.js
  var pending = [];
  var MOST = 16;
  function reveal(id, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("reveal");
    if (typeof id !== "string" || !id.length || id.length > 256) throw Error("VIEW_ID: reveal takes an element id of 1..256 characters");
    const block = options3?.block ?? "nearest";
    if (block !== "nearest" && block !== "start") throw Error("VIEW_PROP: reveal options.block must be 'nearest' or 'start'");
    if (pending.length < MOST) {
      pending.push(block === "start" ? { id, block: "start" } : id);
      mark(REVEALS);
    }
  }
  function takeReveals() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = pending;
    pending = [];
    unmark(REVEALS);
    return JSON.stringify(out);
  }
  function resetReveals() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    pending = [];
  }

  // src/runtime/element.js
  var sources = /* @__PURE__ */ new WeakMap();
  var kinds = /* @__PURE__ */ new WeakMap();
  var attached = /* @__PURE__ */ new Set();
  var pendingFocus = /* @__PURE__ */ new Set();
  var pendingSelection = /* @__PURE__ */ new Set();
  var pendingScroll = /* @__PURE__ */ new Set();
  var selectionSeq = 0;
  var scrollSeq = 0;
  function elementMembers(cell, describe2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    cell.describe = describe2;
    const reach2 = reacher(cell, describe2);
    return {
      // Read in render it subscribes, so the reader re-renders when the box changes (a frame behind).
      box: { enumerable: true, get: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (render.active) {
          noteRead(cell);
          cell.boxRead = true;
        }
        return cell.box ?? null;
      } },
      focus: { enumerable: true, value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("focus");
        if (!attached.has(cell)) pendingFocus.add(cell);
        cell.focusCount = (cell.focusCount ?? 0) + 1;
        touch(cell);
      } },
      reveal: { enumerable: true, value(options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (reach2("reveal")) reveal(cell.elementId, options3);
      } }
    };
  }
  var touch = (cell) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value)};
  function reacher(cell, describe2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return (what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      outsideRender(what);
      if (attached.has(cell)) return true;
      if (!cell.warned && marksDropped()) {
        cell.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_REF: ${what}() on ${describe2()} did nothing: its element is not on the page`);
      }
      return false;
    };
  }
  function checkRange(value, start, end3, call2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const splits = (at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return at > 0 && at < value.length && /[\uD800-\uDBFF]/.test(value[at - 1]) && /[\uDC00-\uDFFF]/.test(value[at])};
    if (!Number.isInteger(start) || !Number.isInteger(end3) || start < 0 || start > end3 || end3 > value.length || splits(start) || splits(end3))
      throw Error(`VIEW_INPUT: ${call2} takes UTF-16 offsets 0 <= start <= end <= ${value.length} that split no character; got ${start}, ${end3}`);
  }
  function editorMembers(cell, describe2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const reach2 = reacher(cell, describe2);
    const target = (call2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!reach2(call2)) return null;
      const editor2 = cell.editor;
      if (editor2.binding) return { editor: editor2, ...editorText(editor2.binding) };
      if (typeof editor2.value !== "string")
        throw Error(`VIEW_INPUT: ${call2}() needs ${describe2()}'s editor to hold its text with value, bind or defaultValue`);
      return { editor: editor2, value: editor2.sent ?? editor2.value, own: true };
    };
    const request = (start, end3, edit) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      cell.selection = [++selectionSeq, start, end3, ...edit ? [1] : []];
      cell.writesAt = cell.editor.binding ? editorText(cell.editor.binding).writes : 0;
      touch(cell);
    };
    return {
      showPicker: { enumerable: true, value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!reach2("showPicker")) return;
        cell.picker = (cell.picker ?? 0) + 1;
        touch(cell);
      } },
      setSelection: { enumerable: true, value(start, end3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!attached.has(cell)) {
          outsideRender("setSelection");
          pendingSelection.add(cell);
          cell.selection = [++selectionSeq, start, end3];
          touch(cell);
          return;
        }
        const at = target("setSelection");
        if (!at) return;
        checkRange(at.value, start, end3, "setSelection");
        request(start, end3, cell.selection?.length === 4 && page.updates.has(cell) && liveEdit(cell));
      } },
      replaceRange: { enumerable: true, value(start, end3, text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = target("replaceRange");
        if (!at) return;
        checkRange(at.value, start, end3, "replaceRange");
        if (typeof text !== "string") throw Error("VIEW_INPUT: replaceRange takes (start, end, text) with text a string");
        const next = at.value.slice(0, start) + text + at.value.slice(end3);
        const { editor: editor2 } = at;
        const own2 = at.own || cell.selection?.length === 4 && page.updates.has(cell) && liveEdit(cell);
        if (editor2.binding) editorWrite(editor2.binding, next);
        else {
          if (typeof editor2.onChange !== "function") throw Error(`VIEW_INPUT: replaceRange() on ${describe2()}'s editor needs onChange beside value`);
          editor2.sent = next;
          editor2.onChange(next);
        }
        request(start + text.length, start + text.length, own2);
      } }
    };
  }
  function listMembers(cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return {
      scrollToIndex: { enumerable: true, value(index, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("scrollToIndex");
        if (!Number.isSafeInteger(index) || index < 0) throw Error(`VIEW_PROP: scrollToIndex takes a row index, an integer from 0; got ${index}`);
        const { align = "start", durationMs, ...rest } = options3 ?? {};
        if (options3 !== void 0 && (options3 === null || typeof options3 !== "object") || Object.keys(rest).length || !["start", "end"].includes(align) || durationMs !== void 0 && (!Number.isFinite(durationMs) || durationMs < 0 || durationMs > 6e4))
          throw Error('VIEW_PROP: scrollToIndex options are { align?: "start" | "end", durationMs?: 0 to 60000 }');
        if (!attached.has(cell)) pendingScroll.add(cell);
        cell.scroll = { seq: ++scrollSeq, index, align, ...durationMs ? { durationMs } : {} };
        touch(cell);
      } }
    };
  }
  function scrollRequest(cell, mounting) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return cell?.scroll && (!mounting || pendingScroll.has(cell)) ? cell.scroll : void 0;
  }
  var liveEdit = (cell) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !cell.editor.binding || editorText(cell.editor.binding).writes === cell.writesAt};
  function editorRequest(cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const request = cell.selection;
    if (!request) return void 0;
    if (pendingSelection.has(cell)) {
      const { binding, value } = cell.editor;
      checkRange(binding ? editorText(binding).value : typeof value === "string" ? value : "", request[1], request[2], "setSelection");
    }
    return request.length === 4 && !liveEdit(cell) ? request.slice(0, 3) : request;
  }
  function layoutReached(cell, size) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const held3 = cell.box;
    if (held3 && Object.keys(size).every((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return held3[key] === size[key]})) return;
    cell.box = Object.freeze(size);
    if (cell.boxRead) page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
  }
  function registerHandle(handle2, cell, kind) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    sources.set(handle2, cell);
    kinds.set(handle2, kind);
  }
  var canvasSource = (handle2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return kinds.get(handle2) === "canvas" ? sources.get(handle2) : void 0};
  function useEditor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_REF: useEditor takes no arguments");
    const key = hookKey("useEditor");
    const { cell } = cellOf(local2(key, null, "editor"));
    if (cell.handle) return cell.handle;
    cell.elementName = siteName(key);
    const describe2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `the useEditor handle ${JSON.stringify(key)}`};
    const handle2 = cell.handle = Object.freeze(Object.defineProperties({}, { ...elementMembers(cell, describe2), ...editorMembers(cell, describe2) }));
    registerHandle(handle2, cell, "editor");
    return handle2;
  }
  function useList() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_REF: useList takes no arguments");
    const key = hookKey("useList");
    const { cell } = cellOf(local2(key, null, "list"));
    if (cell.handle) return cell.handle;
    cell.elementName = siteName(key);
    const describe2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `the useList handle ${JSON.stringify(key)}`};
    const handle2 = cell.handle = Object.freeze(Object.defineProperties({}, { ...elementMembers(cell, describe2), ...listMembers(cell) }));
    registerHandle(handle2, cell, "list");
    return handle2;
  }
  function useElement() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_REF: useElement takes no arguments");
    const key = hookKey("useElement");
    const { cell } = cellOf(local2(key, null, "element"));
    if (cell.handle) return cell.handle;
    cell.elementName = siteName(key);
    const handle2 = cell.handle = Object.freeze(Object.defineProperties({}, elementMembers(cell, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `the useElement handle ${JSON.stringify(key)}`})));
    registerHandle(handle2, cell, "element");
    return handle2;
  }
  function attachRef(tag, props, wire, binding) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const kind = kinds.get(props.ref), cell = sources.get(props.ref);
    const editor2 = tag === "input" || tag === "textarea", list2 = tag === "list";
    const name2 = list2 ? "<List>" : `<${tag}>`;
    if (tag === "canvas" ? kind !== "canvas" : kind !== "element" && !(kind === "editor" && editor2) && !(kind === "list" && list2))
      throw Error(tag === "canvas" ? "VIEW_CANVAS: ref takes the handle useCanvas() returns" : kind === "canvas" ? `VIEW_REF: a useCanvas handle attaches to a <canvas>; a ${name2} takes useElement()` : kind === "editor" ? `VIEW_REF: a useEditor handle attaches to an <input> or <textarea>; a ${name2} takes useElement()` : kind === "list" ? `VIEW_REF: a useList handle attaches to a <List>; a ${name2} takes useElement()` : `VIEW_REF: ref on ${name2} takes the handle ${editor2 ? "useElement() or useEditor()" : list2 ? "useElement() or useList()" : "useElement()"} returns`);
    const { candidate } = render;
    if (candidate.refs.has(cell)) throw Error(kind === "canvas" ? "VIEW_CANVAS: a useCanvas handle attaches to one <canvas>" : `VIEW_REF: a ${kind === "editor" ? "useEditor" : kind === "list" ? "useList" : "useElement"} handle attaches to one element`);
    if (kind === "editor") cell.editor = binding ? { binding } : { value: props.value, onChange: props.onChange };
    for (const refs of [candidate.refs, ...render.frames.map((frame) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return frame.refs})]) {if(__lx_load(__lx_abort,0))throw __lx_abort;refs.set(cell, true);}
    noteRead(cell);
    cell.elementId = props.id ?? cell.elementName;
    if (props.id === void 0) wire("elementId", cell.elementName);
    return cell;
  }
  function commitRefs(refs) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const before = attached;
    attached = new Set(refs.keys());
    for (const cell of pendingFocus) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!attached.has(cell)) {
      cell.focusCount -= 1;
      if (!cell.warned && marksDropped()) {
        cell.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_REF: focus() on ${cell.describe()} did nothing: its element is not on the page`);
      }
    }}
    pendingFocus.clear();
    for (const cell of before) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!attached.has(cell)) {
      cell.focusLeft = cell.focusCount;
      cell.scroll = void 0;
    }}
    for (const cell of pendingSelection) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!attached.has(cell)) {
      cell.selection = void 0;
      if (!cell.warned && marksDropped()) {
        cell.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_REF: setSelection() on ${cell.describe()} did nothing: its element is not on the page`);
      }
    }}
    pendingSelection.clear();
    for (const cell of pendingScroll) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!attached.has(cell)) {
      cell.scroll = void 0;
      if (!cell.warned && marksDropped()) {
        cell.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_REF: scrollToIndex() on ${cell.describe()} did nothing: its <List> is not on the page`);
      }
    }}
    pendingScroll.clear();
  }
  function resetRefs() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    attached = /* @__PURE__ */ new Set();
    pendingFocus.clear();
    pendingSelection.clear();
    pendingScroll.clear();
  }

  // src/runtime/vector-path.js
  var arity = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 };
  function pathSegments(d) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let count = 0;
    for (const [, command, args] of d.matchAll(/([MmLlHhVvCcSsQqTtAaZz])([^MmLlHhVvCcSsQqTtAaZz]*)/g)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const per = arity[command.toLowerCase()];
      const numbers = args.match(/[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g)?.length ?? 0;
      count += per ? Math.max(1, Math.floor(numbers / per)) : 1;
    }
    return count;
  }
  function pathSegmentsProblem(segments) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (segments <= limits.vectorPathSegments) return void 0;
    return `VIEW_VECTOR: a path has ${segments} segments; the limit is ${limits.vectorPathSegments} per path: split it into several paths`;
  }

  // src/runtime/validate.js
  function label(value, code, required = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === void 0 && !required) return;
    if (typeof value !== "string" || !value.trim() || utf8Bytes(value, 1025) > 1024 || value.includes("\0"))
      throw Error(`${code}: ${required ? "aria-label is required" : "invalid aria-label"}`);
  }
  var finiteWithin = (value, bound) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && Number.isFinite(value) && Math.abs(value) <= bound};
  var pathKeys = ["key", "d", "fill", "stroke", "strokeWidth", "strokeDasharray", "strokeDashoffset", "strokeLinecap", "strokeLinejoin", "transform", "vectorEffect", "pathLength"];
  var gradientKeys = ["type", "x1", "y1", "x2", "y2", "cx", "cy", "r", "fx", "fy", "fr", "from", "units", "spread", "stops"];
  var plain2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value && typeof value === "object" && !Array.isArray(value)};
  var show4 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "number") return String(value);
    try {
      return (JSON.stringify(value) ?? typeof value).slice(0, 40);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return typeof value;
    }
  };
  function paint(value, where2, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      return lowerColor(value, where2, options3);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      dropValue(`${error.message}; it was left off`);
    }
  }
  function vectorGradient(id, gradient2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const invalid6 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw Error(`VIEW_VECTOR: invalid gradient ${id}`);
    };
    if (!/^[A-Za-z0-9_-]{1,64}$/.test(id) || !plain2(gradient2) || Object.keys(gradient2).some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !gradientKeys.includes(k)}) || !["linear", "radial", "conic"].includes(gradient2.type) || { linear: ["cx", "cy", "r", "fx", "fy", "fr", "from"], radial: ["x1", "y1", "x2", "y2", "from"], conic: ["x1", "y1", "x2", "y2", "r", "fx", "fy", "fr"] }[gradient2.type].some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gradient2[k] !== void 0}) || gradient2.from !== void 0 && !finiteWithin(gradient2.from, 36e3) || ["x1", "y1", "x2", "y2", "cx", "cy", "fx", "fy"].some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gradient2[k] !== void 0 && !finiteWithin(gradient2[k], 16384)}) || ["r", "fr"].some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gradient2[k] !== void 0 && (!finiteWithin(gradient2[k], 16384) || gradient2[k] < 0)}) || gradient2.units !== void 0 && !["objectBoundingBox", "userSpaceOnUse"].includes(gradient2.units) || gradient2.spread !== void 0 && !["pad", "reflect", "repeat"].includes(gradient2.spread) || !Array.isArray(gradient2.stops) || !gradient2.stops.length || gradient2.stops.length > 16 || gradient2.stops.some((stop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !plain2(stop) || Object.keys(stop).some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["offset", "color", "opacity"].includes(k)}) || !finiteWithin(stop.offset, 1) || stop.offset < 0 || stop.opacity !== void 0 && (!finiteWithin(stop.opacity, 1) || stop.opacity < 0)})) invalid6();
  }
  function vector(props, fit) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const box = props.viewBox ?? [0, 0, 24, 24];
    if (!Array.isArray(box) || box.length !== 4 || box.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !finiteWithin(v, 16384)}) || box[2] < 1 / 64 || box[3] < 1 / 64)
      throw Error(`VIEW_VECTOR: viewBox takes [x, y, width, height] with finite numbers within \xB116384 and width/height >= 1/64; got ${show4(box)}`);
    if (!Array.isArray(props.paths) || !props.paths.length || props.paths.length > 32)
      throw Error(`VIEW_VECTOR: paths takes 1..32 path objects; got ${show4(props.paths)}`);
    const gradients2 = props.gradients ?? {};
    if (!plain2(gradients2) || Object.keys(gradients2).length > 8) throw Error("VIEW_VECTOR: at most 8 gradients");
    for (const [id, gradient2] of Object.entries(gradients2)) {if(__lx_load(__lx_abort,0))throw __lx_abort;vectorGradient(id, gradient2);}
    const keys2 = /* @__PURE__ */ new Set();
    const paths = [];
    for (const path of props.paths) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!plain2(path) || Object.keys(path).some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !pathKeys.includes(k)}) || typeof path.d !== "string" || !path.d.length || path.d.length > limits.vectorPathBytes)
        throw Error(`VIEW_VECTOR: path takes an object with non-empty d (<= ${limits.vectorPathBytes} chars) and valid path props; got ${show4(path)}`);
      const segments = path.d.length > limits.vectorPathSegments && pathSegmentsProblem(pathSegments(path.d));
      if (segments) throw Error(segments);
      const lowered3 = { ...path };
      for (const key of ["fill", "stroke"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const value = path[key];
        if (value === void 0 || value === "none") continue;
        const id = typeof value === "string" && value.match(/^url\(#(.+)\)$/)?.[1];
        if (!id && typeof value === "string" && /^url\(/i.test(value)) throw Error(`VIEW_VECTOR: ${key} takes 'none', a color or url(#id) of one of its gradients; got ${JSON.stringify(value)}`);
        if (id) {
          if (!has(gradients2, id)) throw Error(`VIEW_VECTOR: unknown gradient ${id}`);
          continue;
        }
        const wire = paint(value, `a vector ${key}`);
        if (wire === void 0) delete lowered3[key];
        else lowered3[key] = wire;
      }
      paths.push(lowered3);
      if (path.vectorEffect !== void 0 && !["none", "non-scaling-stroke"].includes(path.vectorEffect)) throw Error("VIEW_VECTOR: invalid vector effect");
      if (path.key !== void 0 && (typeof path.key !== "string" || !path.key || path.key.length > 64)) throw Error("VIEW_VECTOR: a path key is 1..64 characters");
      if (path.key !== void 0 && keys2.has(path.key)) throw Error("VIEW_VECTOR: path keys are unique");
      if (path.key !== void 0) keys2.add(path.key);
      if (path.pathLength !== void 0 && (!finiteWithin(path.pathLength, 16384) || path.pathLength <= 0)) throw Error("VIEW_VECTOR: invalid pathLength");
      if (path.strokeLinecap !== void 0 && !["butt", "round", "square"].includes(path.strokeLinecap)) throw Error("VIEW_VECTOR: invalid stroke-linecap");
      if (path.strokeLinejoin !== void 0 && !["miter", "round", "bevel"].includes(path.strokeLinejoin)) throw Error("VIEW_VECTOR: invalid stroke-linejoin");
      if (path.strokeDashoffset !== void 0 && !finiteWithin(path.strokeDashoffset, 16384)) throw Error("VIEW_VECTOR: invalid dash offset");
      if (path.transform !== void 0 && (typeof path.transform !== "string" || path.transform.length > 512 || !/^\s*(?:(?:matrix|translate|scale|rotate|skewX|skewY)\s*\([^()]*\)[\s,]*)+$/.test(path.transform)))
        throw Error(`VIEW_VECTOR: transform takes SVG transform functions (matrix/translate/scale/rotate/skewX/skewY) up to 512 chars; got ${show4(path.transform)}`);
      if (path.strokeDasharray !== void 0 && (!Array.isArray(path.strokeDasharray) || path.strokeDasharray.length > 16 || path.strokeDasharray.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v !== "number" || !Number.isFinite(v) || v < 1 / 64 || v > 1024})))
        throw Error(`VIEW_VECTOR: strokeDasharray takes up to 16 numbers from 1/64 to 1024; got ${show4(path.strokeDasharray)}`);
      if (path.strokeWidth !== void 0 && (typeof path.strokeWidth !== "number" || !Number.isFinite(path.strokeWidth) || path.strokeWidth < 0 || path.strokeWidth > 1024))
        throw Error(`VIEW_VECTOR: strokeWidth takes a number from 0 to 1024; got ${show4(path.strokeWidth)}`);
    }
    const lowered2 = Object.fromEntries(Object.entries(gradients2).map(([id, gradient2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [id, {
      ...gradient2,
      stops: gradient2.stops.flatMap((stop) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const color = paint(stop.color, "a vector gradient stop", { current: false });
        return color === void 0 ? [] : [{ ...stop, color }];
      })
    }]}));
    const source3 = { viewBox: box, paths, ...Object.keys(lowered2).length ? { gradients: lowered2 } : {}, ...fit === void 0 ? {} : { fit } };
    if (JSON.stringify(source3).length > limits.vectorSourceBytes) throw Error("VIEW_VECTOR: source too large");
    return source3;
  }
  function sliderValue({ min, max, step: step2 }, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    value = Math.max(min, Math.min(max, value));
    const snapped = Math.max(min, Math.min(max, min + Math.floor((value - min) / step2 + 0.5) * step2));
    return Math.abs(max - value) < Math.abs(snapped - value) ? max : snapped;
  }
  function slider(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [name2, fallback] of [["min", 0], ["max", 100], ["step", 1]]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] === void 0) props[name2] = fallback;}
    const { min, max, step: step2, value } = props;
    if (![min, max, step2, ...value === void 0 ? [] : [value]].every((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v === "number" && Number.isFinite(v) && Math.abs(v) <= 1e9}) || max <= min || step2 <= 0 || step2 > max - min || (max - min) / step2 > 1e6 || min + step2 === min || max - step2 === max)
      throw Error(`VIEW_SLIDER: range takes finite min < max within \xB11e9 and step > 0 (<= max - min, at most 1e6 steps); got min=${show4(min)}, max=${show4(max)}, step=${show4(step2)}${value === void 0 ? "" : `, value=${show4(value)}`}`);
    label(props.ariaLabel, "VIEW_SLIDER", true);
    if (value !== void 0) props.value = sliderValue(props, value);
  }
  function sliderDefault(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const value = props.defaultValue;
    if (typeof value !== "number" || !Number.isFinite(value) || Math.abs(value) > 1e9) throw Error("VIEW_SLIDER: defaultValue must be a finite number");
    return sliderValue(props, value);
  }
  function sliderSecondary({ min, max, bufferedValue: value }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "number" || !Number.isFinite(value)) throw Error("VIEW_SLIDER: bufferedValue must be a finite number");
    return Math.max(min, Math.min(max, value));
  }
  function image(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof props.src !== "string" || !props.src.length || props.src.length > limits.sourceBytes || props.src.includes("\0")) throw Error("VIEW_IMAGE: invalid source");
    if (props.alt !== void 0 && (typeof props.alt !== "string" || utf8Bytes(props.alt, 1024) > 1024 || props.alt.includes("\0") || props.alt.length > 0 && !props.alt.trim())) throw Error("VIEW_IMAGE: invalid alternative text");
    if (props.retryKey !== void 0 && (typeof props.retryKey !== "string" || utf8Bytes(props.retryKey, 257) > 256 || props.retryKey.includes("\0")))
      throw Error("VIEW_IMAGE: invalid retry key");
    if (props.placeholder !== void 0 && (typeof props.placeholder !== "string" || !props.placeholder.length || props.placeholder.length > limits.sourceBytes || props.placeholder.includes("\0")))
      throw Error("VIEW_IMAGE: invalid placeholder source");
    for (const name2 of ["onLoad", "onError"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0 && typeof props[name2] !== "function") throw Error("VIEW_IMAGE: invalid callback");}
  }
  var source = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "string" && value.length > 0 && value.length <= limits.sourceBytes && !value.includes("\0")};
  function video(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (props.src !== void 0 && !source(props.src)) throw Error("VIEW_VIDEO: invalid source");
    if (props.poster !== void 0 && !source(props.poster)) throw Error("VIEW_VIDEO: invalid poster");
    if (props.sources !== void 0) {
      const labels = /* @__PURE__ */ new Set();
      if (!Array.isArray(props.sources) || props.sources.length < 1 || props.sources.length > 8) throw Error("VIEW_VIDEO: sources takes 1..8 { src, label } entries");
      for (const entry of props.sources) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!entry || !source(entry.src)) throw Error("VIEW_VIDEO: each of sources needs a valid src");
        if (typeof entry.label !== "string" || !/^[^\s].{0,31}$/.test(entry.label) || entry.label === "auto" || labels.has(entry.label))
          throw Error('VIEW_VIDEO: each of sources needs a unique label of 1..32 characters other than "auto"');
        labels.add(entry.label);
      }
    }
    for (const name2 of ["autoPlay", "muted", "loop"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0 && typeof props[name2] !== "boolean") throw Error(`VIEW_VIDEO: ${name2} takes a boolean`);}
    for (const [name2, value] of Object.entries(props)) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (/^on[A-Z]/.test(name2) && value !== void 0 && typeof value !== "function") throw Error(`VIEW_VIDEO: ${name2} takes a function`);}
  }
  function webview(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (props.src !== void 0 && !source(props.src)) throw Error("VIEW_WEBVIEW: invalid source");
    label(props.ariaLabel, "VIEW_WEBVIEW", true);
    if (props.handlesDrags !== void 0 && typeof props.handlesDrags !== "boolean") throw Error("VIEW_WEBVIEW: handlesDrags takes a boolean");
    for (const name2 of ["onFullscreenChange", "onLoad", "onMessage", "onBlocked", "onError"])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0 && typeof props[name2] !== "function") throw Error(`VIEW_WEBVIEW: ${name2} takes a function`);}
  }
  var SHORT_KEY = Math.floor((limits.identifierBytes - 6) / 6);
  var SURROGATE = /[\ud800-\udfff]/;
  function checkKey(key, seen) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof key !== "string" || seen.has(key) || (key.length > SHORT_KEY || SURROGATE.test(key)) && (utf8Bytes(key, limits.identifierBytes) > limits.identifierBytes || utf8Bytes(`key:${JSON.stringify(key)}`, limits.identifierBytes) > limits.identifierBytes))
      throw Error("VIEW_LIST: invalid or duplicate itemKey");
  }
  function listKeys(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!Number.isSafeInteger(props.count) || props.count < 0 || props.count > limits.listRows || typeof props.row !== "function" || props.height !== void 0 && typeof props.height !== "function") throw Error("VIEW_LIST: invalid row description");
    if (props.itemKeys !== void 0) {
      if (!Array.isArray(props.itemKeys) || props.itemKeys.length !== props.count) throw Error("VIEW_LIST: itemKeys must match count");
      if (!settled(props.itemKeys)) props.itemKeys = Array.from(props.itemKeys);
      checkKeys(props.itemKeys, checkKey);
      if (keyPayload(props.itemKeys).bytes > limits.itemKeyBytes) throw Error("VIEW_LIST: itemKeys budget exceeded");
    }
    if (props.anchor !== void 0 && props.anchor !== "end") {
      const a = props.anchor;
      if (!a || typeof a !== "object" || Object.keys(a).some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["index", "align", "seq", "durationMs"].includes(k)}) || !Number.isSafeInteger(a.index) || a.index < 0 || !["start", "end"].includes(a.align) || a.seq !== void 0 && (!Number.isSafeInteger(a.seq) || a.seq < 0) || a.durationMs !== void 0 && (!Number.isFinite(a.durationMs) || a.durationMs < 0 || a.durationMs > 6e4)) throw Error("VIEW_LIST: invalid anchor");
      props.anchor = {
        index: a.index,
        align: a.align,
        ...a.seq === void 0 ? {} : { seq: a.seq },
        ...a.durationMs ? { durationMs: a.durationMs } : {}
      };
    }
  }
  var iso = { date: /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/, time: /^([01]\d|2[0-3]):[0-5]\d(:[0-5]\d)?$/ };
  var inputTypes = { text: "text", password: "text", email: "email", number: "decimal", tel: "phone", search: "search", date: "date", time: "time" };
  var inputModes = { text: "text", numeric: "number", decimal: "decimal", tel: "phone", email: "email" };
  function editorKind(tag, props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { type: type2, inputMode } = props;
    if (type2 !== void 0 && (tag !== "input" || !Object.hasOwn(inputTypes, type2))) {
      const hint = tag === "input" ? "" : "; set inputMode on <textarea>";
      throw Error(`VIEW_INPUT: type ${JSON.stringify(type2)} is not one of ${Object.keys(inputTypes).join(", ")}${hint}`);
    }
    if (inputMode !== void 0 && !Object.hasOwn(inputModes, inputMode))
      throw Error(`VIEW_INPUT: inputMode ${JSON.stringify(inputMode)} is not one of ${Object.keys(inputModes).join(", ")}`);
    if (inputMode !== void 0 && ["number", "search", "date", "time"].includes(type2) && !(type2 === "number" && ["numeric", "decimal"].includes(inputMode)))
      throw Error(`VIEW_INPUT: type="${type2}" picks its own keyboard; drop inputMode`);
    const keyboard = inputMode !== void 0 ? inputModes[inputMode] : type2 !== void 0 ? inputTypes[type2] : void 0;
    return { keyboard, secure: type2 === "password", inputFilter: type2 === "number" ? "number" : void 0 };
  }
  function editor(tag, props, keyboard) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = [];
    if (props.maxLength !== void 0) {
      if (!Number.isInteger(props.maxLength) || props.maxLength < 1 || props.maxLength > 65536) throw Error("VIEW_INPUT: maxLength is an integer 1..65536");
      out.push(["maxLength", props.maxLength]);
    }
    for (const [name2, key] of [["autoComplete", "autoComplete"], ["enterKeyHint", "enterKeyHint"]]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (props[name2] === void 0) continue;
      if (!fieldOptions[key].includes(props[name2])) throw Error(`VIEW_INPUT: ${name2} must be one of ${fieldOptions[key].join(", ")}`);
      out.push([key, props[name2]]);
    }
    if (props.autoCapitalize !== void 0) {
      const value = { off: "none", on: "sentences" }[props.autoCapitalize] ?? props.autoCapitalize;
      if (!fieldOptions.autoCapitalize.includes(value)) throw Error("VIEW_INPUT: autoCapitalize");
      out.push(["autoCapitalize", value]);
    }
    if (props.spellCheck !== void 0) {
      if (typeof props.spellCheck !== "boolean") throw Error("VIEW_INPUT: spellCheck must be boolean");
      out.push(["spellCheck", +props.spellCheck]);
    }
    if (props.readOnly !== void 0) {
      if (typeof props.readOnly !== "boolean") throw Error("VIEW_INPUT: readOnly must be boolean");
      if (props.readOnly) out.push(["readOnly", 1]);
    }
    const bounded2 = ["min", "max", "step"].filter((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props[name2] !== void 0});
    if (bounded2.length) {
      if (tag !== "input" || !["number", "date", "time"].includes(props.type)) throw Error('VIEW_INPUT: min, max and step need type="number", "date" or "time"');
      const kind = props.type;
      const valid = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return kind === "number" ? typeof value === "number" && Number.isFinite(value) && Math.abs(value) <= 1e15 : typeof value === "string" && iso[kind].test(value)};
      for (const name2 of ["min", "max"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0 && !valid(props[name2])) throw Error(`VIEW_INPUT: ${name2} must be a ${kind === "number" ? "number" : `${kind} in ISO form`}`);}
      if (props.min !== void 0 && props.max !== void 0 && props.min > props.max) throw Error("VIEW_INPUT: min exceeds max");
      if (props.step !== void 0 && (kind === "date" || typeof props.step !== "number" || !(props.step > 0) || props.step > 1e15 || kind === "time" && (!Number.isInteger(props.step) || props.step > 86400)))
        throw Error('VIEW_INPUT: step is a positive number on type="number", or whole seconds up to a day on type="time"');
      for (const [name2, key] of [["min", "inputMin"], ["max", "inputMax"], ["step", "inputStep"]]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0) out.push([key, props[name2]]);}
    }
    if (props.disabledDays !== void 0) {
      const days = props.disabledDays, { weekdays = [], dates = [] } = days ?? {};
      if (tag !== "input" || props.type !== "date" || !days || typeof days !== "object" || Array.isArray(days) || Object.keys(days).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key !== "weekdays" && key !== "dates"}) || !Array.isArray(weekdays) || weekdays.some((day) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !Number.isInteger(day) || day < 1 || day > 7}) || !Array.isArray(dates) || new Set(dates).size > 366 || dates.some((date) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof date !== "string" || !iso.date.test(date)}))
        throw Error('VIEW_INPUT: disabledDays takes { weekdays: 1 (Monday)..7 (Sunday), dates: YYYY-MM-DD (up to 366) } on type="date"');
      out.push(["disabledDays", { weekdays: [...new Set(weekdays)].sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a - b}), dates: [...new Set(dates)].sort() }]);
    }
    return out;
  }

  // src/runtime/haptic.js
  var due = "";
  var turn2 = false;
  var warned = false;
  function haptics(kind = "selection") {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("haptics");
    if (!hapticKinds.includes(kind)) throw TypeError(`VIEW_HAPTIC: haptics() takes ${hapticKinds.map((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `'${k}'`}).join(", ")}; got ${String(kind).slice(0, 40)}`);
    if (turn2) {
      due = kind;
      mark(HAPTIC);
    } else if (loudFailures() && !warned) {
      warned = true;
      console.warn("VIEW_HAPTIC: haptics() played nothing: call it in the handler before any await; a pulse after a result is Logic's lx.device.haptics(), through an action");
    }
  }
  function hapticTurn(on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    turn2 = on;
  }
  function takeHaptic() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = due;
    due = "";
    unmark(HAPTIC);
    return out;
  }
  function resetHaptic() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    due = "";
    turn2 = false;
  }

  // src/runtime/key-commands.js
  var commandKeys = "BDEFGHIJKLMNOPQRSTUW0123456789/,.";
  var shiftCommandKeys = `${commandKeys}CV`;
  var name = /^(?:Mod\+(Shift\+)?(Enter|.)|(Mod\+Shift|Alt)\+Arrow(Up|Down))$/;
  var holders = [];
  var sent2 = null;
  var apple = (os) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return os === "macos" || os === "ios"};
  var spokenKey = { "/": "Slash", ",": "Comma", ".": "Period" };
  var arrows = { Up: "\u2191", Down: "\u2193" };
  function capsOn(chord, os) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [, shift, key, held3, arrow] = chord.match(name);
    const mac = apple(os);
    if (key === "Enter") return Object.freeze({
      keys: Object.freeze(mac ? ["\u2318", ...shift ? ["\u21E7"] : [], "\u21A9"] : ["Ctrl", ...shift ? ["Shift"] : [], "Enter"]),
      label: [mac ? "Command" : "Control", ...shift ? ["Shift"] : [], mac ? "Return" : "Enter"].join(" ")
    });
    if (held3 === "Alt")
      return Object.freeze({ keys: Object.freeze([mac ? "\u2325" : "Alt", arrows[arrow]]), label: `${mac ? "Option" : "Alt"} ${arrow} Arrow` });
    const shifted = shift || held3;
    return Object.freeze({
      keys: Object.freeze(mac ? ["\u2318", ...shifted ? ["\u21E7"] : [], arrows[arrow] ?? key] : ["Ctrl", ...shifted ? ["Shift"] : [], arrows[arrow] ?? key]),
      label: [mac ? "Command" : "Control", ...shifted ? ["Shift"] : [], arrow ? `${arrow} Arrow` : spokenKey[key] ?? key].join(" ")
    });
  }
  function isCommandChord(chord) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = typeof chord === "string" ? chord.match(name) : null;
    return !!match && (match[2] === void 0 || match[2] === "Enter" || (match[1] ? shiftCommandKeys : commandKeys).includes(match[2]));
  }
  function check(chord) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!isCommandChord(chord))
      throw Error(`VIEW_KEY_COMMAND: chord is "Mod+<key>" or "Mod+Shift+<key>", <key> Enter or one of ${commandKeys.split("").join(" ")} (and C or V with Shift), or Mod+Shift+ or Alt+ with ArrowUp or ArrowDown; got ${JSON.stringify(chord)}`);
  }
  function keyCaps(chord) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!render.active) throw Error("VIEW_SCOPE: keyCaps outside render");
    check(chord);
    return capsOn(chord, useEnv()?.os);
  }
  function holder() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const entry = {
      definition: null,
      commit(next) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const was = entry.definition;
        entry.definition = next;
        if (!holders.includes(entry)) holders.push(entry);
        if (was?.keys !== next.keys || was?.enabled !== next.enabled) mark(KEYS);
      },
      dispose() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = holders.indexOf(entry);
        if (at >= 0) {
          holders.splice(at, 1);
          mark(KEYS);
        }
      }
    };
    return entry;
  }
  function useKeyCommand(chord, run, settings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = hookKey("useKeyCommand");
    if (arguments.length < 2 || arguments.length > 3 || typeof run !== "function") throw Error("VIEW_KEY_COMMAND: useKeyCommand takes (chord, run, { enabled? })");
    check(chord);
    if (settings !== void 0 && (!settings || typeof settings !== "object" || Array.isArray(settings) || Object.keys(settings).some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return name2 !== "enabled"})))
      throw Error("VIEW_KEY_COMMAND: useKeyCommand takes options { enabled? }");
    const enabled2 = settings?.enabled === void 0 ? true : settings.enabled;
    if (typeof enabled2 !== "boolean") throw Error("VIEW_KEY_COMMAND: enabled is a boolean");
    const { cell } = cellOf(local2(key, null, "keyCommand"));
    cell.keyCommand ?? (cell.keyCommand = holder());
    render.candidate.resources.set(cell, { resource: cell.keyCommand, definition: { keys: chord, run, enabled: enabled2 } });
  }
  function takeKeyCommands() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const bound = JSON.stringify([...new Set(holders.filter((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.definition.enabled}).map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.definition.keys}))].sort());
    unmark(KEYS);
    if (bound === sent2) return "null";
    sent2 = bound;
    return bound;
  }
  var messageOf2 = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error instanceof Error ? `${error.name === "Error" ? "" : `${error.name}: `}${error.message}` : String(error)};
  function keyCommand(keys2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("a key command");
    let entry;
    for (let at = holders.length - 1; at >= 0 && !entry; at--) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { definition } = holders[at];
      if (definition.enabled && definition.keys === keys2) entry = holders[at];
    }
    if (!entry) return false;
    const before = new Map(page.updates);
    const fail4 = (thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const error = sited(thrown2);
      reportHandlerFailure(["useKeyCommand", "key", null], error);
      failHandler(`VIEW_HANDLER: the useKeyCommand for ${keys2} threw: ${messageOf2(error)}`);
    };
    try {
      const epoch3 = actionEpochNow();
      hapticTurn(true);
      const result2 = entry.definition.run();
      hapticTurn(false);
      if (result2 && typeof result2.then === "function") Promise.resolve(result2).catch((thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (hasActionEpoch(epoch3)) fail4(thrown2);
      });
    } catch (thrown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      hapticTurn(false);
      resetHaptic();
      page.updates.clear();
      for (const [cell, value] of before) {if(__lx_load(__lx_abort,0))throw __lx_abort;page.updates.set(cell, value);}
      fail4(thrown2);
    }
    return true;
  }
  function resetKeyCommands() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    holders = [];
    sent2 = null;
    mark(KEYS);
  }

  // src/runtime/range.js
  var thumbMark = Symbol("slider thumb");
  var drawn = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key === "color" || key.startsWith("padding")};
  var tall = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key === "height" || key === "minHeight" || key === "maxHeight"};
  var keys = (rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.keys(rule.style ?? {})};
  var pick = (style2, test) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.fromEntries(Object.entries(style2 ?? {}).filter(([key]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return test(key)}))};
  var over = { position: "absolute", top: 0, left: 0, right: 0 };
  function rangeSlider(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let {
      values,
      bind: bind2,
      thumbLabels,
      onChange,
      onChangeEnd,
      onPressChange,
      className,
      style: style2,
      min,
      max,
      step: step2,
      disabled,
      key,
      id,
      role,
      "data-testid": testId,
      "aria-label": label2,
      ariaLabel = label2,
      ...rest
    } = props;
    for (const name2 of ["value", "defaultValue", "bufferedValue", "aria-valuetext"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (rest[name2] !== void 0) throw Error(`VIEW_SLIDER: ${name2} belongs to a slider with one value`);}
    if (bind2 !== void 0) {
      if (values !== void 0) throw Error("VIEW_SLIDER: bind cannot be used with values");
      const cell = cellOf(bind2);
      if (!cell || render.candidate.locals.get(cell.key) !== cell.cell || !Array.isArray(bind2.value) || bind2.value.length !== 2)
        throw Error("VIEW_SLIDER: bind requires a mounted [number, number] useLocal cell");
      values = bind2.value;
      const heard = onChange;
      onChange = heard ? (next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        bind2.set(next);
        heard(next);
      } : (next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return bind2.set(next)};
    }
    if (role !== void 0) throw Error("VIEW_SLIDER: a slider with two values is a group of two sliders; it takes no role");
    if (!Array.isArray(values) || values.length !== 2 || !values.every((value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && Number.isFinite(value)}) || values[0] > values[1])
      throw Error("VIEW_SLIDER: values is [lower, upper], two numbers in order");
    if (!Array.isArray(thumbLabels) || thumbLabels.length !== 2 || !thumbLabels.every((label3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof label3 === "string" && label3.trim()}))
      throw Error('VIEW_A11Y: a slider with two values needs a name for each thumb; add thumbLabels={["From", "To"]}');
    if (typeof ariaLabel !== "string" || !ariaLabel.trim()) throw Error('VIEW_A11Y: <slider> needs an accessible name; add aria-label="\u2026"');
    for (const [name2, handler] of [["onChange", onChange], ["onChangeEnd", onChangeEnd]])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (handler !== void 0 && typeof handler !== "function") throw Error(`VIEW_SLIDER: ${name2} takes a function`);}
    const snap = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const one = { min, max, step: step2, value, ariaLabel };
      slider(one);
      return one.value;
    };
    const [lower, upper] = [snap(values[0]), snap(values[1])];
    const [own2, placed] = partitionClasses(className, (rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.when?.part || rule.when?.state || keys(rule).some(drawn)});
    const [height] = partitionClasses(placed, (rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keys(rule).some(tall)});
    const thumb = (at, label3, value, other, extra, ownStyle) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("slider", {
      ...rest,
      key: at,
      min,
      max,
      step: step2,
      disabled,
      value,
      "aria-label": label3,
      "data-testid": testId && `${testId}-${at}`,
      className: [own2, extra].filter(Boolean).join(" ") || void 0,
      style: ownStyle,
      [thumbMark]: { other, upper: at === "upper" },
      onChange: onChange && ((next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onChange(at === "upper" ? [lower, next] : [next, upper])}),
      onChangeEnd: onChangeEnd && ((next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onChangeEnd(at === "upper" ? [lower, next] : [next, upper])}),
      onPressChange
    })};
    const sized2 = pick(style2, (key2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return drawn(key2) || tall(key2)});
    const vertical = rest.orientation === "vertical";
    const groupStyle = pick(style2, (key2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !drawn(key2)});
    if (vertical && groupStyle.width === void 0 && !partitionClasses(placed, (rule) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return keys(rule).includes("width")})[0]) groupStyle.width = 48;
    const lowerThumb = thumb("lower", thumbLabels[0], lower, upper, height, vertical ? { ...sized2, width: "100%" } : sized2);
    const upperThumb = thumb("upper", thumbLabels[1], upper, lower, height, { ...sized2, ...over });
    return {
      node: h(
        "view",
        { key, id, role: "group", "aria-label": ariaLabel, "data-testid": testId, className: placed || void 0, style: groupStyle },
        lowerThumb,
        upperThumb
      ),
      finish() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      }
    };
  }

  // src/runtime/video.js
  var fields = [
    "paused",
    "ended",
    "buffering",
    "seeking",
    "loadState",
    "currentTime",
    "duration",
    "bufferedAhead",
    "videoWidth",
    "videoHeight",
    "playbackRate",
    "volume",
    "muted",
    "quality",
    "qualities",
    "error",
    "fullscreen"
  ];
  var empty = Object.freeze({
    paused: true,
    ended: false,
    buffering: false,
    seeking: false,
    loadState: "empty",
    currentTime: 0,
    duration: null,
    bufferedAhead: 0,
    videoWidth: 0,
    videoHeight: 0,
    playbackRate: 1,
    volume: 1,
    muted: false,
    quality: "auto",
    qualities: Object.freeze([]),
    error: null,
    fullscreen: false
  });
  var players = /* @__PURE__ */ new WeakMap();
  var readers = /* @__PURE__ */ new Map();
  var fullscreenName = null;
  var latest2 = /* @__PURE__ */ new Map();
  var failures = {
    VIDEO_SOURCE: ["E_INVALID_ARG", "sourceInvalid"],
    VIDEO_NOT_GRANTED: ["E_PERMISSION_DENIED", "sourceNotGranted"],
    VIDEO_NETWORK: ["E_NETWORK"],
    VIDEO_NOT_FOUND: ["E_NOT_FOUND"],
    VIDEO_FORMAT: ["E_NOT_SUPPORTED", "videoFormatUnsupported"],
    VIDEO_DECODE: ["E_INVALID_DATA", "videoDecodeFailed"],
    VIDEO_DECODERS: ["E_NOT_SUPPORTED", "videoDecoderMissing"],
    VIDEO_NO_PLAYER: ["E_NOT_SUPPORTED", "videoPlayerMissing"],
    VIDEO_UNSUPPORTED: ["E_NOT_SUPPORTED"],
    VIDEO_BUSY: ["E_QUOTA", "videoSessionLimit"]
  };
  function videoError(raw) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!raw) return null;
    const [code, reason] = failures[raw.code] ?? failures.VIDEO_SOURCE;
    const message = String(raw.message ?? "").replace(/^VIDEO_[A-Z_]+:\s*/, "") || code;
    return Object.freeze(reason ? { name: "LxError", code, reason, message, recoverable: !!raw.recoverable } : { name: "LxError", code, message, recoverable: !!raw.recoverable });
  }
  var fullscreenPlayer = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return fullscreenName};
  function resetVideos() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    fullscreenName = null;
    latest2.clear();
    syncOrientation();
  }
  var orientation = "";
  function syncOrientation() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { videoWidth: w = 0, videoHeight: h2 = 0 } = fullscreenName !== null && latest2.get(fullscreenName) || {};
    const next = fullscreenName === null ? "" : w === h2 || w === 0 || h2 === 0 ? "free" : h2 > w ? "portrait" : "landscape";
    if (next === orientation) return;
    orientation = next;
    globalThis.__lingxiaVideoOrientation?.(next);
  }
  function fullscreenHandler(name2, handler) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    const handlers2 = (_a2 = render.candidate).fullscreenHandlers ?? (_a2.fullscreenHandlers = /* @__PURE__ */ new Map());
    if (!handlers2.has(name2)) handlers2.set(name2, []);
    handlers2.get(name2).push(handler);
  }
  function setFullscreen(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (fullscreenName === name2) return;
    const touched = [fullscreenName, name2].filter((n) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return n !== null});
    fullscreenName = name2;
    page.invalidated = true;
    syncOrientation();
    for (const each of touched) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const reader of readers.get(each) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { key, cell } = cellOf(reader.binding);
      if (page.locals.get(key) === cell) reader.binding.set({ ...reader.binding.value, fullscreen: fullscreenName === each });
    }}
    for (const each of touched) {if(__lx_load(__lx_abort,0))throw __lx_abort;for (const handler of page.committed?.fullscreenHandlers?.get(each) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      try {
        handler(Object.freeze({ fullscreen: fullscreenName === each, timeStamp: Date.now() }));
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        report(error);
      }
    }}
  }
  var playerName = (handle2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return players.get(handle2)};
  function useVideo() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_VIDEO: useVideo takes no arguments");
    const key = hookKey("useVideo");
    return player(key, siteName(key));
  }
  var usePlayer = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return player(hookKey("usePlayer"), name2)};
  function player(key, name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const binding = local2(key, latest2.get(name2) ?? empty, "video");
    const { cell } = cellOf(binding);
    let reader = cell.videoReader;
    if (!reader) {
      reader = cell.videoReader = { binding, read: /* @__PURE__ */ new Set() };
      if (!readers.has(name2)) readers.set(name2, /* @__PURE__ */ new Set());
      readers.get(name2).add(reader);
    }
    reader.read.clear();
    if (cell.videoHandle && players.get(cell.videoHandle) === name2) return cell.videoHandle;
    const handle2 = cell.videoHandle = {};
    for (const field2 of fields) {if(__lx_load(__lx_abort,0))throw __lx_abort;Object.defineProperty(handle2, field2, { enumerable: true, get() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (render.active) noteField(reader.read, field2);
      return field2 === "fullscreen" ? fullscreenName === name2 : binding.value[field2];
    } });}
    const { key: id } = cellOf(binding);
    const gone = (what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      outsideRender("video command");
      if (page.locals.get(id) === cell || render.candidate?.locals.get(id) === cell) return null;
      if (!cell.warned && marksDropped()) {
        cell.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_VIDEO: ${what}() did nothing: its useVideo is no longer mounted`);
      }
      return Promise.reject(abortReason("The component is no longer mounted"));
    };
    const command = (op, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const failure2 = globalThis.__lingxiaVideoCommand?.(`name:${name2}`, op, typeof value === "number" ? value : 0, typeof value === "string" ? value : "") ?? "VIDEO_NO_PLAYER: this host plays no video";
      if (!failure2) return Promise.resolve();
      const [code] = failure2.split(":", 1);
      const { message, ...fields3 } = videoError({ code, message: failure2, recoverable: code === "VIDEO_NETWORK" || code === "VIDEO_BUSY" });
      return Promise.reject(Object.assign(Error(message), fields3));
    };
    const number3 = (what, value, min, max) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) throw Error(`VIEW_VIDEO: ${what} takes a number in ${min}..${max}`);
      return value;
    };
    Object.assign(handle2, {
      play: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("play") ?? command("play")},
      pause: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("pause") ?? command("pause")},
      seek: (seconds) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("seek") ?? command("seek", number3("seek", seconds, 0, 1e7))},
      setMuted: (muted) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const left = gone("setMuted");
        if (left) return left;
        if (typeof muted !== "boolean") throw Error("VIEW_VIDEO: setMuted takes a boolean");
        return command("muted", +muted);
      },
      setVolume: (volume) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("setVolume") ?? command("volume", number3("setVolume", volume, 0, 1))},
      setPlaybackRate: (rate) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("setPlaybackRate") ?? command("rate", number3("setPlaybackRate", rate, 0.25, 4))},
      setQuality: (quality) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const left = gone("setQuality");
        if (left) return left;
        if (typeof quality !== "string" || !quality) throw Error('VIEW_VIDEO: setQuality takes "auto" or a label of sources');
        return command("quality", quality);
      },
      retry: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("retry") ?? command("retry")},
      requestFullscreen: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return gone("requestFullscreen") ?? (setFullscreen(name2), Promise.resolve())},
      exitFullscreen: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const left = gone("exitFullscreen");
        if (left) return left;
        if (fullscreenName === name2) setFullscreen(null);
        return Promise.resolve();
      }
    });
    Object.freeze(handle2);
    players.set(handle2, name2);
    return handle2;
  }
  var same4 = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.is(a, b) || typeof a === "object" && typeof b === "object" && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b)};
  function videoStatus(name2, status) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const next = Object.freeze({ ...status, fullscreen: fullscreenName === name2, qualities: Object.freeze([...status.qualities ?? []]), error: videoError(status.error) });
    latest2.set(name2, next);
    if (name2 === fullscreenName) syncOrientation();
    const named6 = readers.get(name2);
    for (const reader of named6 ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { key, cell } = cellOf(reader.binding);
      if (page.locals.get(key) !== cell) {
        named6.delete(reader);
        continue;
      }
      const current3 = reader.binding.value;
      if ([...reader.read].some((field2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !same4(current3[field2], next[field2])})) reader.binding.set(next);
      else cell.value = next;
    }
  }

  // src/runtime/canvas-path.js
  var PATH_OP = Object.freeze({
    SAVE: 0,
    RESTORE: 1,
    TRANSFORM: 2,
    SET_TRANSFORM: 3,
    BEGIN_PATH: 11,
    MOVE: 12,
    LINE: 13,
    QUAD: 14,
    CUBIC: 15,
    ARC: 16,
    RECT: 17,
    ROUND_RECT: 18,
    CLOSE: 19,
    ELLIPSE: 27,
    ARC_TO: 28,
    RESET: 50
  });
  var P = PATH_OP;
  var COORD = 1e7;
  var RADIUS = 1e4;
  var TAU = 2 * Math.PI;
  var IDENTITY = Object.freeze([1, 0, 0, 1, 0, 0]);
  var finite2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && Number.isFinite(value) && Math.abs(value) <= COORD};
  var all = (values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (let i = 0; i < values.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!finite2(values[i])) return false;}
    return true;
  };
  var thrown = (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const error = name2 === "TypeError" ? TypeError(message) : name2 === "RangeError" ? RangeError(message) : Error(message);
    if (error.name !== name2) error.name = name2;
    error.code = "VIEW_CANVAS";
    return error;
  };
  var times2 = (m, [a, b, c, d, e, f]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [
    m[0] * a + m[2] * b,
    m[1] * a + m[3] * b,
    m[0] * c + m[2] * d,
    m[1] * c + m[3] * d,
    m[0] * e + m[2] * f + m[4],
    m[1] * e + m[3] * f + m[5]
  ]};
  var apply = (m, x, y) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]};
  function invert([a, b, c, d, e, f]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const det = a * d - b * c;
    if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return null;
    return [d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det];
  }
  function pathMethods(emit) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const op = (code, ...args) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (all(args)) emit(code, ...args);
    };
    return {
      closePath() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        emit(P.CLOSE);
      },
      moveTo(x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(P.MOVE, x, y);
      },
      lineTo(x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(P.LINE, x, y);
      },
      quadraticCurveTo(cx2, cy, x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(P.QUAD, cx2, cy, x, y);
      },
      bezierCurveTo(c1x, c1y, c2x, c2y, x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(P.CUBIC, c1x, c1y, c2x, c2y, x, y);
      },
      arc(x, y, radius, start, end3, counterclockwise = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!all([x, y, radius, start, end3])) return;
        if (radius < 0) throw thrown("IndexSizeError", "arc takes a radius of 0 or more");
        emit(P.ARC, x, y, radius, start, end3, counterclockwise ? 1 : 0);
      },
      ellipse(x, y, radiusX, radiusY, rotation, start, end3, counterclockwise = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!all([x, y, radiusX, radiusY, rotation, start, end3])) return;
        if (radiusX < 0 || radiusY < 0) throw thrown("IndexSizeError", "ellipse takes radii of 0 or more");
        emit(P.ELLIPSE, x, y, radiusX, radiusY, rotation, start, end3, counterclockwise ? 1 : 0);
      },
      arcTo(x1, y1, x2, y2, radius) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!all([x1, y1, x2, y2, radius])) return;
        if (radius < 0) throw thrown("IndexSizeError", "arcTo takes a radius of 0 or more");
        emit(P.ARC_TO, x1, y1, x2, y2, radius);
      },
      rect(x, y, w, h2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(P.RECT, x, y, w, h2);
      },
      roundRect(x, y, w, h2, radii = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!all([x, y, w, h2])) return;
        const list2 = typeof radii === "number" ? [radii] : Array.isArray(radii) ? radii : null;
        if (!list2) throw thrown("TypeError", "roundRect takes a radius or a list of radii");
        if (!list2.length || list2.length > 4) throw thrown("RangeError", "roundRect takes 1 to 4 radii");
        if (list2.some((r) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof r !== "number"})) throw thrown("TypeError", "roundRect takes radii as numbers");
        if (list2.some((r) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !Number.isFinite(r)})) return;
        if (list2.some((r) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return r < 0})) throw thrown("RangeError", "roundRect takes radii of 0 or more");
        const [a, b = a, c = a, d = b] = list2;
        emit(P.ROUND_RECT, x, y, w, h2, ...[a, b, c, d].map((r) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.min(r, RADIUS)}));
      }
    };
  }
  var records = /* @__PURE__ */ new WeakMap();
  var pathData = (path) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return records.get(path)};
  var Path2D = class _Path2D {
    constructor(source3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = { ops: [], version: 0 };
      records.set(this, data);
      const emit = (...values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        data.ops.push(...values);
        data.version++;
      };
      Object.assign(this, pathMethods(emit));
      if (source3 instanceof _Path2D) data.ops.push(...records.get(source3).ops);
      else if (source3 !== void 0) svgPath(String(source3), emit);
      Object.freeze(this);
    }
    /** Appends `path`'s subpaths, placed by `transform` (a 2D matrix init) if given. */
    addPath(path, transform) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const other = records.get(path);
      if (!other) throw thrown("TypeError", "addPath takes a Path2D");
      const data = records.get(this);
      const m = transform === void 0 ? IDENTITY : matrixInit(transform);
      if (!m.every(Number.isFinite)) return;
      const identity2 = m.every((v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v === IDENTITY[i]});
      if (!identity2) data.ops.push(P.SET_TRANSFORM, ...m);
      for (let i = 0; i < other.ops.length; i += opLength(other.ops, i)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (other.ops[i] === P.SET_TRANSFORM && !identity2) data.ops.push(P.SET_TRANSFORM, ...times2(m, other.ops.slice(i + 1, i + 7)));
        else for (let j = 0; j < opLength(other.ops, i); j++) {if(__lx_load(__lx_abort,0))throw __lx_abort;data.ops.push(other.ops[i + j]);}
      }
      if (!identity2 || other.ops.includes(P.SET_TRANSFORM)) data.ops.push(P.SET_TRANSFORM, ...IDENTITY);
      data.version++;
    }
  };
  function matrixInit(init) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (init === null || typeof init !== "object") throw thrown("TypeError", "a matrix is an object of a..f or m11..m42");
    const pick2 = (short, long, fallback) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [x, y] = [init[short], init[long]];
      if (x !== void 0 && y !== void 0 && x !== y && !(x !== x && y !== y))
        throw thrown("TypeError", `a matrix takes ${short} and ${long} equal when both are given`);
      return x ?? y ?? fallback;
    };
    return [pick2("a", "m11", 1), pick2("b", "m12", 0), pick2("c", "m21", 0), pick2("d", "m22", 1), pick2("e", "m41", 0), pick2("f", "m42", 0)];
  }
  function svgPath(source3, emit) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const tokens2 = source3.match(/[MmLlHhVvCcSsQqTtAaZz]|[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|\S/g) ?? [];
    let at = 0, x = 0, y = 0, sx = 0, sy = 0, command = "", cx2 = null, cy = null, qx = null, qy = null;
    const number3 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const token2 = tokens2[at];
      if (token2 === void 0 || !/^[+-]?(?:\d|\.\d)/.test(token2)) throw SVG_END;
      at++;
      return Number(token2);
    };
    const flag = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const token2 = tokens2[at];
      if (token2 === "0" || token2 === "1") {
        at++;
        return token2 === "1";
      }
      if (/^[01]/.test(token2 ?? "")) {
        tokens2[at] = token2.slice(1);
        return token2[0] === "1";
      }
      throw SVG_END;
    };
    try {
      while (at < tokens2.length) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const token2 = tokens2[at];
        if (/^[A-Za-z]$/.test(token2)) {
          command = token2;
          at++;
        } else if (!command || /[Zz]/.test(command)) break;
        else if (command === "M") command = "L";
        else if (command === "m") command = "l";
        if (!/[MmLlHhVvCcSsQqTtAaZz]/.test(command)) break;
        const rel = command === command.toLowerCase();
        const ox = rel ? x : 0, oy = rel ? y : 0;
        const upper = command.toUpperCase();
        let control = null, quadControl = null;
        switch (upper) {
          case "M":
            x = ox + number3();
            y = oy + number3();
            sx = x;
            sy = y;
            emit(P.MOVE, x, y);
            break;
          case "L":
            x = ox + number3();
            y = oy + number3();
            emit(P.LINE, x, y);
            break;
          case "H":
            x = ox + number3();
            emit(P.LINE, x, y);
            break;
          case "V":
            y = oy + number3();
            emit(P.LINE, x, y);
            break;
          case "C": {
            const c1 = [ox + number3(), oy + number3()], c2 = [ox + number3(), oy + number3()];
            x = ox + number3();
            y = oy + number3();
            emit(P.CUBIC, ...c1, ...c2, x, y);
            control = c2;
            break;
          }
          case "S": {
            const c1 = cx2 === null ? [x, y] : [2 * x - cx2, 2 * y - cy];
            const c2 = [ox + number3(), oy + number3()];
            x = ox + number3();
            y = oy + number3();
            emit(P.CUBIC, ...c1, ...c2, x, y);
            control = c2;
            break;
          }
          case "Q": {
            const c = [ox + number3(), oy + number3()];
            x = ox + number3();
            y = oy + number3();
            emit(P.QUAD, ...c, x, y);
            quadControl = c;
            break;
          }
          case "T": {
            const c = qx === null ? [x, y] : [2 * x - qx, 2 * y - qy];
            x = ox + number3();
            y = oy + number3();
            emit(P.QUAD, ...c, x, y);
            quadControl = c;
            break;
          }
          case "A": {
            const rx = Math.abs(number3()), ry = Math.abs(number3()), rotation = number3();
            const large = flag(), sweep = flag();
            const [x0, y0] = [x, y];
            x = ox + number3();
            y = oy + number3();
            svgArc(emit, x0, y0, rx, ry, rotation * Math.PI / 180, large, sweep, x, y);
            break;
          }
          case "Z":
            emit(P.CLOSE);
            x = sx;
            y = sy;
            break;
        }
        [cx2, cy] = control ?? [null, null];
        [qx, qy] = quadControl ?? [null, null];
      }
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (error !== SVG_END) throw error;
    }
  }
  var SVG_END = Symbol("svg path end");
  function svgArc(emit, x0, y0, rx, ry, phi, large, sweep, x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (x0 === x && y0 === y) return;
    if (!rx || !ry) {
      emit(P.LINE, x, y);
      return;
    }
    const [cos, sin] = [Math.cos(phi), Math.sin(phi)];
    const dx = (x0 - x) / 2, dy = (y0 - y) / 2;
    const x1 = cos * dx + sin * dy, y1 = -sin * dx + cos * dy;
    const lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if (lambda > 1) {
      rx *= Math.sqrt(lambda);
      ry *= Math.sqrt(lambda);
    }
    const num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    const den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    const k = (large === sweep ? -1 : 1) * Math.sqrt(Math.max(0, num / den));
    const ccx = k * rx * y1 / ry, ccy = -k * ry * x1 / rx;
    const centerX = cos * ccx - sin * ccy + (x0 + x) / 2, centerY = sin * ccx + cos * ccy + (y0 + y) / 2;
    const angle2 = (ux, uy) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.atan2(uy, ux)};
    const start = angle2((x1 - ccx) / rx, (y1 - ccy) / ry);
    let delta = angle2((-x1 - ccx) / rx, (-y1 - ccy) / ry) - start;
    if (sweep && delta < 0) delta += TAU;
    if (!sweep && delta > 0) delta -= TAU;
    emit(P.ELLIPSE, centerX, centerY, rx, ry, phi, start, start + delta, sweep ? 0 : 1);
  }
  var FIXED = [
    0,
    0,
    6,
    6,
    1,
    1,
    1,
    1,
    1,
    1,
    -1,
    0,
    2,
    2,
    4,
    6,
    6,
    4,
    8,
    0,
    1,
    0,
    1,
    4,
    4,
    -1,
    -1,
    8,
    5,
    1,
    4,
    -1,
    1,
    1,
    6,
    1,
    1,
    1,
    -1,
    -1,
    -1,
    1,
    1,
    1,
    1,
    -1,
    2,
    1,
    2,
    -1,
    0,
    7
  ];
  var GEOMETRY = [4, 6, 3];
  function opLength(ops, i) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const code = ops[i], fixed2 = FIXED[code];
    if (fixed2 >= 0) return 1 + fixed2;
    switch (code) {
      case 10:
        return 3 + ops[i + 2];
      // LINE_DASH offset n …
      case 25:
        return 3 + 2 * ops[i + 2];
      // POINTS radius n …
      case 26:
        return 2 + 4 * ops[i + 1];
      // RECTS n …
      case 31: {
        const g = GEOMETRY[ops[i + 1]];
        return 3 + g + 3 * ops[i + 2 + g];
      }
      // GRADIENT
      case 38:
      case 39:
        return ops[i + 4] ? 6 : 5;
      // FILL_TEXT / STROKE_TEXT
      case 40:
        return 3 + [2, 4, 8][ops[i + 2]];
      // DRAW_IMAGE
      case 45:
        return 2 + ops[i + 1];
      // PATH n …
      case 49:
        return 2 + 2 * ops[i + 1];
      // LINES n …
      default:
        throw Error(`VIEW_CANVAS: unknown op ${code}`);
    }
  }
  var TOLERANCE = 0.05;
  var sweepOf = (start, end3, ccw) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (ccw) {
      const delta2 = start - end3;
      return delta2 >= TAU ? -TAU : -((delta2 % TAU + TAU) % TAU);
    }
    const delta = end3 - start;
    return delta >= TAU ? TAU : (delta % TAU + TAU) % TAU;
  };
  function flatten2(ops, from = 0, to = ops.length, matrix = IDENTITY, stack = []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const subpaths = [];
    let m = matrix, saved2 = [...stack], sub = null, start = null;
    const scale = (m2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.max(Math.hypot(m2[0], m2[1]), Math.hypot(m2[2], m2[3]), 1e-9)};
    const begin2 = (x, y) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      sub = { points: [x, y], closed: false };
      subpaths.push(sub);
      start = [x, y];
    };
    const current3 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sub && [sub.points[sub.points.length - 2], sub.points[sub.points.length - 1]]};
    const to2 = (x, y) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!sub) begin2(x, y);
      else sub.points.push(x, y);
    };
    const curve = (steps2, at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (let s = 1; s <= steps2; s++) {if(__lx_load(__lx_abort,0))throw __lx_abort;to2(...at(s / steps2));}
    };
    const stepsFor = (length4) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.min(256, Math.max(1, Math.ceil(Math.sqrt(length4 / TOLERANCE) / 2)))};
    const arcPoints = (cx2, cy, rx, ry, rotation, startAngle, swept) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const point = (t2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const [ux, uy] = [rx * Math.cos(t2), ry * Math.sin(t2)];
        return apply(m, cx2 + ux * Math.cos(rotation) - uy * Math.sin(rotation), cy + ux * Math.sin(rotation) + uy * Math.cos(rotation));
      };
      const first = point(startAngle);
      to2(...first);
      if (!(rx > 0 && ry > 0) || !swept) return;
      const steps2 = Math.min(512, Math.max(2, Math.ceil(Math.abs(swept) * Math.sqrt(Math.max(rx, ry) * scale(m) / TOLERANCE) / 4)));
      for (let s = 1; s <= steps2; s++) {if(__lx_load(__lx_abort,0))throw __lx_abort;to2(...point(startAngle + swept * s / steps2));}
    };
    for (let i = from; i < to; i += opLength(ops, i)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const code = ops[i], a = (k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ops[i + 1 + k]};
      switch (code) {
        case P.SAVE:
          saved2.push(m);
          break;
        case P.RESTORE:
          if (saved2.length) m = saved2.pop();
          break;
        case P.TRANSFORM:
          m = times2(m, [a(0), a(1), a(2), a(3), a(4), a(5)]);
          break;
        case P.SET_TRANSFORM:
          m = [a(0), a(1), a(2), a(3), a(4), a(5)];
          break;
        case P.BEGIN_PATH:
        case P.RESET:
          subpaths.length = 0;
          sub = null;
          start = null;
          if (code === P.RESET) {
            m = IDENTITY;
            saved2 = [];
          }
          break;
        case P.MOVE:
          begin2(...apply(m, a(0), a(1)));
          break;
        case P.LINE:
          to2(...apply(m, a(0), a(1)));
          break;
        case P.QUAD: {
          const c = apply(m, a(0), a(1)), p = apply(m, a(2), a(3));
          if (!sub) begin2(...c);
          const p0 = current3();
          curve(stepsFor(Math.hypot(c[0] - p0[0], c[1] - p0[1]) + Math.hypot(p[0] - c[0], p[1] - c[1])), (t2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            const u = 1 - t2;
            return [u * u * p0[0] + 2 * u * t2 * c[0] + t2 * t2 * p[0], u * u * p0[1] + 2 * u * t2 * c[1] + t2 * t2 * p[1]];
          });
          break;
        }
        case P.CUBIC: {
          const c1 = apply(m, a(0), a(1)), c2 = apply(m, a(2), a(3)), p = apply(m, a(4), a(5));
          if (!sub) begin2(...c1);
          const p0 = current3();
          const length4 = Math.hypot(c1[0] - p0[0], c1[1] - p0[1]) + Math.hypot(c2[0] - c1[0], c2[1] - c1[1]) + Math.hypot(p[0] - c2[0], p[1] - c2[1]);
          curve(stepsFor(length4), (t2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            const u = 1 - t2;
            return [
              u * u * u * p0[0] + 3 * u * u * t2 * c1[0] + 3 * u * t2 * t2 * c2[0] + t2 * t2 * t2 * p[0],
              u * u * u * p0[1] + 3 * u * u * t2 * c1[1] + 3 * u * t2 * t2 * c2[1] + t2 * t2 * t2 * p[1]
            ];
          });
          break;
        }
        case P.ARC:
          arcPoints(a(0), a(1), a(2), a(2), 0, a(3), sweepOf(a(3), a(4), a(5) === 1));
          break;
        case P.ELLIPSE:
          arcPoints(a(0), a(1), a(2), a(3), a(4), a(5), sweepOf(a(5), a(6), a(7) === 1));
          break;
        case P.ARC_TO: {
          const [x1, y1, x2, y2, r] = [a(0), a(1), a(2), a(3), a(4)];
          if (!sub) {
            begin2(...apply(m, x1, y1));
            break;
          }
          const inverse = invert(m);
          if (!inverse) break;
          const [x0, y0] = apply(inverse, ...current3());
          const [ix, iy, ox, oy] = [x0 - x1, y0 - y1, x2 - x1, y2 - y1];
          const turn3 = ix * oy - iy * ox;
          if (x0 === x1 && y0 === y1 || x1 === x2 && y1 === y2 || r === 0 || Math.abs(turn3) < 1e-9 * Math.hypot(ix, iy) * Math.hypot(ox, oy)) {
            to2(...apply(m, x1, y1));
            break;
          }
          const [il, ol] = [Math.hypot(ix, iy), Math.hypot(ox, oy)];
          const [inx, iny, onx, ony] = [ix / il, iy / il, ox / ol, oy / ol];
          const half = Math.acos(Math.max(-1, Math.min(1, inx * onx + iny * ony))) / 2;
          const reach2 = r / Math.tan(half);
          const [bx, by] = [inx + onx, iny + ony], bl = Math.hypot(bx, by);
          const [ccx, ccy] = [x1 + bx / bl * (r / Math.sin(half)), y1 + by / bl * (r / Math.sin(half))];
          const startAngle = Math.atan2(y1 + iny * reach2 - ccy, x1 + inx * reach2 - ccx);
          const endAngle = Math.atan2(y1 + ony * reach2 - ccy, x1 + onx * reach2 - ccx);
          const swept = ((endAngle - startAngle + Math.PI) % TAU + TAU) % TAU - Math.PI;
          arcPoints(ccx, ccy, r, r, 0, startAngle, swept);
          break;
        }
        case P.RECT: {
          const [x, y, w, h2] = [a(0), a(1), a(2), a(3)];
          begin2(...apply(m, x, y));
          to2(...apply(m, x + w, y));
          to2(...apply(m, x + w, y + h2));
          to2(...apply(m, x, y + h2));
          sub.closed = true;
          begin2(...apply(m, x, y));
          break;
        }
        case P.ROUND_RECT: {
          const [x, y, w, h2] = [a(0), a(1), a(2), a(3)];
          let r = [a(4), a(5), a(6), a(7)];
          const sides3 = [Math.abs(w) / (r[0] + r[1]), Math.abs(h2) / (r[1] + r[2]), Math.abs(w) / (r[2] + r[3]), Math.abs(h2) / (r[3] + r[0])];
          const fit = Math.min(1, ...sides3.filter(Number.isFinite));
          r = r.map((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v * fit});
          const [sx, sy] = [Math.sign(w) || 1, Math.sign(h2) || 1];
          const centers = [[x + sx * r[0], y + sy * r[0]], [x + w - sx * r[1], y + sy * r[1]], [x + w - sx * r[2], y + h2 - sy * r[2]], [x + sx * r[3], y + h2 - sy * r[3]]];
          const starts = [Math.PI, -Math.PI / 2, 0, Math.PI / 2];
          sub = null;
          centers.forEach(([ccx, ccy], k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!r[k]) {
              to2(...apply(m, [x, x + w, x + w, x][k], [y, y, y + h2, y + h2][k]));
              return;
            }
            const [rx, ry] = [sx * r[k], sy * r[k]];
            const steps2 = Math.max(2, Math.ceil(Math.sqrt(r[k] * scale(m) / TOLERANCE)));
            for (let s = 0; s <= steps2; s++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
              const t2 = starts[k] + Math.PI / 2 * s / steps2;
              to2(...apply(m, ccx + Math.abs(rx) * Math.cos(t2) * sx, ccy + Math.abs(ry) * Math.sin(t2) * sy));
            }
          });
          if (sub) sub.closed = true;
          begin2(...apply(m, x, y));
          break;
        }
        case P.CLOSE:
          if (sub) {
            sub.closed = true;
            begin2(...start);
          }
          break;
        default:
          break;
      }
    }
    return subpaths.filter((s) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return s.points.length >= 4 || s.closed});
  }
  function pointInPath(subpaths, x, y, evenodd) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let winding = 0;
    for (const { points } of subpaths) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const n = points.length / 2;
      if (n < 2) continue;
      for (let i = 0; i < n; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const [x0, y0, x1, y1] = [points[2 * i], points[2 * i + 1], points[2 * ((i + 1) % n)], points[2 * ((i + 1) % n) + 1]];
        if (segmentDistance(x, y, x0, y0, x1, y1) < 1e-9) return true;
        if (y0 <= y) {
          if (y1 > y && cross(x0, y0, x1, y1, x, y) > 0) winding++;
        } else if (y1 <= y && cross(x0, y0, x1, y1, x, y) < 0) winding--;
      }
    }
    return evenodd ? winding % 2 !== 0 : winding !== 0;
  }
  var cross = (x0, y0, x1, y1, x, y) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0)};
  function segmentDistance(x, y, x0, y0, x1, y1) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [dx, dy] = [x1 - x0, y1 - y0], length4 = dx * dx + dy * dy;
    const t2 = length4 ? Math.max(0, Math.min(1, ((x - x0) * dx + (y - y0) * dy) / length4)) : 0;
    return Math.hypot(x - x0 - t2 * dx, y - y0 - t2 * dy);
  }
  function pointInStroke(subpaths, x, y, style2, matrix) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const inverse = invert(matrix);
    if (!inverse) return false;
    const [px, py] = apply(inverse, x, y);
    const hw = style2.width / 2;
    for (const sub of subpaths) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const points = [];
      for (let i = 0; i < sub.points.length; i += 2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const [ux, uy] = apply(inverse, sub.points[i], sub.points[i + 1]);
        if (points.length && ux === points[points.length - 2] && uy === points[points.length - 1]) continue;
        points.push(ux, uy);
      }
      const closed2 = sub.closed && points.length >= 6;
      if (closed2 && points[0] === points[points.length - 2] && points[1] === points[points.length - 1]) points.length -= 2;
      const pieces = style2.dash.length ? dashed(points, closed2, style2.dash, style2.dashOffset) : [{ points, closed: closed2 }];
      for (const piece of pieces) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (inPiece(piece, px, py, hw, style2)) return true;}
    }
    return false;
  }
  function inPiece({ points, closed: closed2 }, px, py, hw, style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const n = points.length / 2;
    if (n < 2) return false;
    const at = (i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [points[2 * (i % n)], points[2 * (i % n) + 1]]};
    const segments = closed2 ? n : n - 1;
    for (let i = 0; i < segments; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [x0, y0] = at(i), [x1, y1] = at(i + 1);
      const length4 = Math.hypot(x1 - x0, y1 - y0);
      if (!length4) continue;
      const [ux, uy] = [(x1 - x0) / length4, (y1 - y0) / length4];
      const along = (px - x0) * ux + (py - y0) * uy, across = Math.abs((px - x0) * -uy + (py - y0) * ux);
      const before = !closed2 && i === 0 && style2.cap === 2 ? -hw : 0;
      const after = !closed2 && i === segments - 1 && style2.cap === 2 ? length4 + hw : length4;
      if (across <= hw && along >= before && along <= after) return true;
    }
    if (!closed2 && style2.cap === 1) for (const i of [0, n - 1]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [cx2, cy] = at(i);
      if (Math.hypot(px - cx2, py - cy) <= hw) return true;
    }
    for (let i = closed2 ? 0 : 1; i < (closed2 ? n : n - 1); i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [vx, vy] = at(i), [ax, ay] = at(i + n - 1), [bx, by] = at(i + 1);
      if (inJoin(px, py, vx, vy, ax, ay, bx, by, hw, style2)) return true;
    }
    return false;
  }
  function inJoin(px, py, vx, vy, ax, ay, bx, by, hw, style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (style2.join === 1) return Math.hypot(px - vx, py - vy) <= hw;
    const [l1, l2] = [Math.hypot(vx - ax, vy - ay), Math.hypot(bx - vx, by - vy)];
    if (!l1 || !l2) return false;
    const [d1x, d1y, d2x, d2y] = [(vx - ax) / l1, (vy - ay) / l1, (bx - vx) / l2, (by - vy) / l2];
    const turn3 = d1x * d2y - d1y * d2x;
    if (Math.abs(turn3) < 1e-12) return false;
    const side2 = turn3 > 0 ? -1 : 1;
    const o1 = [vx + side2 * -d1y * hw, vy + side2 * d1x * hw], o2 = [vx + side2 * -d2y * hw, vy + side2 * d2x * hw];
    const polygon = [[vx, vy], o1];
    if (style2.join === 0) {
      const cosTheta = -(d1x * d2x + d1y * d2y);
      const ratio = 1 / Math.sin(Math.acos(Math.max(-1, Math.min(1, cosTheta))) / 2);
      if (ratio <= style2.miter) {
        const [mx, my] = [-d1y * side2 + -d2y * side2, d1x * side2 + d2x * side2], ml = Math.hypot(mx, my);
        polygon.push([vx + mx / ml * hw * ratio, vy + my / ml * hw * ratio]);
      }
    }
    polygon.push(o2);
    return pointInPolygon(polygon, px, py);
  }
  function pointInPolygon(polygon, x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let inside = false, edge = false;
    for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [xi, yi] = polygon[i], [xj, yj] = polygon[j];
      if (segmentDistance(x, y, xi, yi, xj, yj) < 1e-9) edge = true;
      if (yi > y !== yj > y && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside;
    }
    return inside || edge;
  }
  function dashed(points, closed2, dash, offset) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const total = dash.reduce((sum, v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sum + v}, 0);
    if (!total) return [{ points, closed: closed2 }];
    const pieces = [];
    let index = 0, left = 0, on = true;
    let phase = (offset % total + total) % total;
    while (phase >= dash[index]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      phase -= dash[index];
      index = (index + 1) % dash.length;
      on = !on;
    }
    left = dash[index] - phase;
    const n = points.length / 2, count = closed2 ? n : n - 1;
    let piece = on ? [points[0], points[1]] : null;
    for (let i = 0; i < count; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let [x0, y0] = [points[2 * i], points[2 * i + 1]];
      const [x1, y1] = [points[2 * ((i + 1) % n)], points[2 * ((i + 1) % n) + 1]];
      let length4 = Math.hypot(x1 - x0, y1 - y0);
      while (length4 > left) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const t2 = left / length4;
        const [mx, my] = [x0 + (x1 - x0) * t2, y0 + (y1 - y0) * t2];
        if (on) {
          piece.push(mx, my);
          pieces.push({ points: piece, closed: false });
          piece = null;
        } else piece = [mx, my];
        on = !on;
        length4 -= left;
        [x0, y0] = [mx, my];
        index = (index + 1) % dash.length;
        left = dash[index];
      }
      left -= length4;
      if (on) piece.push(x1, y1);
    }
    if (on && piece && piece.length >= 4) pieces.push({ points: piece, closed: false });
    return pieces;
  }

  // src/runtime/canvas-filter.js
  var FILTER = Object.freeze({ BLUR: 0, OPACITY: 1, DROP_SHADOW: 2 });
  var FILTER_STEPS = 8;
  var ABSOLUTE2 = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
  var RELATIVE2 = /* @__PURE__ */ new Set(["em", "rem", "ex", "ch", "cap", "ic", "lh", "rlh", "vw", "vh", "vmin", "vmax", "vi", "vb"]);
  var COLOR_MATRIX = /* @__PURE__ */ new Set(["brightness", "contrast", "grayscale", "hue-rotate", "invert", "saturate", "sepia"]);
  var invalid4 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ kind: "invalid", message: `VIEW_CANVAS: ${message}` })};
  var unsupported3 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ kind: "unsupported", message: `VIEW_CANVAS: ${message}` })};
  function tokens(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = [];
    let depth = 0, start = -1;
    for (let i = 0; i <= text.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const c = text[i];
      if (c === void 0 || /\s/.test(c) && depth === 0) {
        if (start >= 0) {
          out.push(text.slice(start, i));
          start = -1;
        }
        continue;
      }
      if (start < 0) start = i;
      if (c === "(") depth++;
      else if (c === ")") {
        if (--depth < 0) return null;
        if (depth === 0) {
          out.push(text.slice(start, i + 1));
          start = -1;
        }
      }
    }
    return depth === 0 ? out : null;
  }
  function length3(token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)([a-z]*)$/i.exec(token2);
    if (!match) return invalid4(`${JSON.stringify(token2)} is not a length`);
    const value = Number(match[1]), unit = match[2].toLowerCase();
    if (!unit) return value === 0 ? 0 : invalid4(`${JSON.stringify(token2)} needs a unit`);
    if (ABSOLUTE2[unit]) return value * ABSOLUTE2[unit];
    if (RELATIVE2.has(unit)) return unsupported3(`a filter length in ${unit} is not drawn; use px`);
    return invalid4(`${JSON.stringify(token2)} is not a length`);
  }
  function amount(token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = /^((?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%?)$/i.exec(token2);
    if (!match) return invalid4(`${JSON.stringify(token2)} is not a number or percentage`);
    return Number(match[1]) / (match[2] ? 100 : 1);
  }
  var refused2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "object"};
  function step(fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const open3 = fn.indexOf("(");
    if (open3 <= 0 || !fn.endsWith(")")) return invalid4(`${JSON.stringify(fn)} is not a filter function`);
    const name2 = fn.slice(0, open3).toLowerCase();
    const args = tokens(fn.slice(open3 + 1, -1).trim());
    if (!args) return invalid4(`${JSON.stringify(fn)} is not a filter function`);
    if (name2 === "blur") {
      if (args.length > 1) return invalid4("blur() takes one length");
      const radius = args.length ? length3(args[0]) : 0;
      if (refused2(radius)) return radius;
      if (radius < 0) return invalid4("blur() takes a length of 0 or more");
      return [FILTER.BLUR, radius];
    }
    if (name2 === "opacity") {
      if (args.length > 1) return invalid4("opacity() takes one amount");
      const value = args.length ? amount(args[0]) : 1;
      return refused2(value) ? value : [FILTER.OPACITY, Math.min(value, 1)];
    }
    if (name2 === "drop-shadow") {
      const lengths = [], colors = [];
      for (const arg of args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const value = /^[+-]?[\d.]/.test(arg) ? length3(arg) : arg;
        if (refused2(value)) return value;
        (typeof value === "number" ? lengths : colors).push(value);
      }
      const colorAt2 = args.findIndex((arg) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !/^[+-]?[\d.]/.test(arg)});
      const apart = colorAt2 > 0 && colorAt2 < args.length - 1;
      if (lengths.length < 2 || lengths.length > 3 || colors.length > 1 || apart) return invalid4("drop-shadow() takes 2 or 3 lengths and a color before or after them");
      if (lengths[2] < 0) return invalid4("drop-shadow() takes a blur of 0 or more");
      const color = colors.length ? wireColor(parseColor(colors[0])) ?? parseColor(colors[0]) : "currentColor";
      if (typeof color !== "string") return color.kind === "unsupported" ? color : invalid4(`${JSON.stringify(colors[0])} is not a color`);
      return [FILTER.DROP_SHADOW, lengths[0], lengths[1], lengths[2] ?? 0, color];
    }
    if (COLOR_MATRIX.has(name2) || name2 === "url") return unsupported3(`${name2}() is a CSS filter the canvas does not draw`);
    return invalid4(`${JSON.stringify(name2)} is not a filter function`);
  }
  function parseFilter(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "string") return invalid4(`a filter is a string, not ${value === null ? "null" : typeof value}`);
    const text = value.trim();
    if (text.toLowerCase() === "none") return { shown: "none", steps: [] };
    const list2 = tokens(text);
    if (!list2 || !list2.length) return invalid4(`${JSON.stringify(value)} is not a filter list`);
    const steps2 = [];
    for (const fn of list2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const parsed = step(fn);
      if (!Array.isArray(parsed)) return parsed;
      steps2.push(parsed);
    }
    if (steps2.length > FILTER_STEPS) return unsupported3(`a filter draws at most ${FILTER_STEPS} functions`);
    return { shown: text, steps: steps2 };
  }

  // src/runtime/task.js
  var evaluated = false;
  var inPageTask = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return evaluated};
  function setPageTasks(on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    evaluated = on === true;
  }
  var yields = [];
  var scheduler = Object.freeze({
    yield() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!yields.length) globalThis.__lingxiaYield?.();
        yields.push(resolve);
      });
    }
  });
  function runYields() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const due2 = yields;
    yields = [];
    for (const resolve of due2) {if(__lx_load(__lx_abort,0))throw __lx_abort;resolve();}
    return due2.length;
  }
  function longTask(ms) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    globalThis.__lingxiaWarn?.(`VIEW_PERF: a page task ran ${Math.round(ms)} ms, past 1 s: yield with scheduler.yield() or setTimeout between chunks`);
  }
  var loading = 0;
  function contextLoading(delta) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const was = loading > 0;
    loading = Math.max(0, loading + delta);
    if (was !== loading > 0) globalThis.__lingxiaTaskWindow?.(loading > 0);
  }

  // src/runtime/events.js
  var named3 = (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof globalThis.DOMException === "function") return new globalThis.DOMException(message, name2);
    const error = Error(message);
    error.name = name2;
    return error;
  };
  var warn = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaWarn?.(`VIEW_HANDLER: ${message}`)};
  var legacyCodes = {
    IndexSizeError: 1,
    HierarchyRequestError: 3,
    WrongDocumentError: 4,
    InvalidCharacterError: 5,
    NoModificationAllowedError: 7,
    NotFoundError: 8,
    NotSupportedError: 9,
    InvalidStateError: 11,
    SyntaxError: 12,
    InvalidModificationError: 13,
    NamespaceError: 14,
    InvalidAccessError: 15,
    TypeMismatchError: 17,
    SecurityError: 18,
    NetworkError: 19,
    AbortError: 20,
    URLMismatchError: 21,
    QuotaExceededError: 22,
    TimeoutError: 23,
    InvalidNodeTypeError: 24,
    DataCloneError: 25
  };
  var FallbackDOMException = class extends Error {
    constructor(message = "", name2 = "Error") {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(String(message));
      Object.defineProperty(this, "name", { value: String(name2), configurable: true, writable: true });
    }
    get code() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return legacyCodes[this.name] ?? 0;
    }
  };
  var eventSlots = /* @__PURE__ */ new WeakMap();
  var FallbackEvent = class {
    constructor(type2, init) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (arguments.length === 0) throw TypeError("Event: the 'type' argument is required");
      const options3 = init ?? {};
      eventSlots.set(this, { target: null, currentTarget: null, canceled: false, stop: false, phase: 0 });
      Object.defineProperties(this, {
        type: { value: String(type2), enumerable: true },
        bubbles: { value: !!options3.bubbles, enumerable: true },
        cancelable: { value: !!options3.cancelable, enumerable: true },
        composed: { value: !!options3.composed, enumerable: true },
        timeStamp: { value: globalThis.performance?.now?.() ?? Date.now(), enumerable: true },
        isTrusted: { value: false, enumerable: true }
      });
    }
    get target() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return eventSlots.get(this)?.target ?? null;
    }
    get srcElement() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this.target;
    }
    get currentTarget() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return eventSlots.get(this)?.currentTarget ?? null;
    }
    get eventPhase() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return eventSlots.get(this)?.phase ?? 0;
    }
    get defaultPrevented() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return !!eventSlots.get(this)?.canceled;
    }
    get returnValue() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return !this.defaultPrevented;
    }
    preventDefault() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = eventSlots.get(this);
      if (own2 && this.cancelable) own2.canceled = true;
    }
    stopPropagation() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    }
    stopImmediatePropagation() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = eventSlots.get(this);
      if (own2) own2.stop = true;
    }
    composedPath() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this.currentTarget ? [this.currentTarget] : [];
    }
  };
  FallbackEvent.NONE = 0;
  FallbackEvent.CAPTURING_PHASE = 1;
  FallbackEvent.AT_TARGET = 2;
  FallbackEvent.BUBBLING_PHASE = 3;
  var listenerSlots = /* @__PURE__ */ new WeakMap();
  var listenersOf = (target) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let own2 = listenerSlots.get(target);
    if (!own2) listenerSlots.set(target, own2 = []);
    return own2;
  };
  var captureOf = (options3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof options3 === "boolean" ? options3 : !!options3?.capture};
  var FallbackEventTarget = class {
    addEventListener(type2, callback, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (callback == null) return;
      const settings = typeof options3 === "object" && options3 !== null ? options3 : {};
      if (settings.signal?.aborted) return;
      const own2 = listenersOf(this);
      type2 = String(type2);
      const capture2 = captureOf(options3);
      if (own2.some((e) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return e.type === type2 && e.callback === callback && e.capture === capture2})) return;
      const entry = { type: type2, callback, capture: capture2, once: !!settings.once, removed: false };
      own2.push(entry);
      settings.signal?.addEventListener?.("abort", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return this.removeEventListener(type2, callback, options3)});
    }
    removeEventListener(type2, callback, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = listenersOf(this);
      type2 = String(type2);
      const capture2 = captureOf(options3);
      const at = own2.findIndex((e) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return e.type === type2 && e.callback === callback && e.capture === capture2});
      if (at >= 0) {
        own2[at].removed = true;
        own2.splice(at, 1);
      }
    }
    dispatchEvent(event) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const slot2 = eventSlots.get(event);
      if (!slot2) throw TypeError("dispatchEvent: the argument is not an Event");
      if (slot2.phase !== 0) throw named3("InvalidStateError", "The event is already being dispatched");
      Object.assign(slot2, { target: this, currentTarget: this, phase: 2, stop: false });
      for (const entry of listenersOf(this).slice()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (entry.removed || entry.type !== event.type) continue;
        if (entry.once) this.removeEventListener(entry.type, entry.callback, entry.capture);
        const fn = entry.callback;
        try {
          if (typeof fn === "function") fn.call(this, event);
          else if (typeof fn?.handleEvent === "function") fn.handleEvent(event);
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          warn(`a ${event.type} listener threw: ${error?.stack ?? error}`);
        }
        if (slot2.stop) break;
      }
      Object.assign(slot2, { currentTarget: null, phase: 0 });
      return !slot2.canceled;
    }
  };
  var handlers = /* @__PURE__ */ new WeakMap();
  function handlerProperty(Class, type2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.defineProperty(Class.prototype, `on${type2}`, {
      configurable: true,
      enumerable: true,
      get() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return handlers.get(this)?.[type2]?.callback ?? null;
      },
      set(fn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        let own2 = handlers.get(this);
        if (!own2) handlers.set(this, own2 = {});
        const slot2 = own2[type2] ?? (own2[type2] = { callback: null, added: false });
        slot2.callback = typeof fn === "function" ? fn : null;
        if (slot2.callback && !slot2.added) {
          slot2.added = true;
          this.addEventListener(type2, (event) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return slot2.callback?.call(this, event)});
        }
      }
    });
  }
  var native = typeof globalThis.EventTarget === "function" && typeof globalThis.Event === "function";
  var TargetClass = native ? globalThis.EventTarget : FallbackEventTarget;
  var EventClass = native ? globalThis.Event : FallbackEvent;
  var DOMExceptionClass = typeof globalThis.DOMException === "function" ? globalThis.DOMException : FallbackDOMException;

  // src/runtime/gpu-canvas.js
  var ABANDON_MS = 1e4;
  var MAX_SCALE = 2;
  var WEBGL = /* @__PURE__ */ new Set(["webgl", "webgl2", "experimental-webgl"]);
  var visible = false;
  var deviceScale = 1;
  var live = /* @__PURE__ */ new Map();
  var warn2 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaWarn?.(message)};
  var fail = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaCanvasFailed?.(message.slice(0, 2048))};
  var messageOf3 = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error instanceof Error ? error.message : String(error)};
  var nameOf = (props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof props.ariaLabel === "string" && props.ariaLabel ? `WebGPU canvas ${JSON.stringify(props.ariaLabel)}` : typeof props["data-testid"] === "string" ? `WebGPU canvas ${JSON.stringify(props["data-testid"])}` : "a WebGPU canvas"};
  var nextTask = (fn) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return scheduler.yield().then(fn)};
  var pixels2 = (points, scale) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.max(1, Math.round(points * scale))};
  var _width, _height;
  var OffscreenCanvas = class extends TargetClass {
    constructor(width, height) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super();
      __privateAdd(this, _width);
      __privateAdd(this, _height);
      __privateSet(this, _width, width >>> 0);
      __privateSet(this, _height, height >>> 0);
    }
    get width() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _width);
    }
    set width(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateSet(this, _width, value >>> 0);
    }
    get height() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _height);
    }
    set height(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateSet(this, _height, value >>> 0);
    }
    getContext(type2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (WEBGL.has(type2)) warn2(`VIEW_WEBGPU: getContext('${type2}') on an OffscreenCanvas answers null: View has WebGPU: use three/webgpu, or Pixi with preference 'webgpu'`);
      return null;
    }
  };
  _width = new WeakMap();
  _height = new WeakMap();
  function contextCanvas(state2, record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const canvas = new OffscreenCanvas(record3.width, record3.height);
    const own2 = (axis, get) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
      get,
      configurable: true,
      set(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const want = axis === "width" ? state2.pixels[0] : state2.pixels[1], next = Number(value) >>> 0;
        if (Math.abs(next - want) > 1) {
          warn2(`VIEW_WEBGPU: ${state2.name} set its ${axis} to ${next} px, its box is ${want} px at scale ${state2.scale}: size the engine from onContext and onResize; the runtime sets the canvas size`);
          return;
        }
        record3[axis] = next;
      }
    })};
    Object.defineProperties(canvas, {
      width: own2("width", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return record3.width}),
      height: own2("height", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return record3.height}),
      getContext: { configurable: true, value(type2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (WEBGL.has(type2)) warn2(`VIEW_WEBGPU: ${state2.name} asked for getContext('${type2}'), which answers null: View has WebGPU: use three/webgpu, or Pixi with preference 'webgpu'`);
        return null;
      } }
    });
    return canvas;
  }
  function resolveWebGPUCanvas(props, cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { onResize, maxScale } = props;
    const onContext = props.onContext ?? live.get(cell)?.onContext;
    if (typeof onContext !== "function") throw Error("VIEW_CANVAS: onContext takes a function (event) => disposer");
    if (onResize !== void 0 && typeof onResize !== "function") throw Error("VIEW_CANVAS: onResize takes a function (event) => void");
    if (maxScale !== void 0 && !(typeof maxScale === "number" && maxScale > 0 && maxScale <= 8)) throw Error("VIEW_CANVAS: maxScale takes a scale above 0, up to 8");
    return { onContext, onResize, maxScale: maxScale ?? MAX_SCALE, name: nameOf(props) };
  }
  function canvasKind(props, cell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const kind = props.context === "webgpu" ? "webgpu" : "2d";
    cell.canvasKind ?? (cell.canvasKind = kind);
    if (cell.canvasKind !== kind && !cell.kindWarned) {
      cell.kindWarned = true;
      warn2(`VIEW_WEBGPU: ${nameOf(props)} changed its context to ${props.context === void 0 ? "none" : JSON.stringify(props.context)} after it mounted, which does nothing: give the canvas a new key to reopen it`);
    }
    return cell.canvasKind;
  }
  function commitGpuCanvases(canvases) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [cell, state2] of live) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!canvases.get(cell)?.gpu) close(cell, state2);}
    for (const [cell, { gpu: entry }] of canvases) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!entry) continue;
      let state2 = live.get(cell);
      if (!state2) {
        state2 = { onContext: entry.onContext, name: entry.name, box: null, scale: 1, pixels: [0, 0], record: null, needs: true, resize: false, serial: 0 };
        live.set(cell, state2);
      }
      state2.onResize = entry.onResize;
      state2.name = entry.name;
      if (state2.maxScale !== entry.maxScale) {
        state2.maxScale = entry.maxScale;
        resized(state2);
      }
    }
    trigger();
  }
  function gpuCanvasLayout(cell, width, height, scale) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof scale === "number" && scale > 0) deviceScale = scale;
    const state2 = live.get(cell);
    if (!state2 || !Number.isFinite(width) || !Number.isFinite(height)) return;
    if (state2.box?.width === width && state2.box?.height === height && state2.device === deviceScale) return;
    state2.box = { width, height };
    state2.device = deviceScale;
    resized(state2);
    trigger();
  }
  function resized(state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!state2.box) return;
    state2.scale = Math.min(state2.device ?? deviceScale, state2.maxScale ?? MAX_SCALE);
    state2.pixels = [pixels2(state2.box.width, state2.scale), pixels2(state2.box.height, state2.scale)];
    const { record: record3 } = state2;
    if (record3 && !record3.ended && (record3.sent[0] !== state2.pixels[0] || record3.sent[1] !== state2.pixels[1] || record3.scale !== state2.scale)) state2.resize = true;
  }
  var empty2 = (box) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !box || box.width <= 0 || box.height <= 0};
  function trigger() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!visible) return;
    for (const state2 of live.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.needs && !state2.opening && !empty2(state2.box) && (!state2.record || state2.record.free)) {
        state2.opening = true;
        nextTask(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return open2(state2)});
      } else if (state2.resize && state2.record?.state === "settled" && !state2.record.ended && !empty2(state2.box) && !state2.resizing) {
        state2.resizing = true;
        nextTask(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return deliverResize(state2)});
      }
    }
  }
  function open2(state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    state2.opening = false;
    if (state2.closed || !state2.needs || !visible || empty2(state2.box)) return;
    state2.needs = false;
    state2.resize = false;
    const controller = new AbortController2();
    const record3 = {
      serial: ++state2.serial,
      controller,
      state: "pending",
      disposer: null,
      ended: false,
      free: false,
      width: state2.pixels[0],
      height: state2.pixels[1],
      sent: [...state2.pixels],
      scale: state2.scale
    };
    state2.record = record3;
    contextLoading(1);
    const canvas = contextCanvas(state2, record3);
    const event = Object.freeze({ width: state2.box.width, height: state2.box.height, scale: state2.scale, timeStamp: Date.now(), canvas, signal: controller.signal });
    let result2;
    try {
      result2 = state2.onContext(event);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      failed(state2, record3, error);
      return;
    }
    Promise.resolve(result2).then((disposer) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return settled3(state2, record3, disposer)}, (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return failed(state2, record3, error)});
  }
  function unload(record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (record3.counted) return;
    record3.counted = true;
    contextLoading(-1);
  }
  function settled3(state2, record3, disposer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (record3.state !== "pending") return;
    unload(record3);
    record3.state = "settled";
    record3.disposer = typeof disposer === "function" ? disposer : null;
    if (record3.ended) {
      nextTask(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return dispose(state2, record3)});
      return;
    }
    resized(state2);
    trigger();
  }
  function failed(state2, record3, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (record3.state !== "pending") return;
    unload(record3);
    record3.state = "failed";
    if (record3.ended) {
      record3.free = true;
      trigger();
      return;
    }
    fail(`VIEW_CANVAS: onContext of ${state2.name} threw: ${messageOf3(error)}; the canvas stays empty until it remounts`);
  }
  function deliverResize(state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    state2.resizing = false;
    const { record: record3 } = state2;
    if (!state2.resize || !visible || state2.closed || record3?.state !== "settled" || record3.ended || empty2(state2.box)) return;
    state2.resize = false;
    record3.width = state2.pixels[0];
    record3.height = state2.pixels[1];
    record3.sent = [...state2.pixels];
    record3.scale = state2.scale;
    try {
      state2.onResize?.(Object.freeze({ width: state2.box.width, height: state2.box.height, scale: state2.scale, timeStamp: Date.now() }));
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      fail(`VIEW_CANVAS: onResize of ${state2.name} threw: ${messageOf3(error)}`);
    }
  }
  function dispose(state2, record3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { disposer } = record3;
    record3.disposer = null;
    record3.free = true;
    if (disposer) {
      try {
        disposer();
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        fail(`VIEW_CANVAS: the disposer of ${state2.name} threw: ${messageOf3(error)}; its context ended anyway`);
      }
    }
    trigger();
  }
  function end(state2, why) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { record: record3 } = state2;
    if (!record3 || record3.ended) return;
    record3.ended = true;
    nextTask(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      record3.controller.abort(new DOMExceptionClass(`the context of ${state2.name} ended: ${why}`, "AbortError"));
      if (record3.state === "settled") nextTask(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return dispose(state2, record3)});
      else if (record3.state === "failed") {
        record3.free = true;
        trigger();
      }
    });
    if (record3.state !== "pending") return;
    pageTimer(ABANDON_MS, "an onContext", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (record3.state !== "pending" || record3.free || state2.closed) return;
      record3.free = true;
      record3.abandoned = true;
      unload(record3);
      warn2(`VIEW_WEBGPU: onContext of ${state2.name} was still pending 10 s after its context ended, so the next one opened: pass event.signal to loaders and return when it aborts`);
      trigger();
    });
  }
  function close(cell, state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    live.delete(cell);
    state2.closed = true;
    state2.needs = false;
    state2.resize = false;
    end(state2, "the canvas closed");
  }
  function loseGpuCanvases(why = "the device was lost") {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let ended = 0;
    for (const state2 of live.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.needs) continue;
      ended++;
      end(state2, why);
      state2.needs = true;
      state2.resize = false;
    }
    trigger();
    return ended;
  }
  function endPendingGpuContexts(why) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let ended = 0;
    for (const state2 of live.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.needs || state2.record?.state !== "pending" || state2.record.ended) continue;
      ended++;
      end(state2, why);
      state2.needs = true;
      state2.resize = false;
    }
    trigger();
    return ended;
  }
  function gpuCanvasVisible(shown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    visible = shown2 === true;
    trigger();
  }
  function resetGpuCanvases() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const [cell, state2] of live) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      close(cell, state2);
      if (state2.record) unload(state2.record);
    }
    live = /* @__PURE__ */ new Map();
  }

  // src/runtime/canvas.js
  var OP = Object.freeze({
    SAVE: 0,
    RESTORE: 1,
    TRANSFORM: 2,
    SET_TRANSFORM: 3,
    ALPHA: 4,
    FILL_STYLE: 5,
    STROKE_STYLE: 6,
    LINE_WIDTH: 7,
    LINE_CAP: 8,
    LINE_JOIN: 9,
    LINE_DASH: 10,
    BEGIN_PATH: 11,
    MOVE: 12,
    LINE: 13,
    QUAD: 14,
    CUBIC: 15,
    ARC: 16,
    RECT: 17,
    ROUND_RECT: 18,
    CLOSE: 19,
    FILL: 20,
    STROKE: 21,
    CLIP: 22,
    FILL_RECT: 23,
    STROKE_RECT: 24,
    POINTS: 25,
    RECTS: 26,
    ELLIPSE: 27,
    ARC_TO: 28,
    MITER_LIMIT: 29,
    CLEAR_RECT: 30,
    GRADIENT: 31,
    FILL_GRADIENT: 32,
    STROKE_GRADIENT: 33,
    FONT: 34,
    TEXT_ALIGN: 35,
    TEXT_BASELINE: 36,
    DIRECTION: 37,
    FILL_TEXT: 38,
    STROKE_TEXT: 39,
    DRAW_IMAGE: 40,
    SMOOTHING: 41,
    FILL_RGBA: 42,
    STROKE_RGBA: 43,
    COMPOSITE: 44,
    PATH: 45,
    FILL_PATH: 46,
    STROKE_PATH: 47,
    CLIP_PATH: 48,
    LINES: 49,
    RESET: 50,
    TEXT_STYLE: 51,
    SHADOW_STYLE: 52,
    SHADOW_RGBA: 53,
    SHADOW: 54,
    FILTER: 55,
    PATTERN: 56,
    FILL_PATTERN: 57,
    STROKE_PATTERN: 58,
    PUT_IMAGE: 59
  });
  var SAVE_DEPTH = 64;
  var DASHES = 16;
  var GRADIENT_STOPS = 64;
  var LINE_WIDTH = 1e4;
  var RADIUS2 = 1e4;
  var SCALE = 1e4;
  var caps = ["butt", "round", "square"];
  var joins = ["miter", "round", "bevel"];
  var aligns = ["start", "end", "left", "right", "center"];
  var baselines = ["top", "hanging", "middle", "alphabetic", "ideographic", "bottom"];
  var directions2 = ["ltr", "rtl", "inherit"];
  var composites = [
    "source-over",
    "source-in",
    "source-out",
    "source-atop",
    "destination-over",
    "destination-in",
    "destination-out",
    "destination-atop",
    "lighter",
    "copy",
    "xor",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "plus-lighter"
  ];
  var unsupportedComposites = ["clear", "plus-darker"];
  var kernings = ["auto", "normal", "none"];
  var stretches = {
    "ultra-condensed": 50,
    "extra-condensed": 62.5,
    condensed: 75,
    "semi-condensed": 87.5,
    normal: 100,
    "semi-expanded": 112.5,
    expanded: 125,
    "extra-expanded": 150,
    "ultra-expanded": 200
  };
  var variantCaps = ["normal", "small-caps", "all-small-caps", "petite-caps", "all-petite-caps", "unicase", "titling-caps"];
  var renderings = ["auto", "optimizeSpeed", "optimizeLegibility", "geometricPrecision"];
  var qualities = ["low", "medium", "high"];
  var ABSOLUTE3 = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
  function spacing(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = typeof value === "string" && /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|pt|pc|in|cm|mm|q|em|rem)?\s*$/i.exec(value);
    if (!match) return null;
    const number3 = Number(match[1]), unit = match[2]?.toLowerCase() ?? (number3 === 0 ? "px" : null);
    if (!unit || !Number.isFinite(number3) || Math.abs(number3) > 1e4) return null;
    const px = ABSOLUTE3[unit];
    return Object.freeze({ value: px ? number3 * px : number3, unit: px ? 0 : unit === "em" ? 1 : 2, shown: `${number3}${unit}` });
  }
  var noSpacing = spacing("0px");
  var noFilter = Object.freeze({ shown: "none", steps: Object.freeze([]) });
  var FONT_SIZE = 1e4;
  var utf8 = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let n = 0;
    for (const ch of text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const c = ch.codePointAt(0);
      n += c < 128 ? 1 : c < 2048 ? 2 : c < 65536 ? 3 : 4;
    }
    return n;
  };
  var FONT_UNITS = { px: 0, em: 1, rem: 2, "%": 3 };
  function canvasFont(parsed) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { size, families } = parsed;
    if (!(size.value <= FONT_SIZE)) return { kind: "unsupported", message: `VIEW_FONT: a canvas font is at most ${FONT_SIZE}${size.unit}` };
    const names = families.filter((family2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !family2.generic}).map((family2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return family2.name});
    if (names.some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return name2.includes("\n")})) return { kind: "invalid", message: "VIEW_FONT: a family name has a line break" };
    const generic = genericWire[families.find((family2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return family2.generic})?.name] ?? "sans";
    return Object.freeze({
      size: size.value,
      unit: FONT_UNITS[size.unit],
      weight: resolveWeight(parsed.weight, 400),
      style: parsed.style === "italic" ? 1 : parsed.style === "oblique" ? 2 : 0,
      angle: parsed.obliqueAngle ?? 0,
      family: [...names, generic].join("\n"),
      relative: size.unit !== "px",
      shown: serializeFont(parsed, { lineHeight: false, parentWeight: 400 })
    });
  }
  var defaultFont = canvasFont(parseFont("10px sans-serif"));
  var show5 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      return (JSON.stringify(value) ?? typeof value).slice(0, 40);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return typeof value;
    }
  };
  var canvasError = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return thrown("Error", message)};
  var reported = /* @__PURE__ */ new Set();
  var REPORTED = 256;
  function ignored(what, value, refusal2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = `${what}\0${typeof value === "string" ? value : show5(value)}`;
    if (reported.has(key)) return;
    if (reported.size < REPORTED) reported.add(key);
    const why = refusal2.kind === "unsupported" ? "valid CSS, not supported" : "invalid";
    fail2(`VIEW_CANVAS: ${what} = ${show5(value)} was ignored (${why}); the previous value stays. ${refusal2.message}`);
  }
  function wirePaint(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "string") return { kind: "invalid", message: `VIEW_COLOR: a color is a string, not ${value === null ? "null" : typeof value}` };
    const parsed = parseColor(value);
    return wireColor(parsed) ?? parsed;
  }
  var packed = (hex) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return parseInt(hex.slice(1, 7), 16) * 256 + (hex.length === 9 ? parseInt(hex.slice(7), 16) : 255)};
  function shownPaint(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value !== "string" || !value.startsWith("#") || value.length === 7) return value;
    const [r, g, b, a] = value.slice(1).match(/../g).map((pair) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return parseInt(pair, 16)});
    let alpha = a / 255;
    for (const digits of [1, 2, 3]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (Math.round(Number(alpha.toFixed(digits)) * 255) === a) {
      alpha = Number(alpha.toFixed(digits));
      break;
    }}
    return `rgba(${r}, ${g}, ${b}, ${Number(alpha.toFixed(3))})`;
  }
  var gradients = /* @__PURE__ */ new WeakMap();
  var KINDS = { linear: 0, radial: 1, conic: 2 };
  function gradient(kind, geometry2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const name2 = `create${kind[0].toUpperCase()}${kind.slice(1)}Gradient`;
    if (geometry2.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v !== "number" || !Number.isFinite(v)})) throw thrown("TypeError", `${name2} takes finite numbers`);
    if (kind === "radial" && (geometry2[2] < 0 || geometry2[5] < 0)) throw thrown("IndexSizeError", `${name2} takes radii of 0 or more`);
    if (geometry2.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.abs(v) > COORD})) throw canvasError(`VIEW_CANVAS: a gradient's numbers are within \xB1${COORD}`);
    const data = { kind: KINDS[kind], geometry: geometry2, stops: [], version: 0 };
    const object = Object.freeze({
      addColorStop(offset, color) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof offset !== "number" || !Number.isFinite(offset)) throw thrown("TypeError", "addColorStop takes a finite offset");
        if (offset < 0 || offset > 1) throw thrown("IndexSizeError", "addColorStop takes an offset from 0 to 1");
        const wire = wirePaint(color);
        if (typeof wire !== "string") throw thrown("SyntaxError", `addColorStop: ${show5(color)} is not a color the canvas takes. ${wire.message}`);
        if (data.stops.length >= GRADIENT_STOPS) throw canvasError(`VIEW_CANVAS: a gradient takes at most ${GRADIENT_STOPS} color stops`);
        data.stops.push([offset, wire]);
        data.version++;
      }
    });
    gradients.set(object, data);
    return object;
  }
  var patterns = /* @__PURE__ */ new WeakMap();
  var REPETITIONS = { repeat: 0, "repeat-x": 1, "repeat-y": 2, "no-repeat": 3 };
  function pattern(src, repetition) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof src !== "string") throw thrown("TypeError", `VIEW_CANVAS: createPattern takes an image source string; got ${show5(src)}`);
    if (!src.length || utf8(src) > limits.sourceBytes || src.includes("\0")) throw canvasError("VIEW_CANVAS: createPattern takes a source of 1..8192 bytes");
    const repeat2 = repetition === null || repetition === "" ? 0 : REPETITIONS[repetition];
    if (repeat2 === void 0) throw thrown("SyntaxError", `createPattern: ${show5(repetition)} is not a repetition`);
    const data = { src, repeat: repeat2, matrix: IDENTITY, version: 0 };
    const object = Object.freeze({
      setTransform(matrix = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const next = matrixInit(matrix);
        if (!next.every(Number.isFinite)) return;
        data.matrix = next;
        data.version++;
      }
    });
    patterns.set(object, data);
    return object;
  }
  var PUT_SIDE = 4096;
  var ImageData = class {
    constructor(...args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let data, width, height;
      if (args[0] instanceof Uint8ClampedArray) {
        [data, width, height] = args;
        if (!data.length || data.length % 4) throw thrown("InvalidStateError", "ImageData takes a data length that is a nonzero multiple of 4");
        width = width >>> 0;
        if (!width || data.length / 4 % width) throw thrown("IndexSizeError", "ImageData takes a width that divides the pixels");
        const rows = data.length / 4 / width;
        if (height !== void 0 && height >>> 0 !== rows) throw thrown("IndexSizeError", "ImageData takes a height that matches the pixels");
        height = rows;
      } else {
        [width, height] = args.map((value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.trunc(Number(value))});
        if (!width || !height || !Number.isFinite(width) || !Number.isFinite(height)) throw thrown("IndexSizeError", "ImageData takes a nonzero width and height");
        width = Math.abs(width);
        height = Math.abs(height);
        if (width * height * 4 > limits.canvasPixelBytes) throw thrown("RangeError", `ImageData holds at most ${limits.canvasPixelBytes} bytes`);
        data = new Uint8ClampedArray(width * height * 4);
      }
      Object.defineProperties(this, {
        width: { value: width, enumerable: true },
        height: { value: height, enumerable: true },
        data: { value: data, enumerable: true },
        colorSpace: { value: "srgb", enumerable: true }
      });
      Object.freeze(this);
    }
  };
  var solid = Object.freeze([]);
  var initial = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
    fill: "currentColor",
    stroke: "currentColor",
    alpha: 1,
    width: 1,
    cap: 0,
    join: 0,
    miter: 10,
    dash: solid,
    dashOffset: 0,
    matrix: IDENTITY,
    font: defaultFont,
    align: 0,
    baseline: 3,
    direction: 2,
    rtl: 0,
    smooth: true,
    quality: 0,
    composite: 0,
    letterSpacing: noSpacing,
    wordSpacing: noSpacing,
    kerning: 0,
    stretch: "normal",
    caps: 0,
    rendering: 0,
    // What native starts from: smoothing on at low quality, and no letter or word spacing.
    smoothing: 1,
    textStyle: "0,0,0,0,0,100,0",
    shadowColor: "#00000000",
    shadowBlur: 0,
    shadowX: 0,
    shadowY: 0,
    filter: noFilter
  })};
  var textStyleOf = (state2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [
    state2.letterSpacing.value,
    state2.letterSpacing.unit,
    state2.wordSpacing.value,
    state2.wordSpacing.unit,
    state2.kerning,
    stretches[state2.stretch],
    state2.caps
  ]};
  var recordingCanvas = 0;
  var recordFor = (canvas, paintFn, arg) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const outer = recordingCanvas;
    recordingCanvas = canvas.id;
    try {
      return record(paintFn, arg);
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      recordingCanvas = outer;
    }
  };
  function measured(font, style2, rtl, text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const spec = [recordingCanvas, font.size, font.unit, font.weight, font.style, font.angle, ...style2, rtl, font.family].join("|");
    const raw = globalThis.__lingxiaCanvasMeasure?.(spec, text);
    if (typeof raw === "string") return JSON.parse(raw);
    const size = font.unit === 0 ? font.size : font.unit === 3 ? font.size / 100 * 14 : font.size * (font.unit === 2 ? 16 : 14);
    const width = 0.6 * size * [...text].length;
    return [width, 0, width, 0.7 * size, 0, 0.8 * size, 0.2 * size, size];
  }
  function metrics(raw, state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const [width, x0, x1, top, bottom, ascent, descent, size] = raw;
    const rtl = state2.direction === 1;
    const left = state2.align === 2 || state2.align === 0 && !rtl || state2.align === 1 && rtl ? 0 : state2.align === 4 ? -width / 2 : -width;
    const drop = [ascent, ascent * 0.8, (ascent - descent) / 2, 0, -descent, -descent][state2.baseline];
    const em = ascent + descent > 0 ? size / (ascent + descent) : 0;
    return Object.freeze({
      width,
      actualBoundingBoxLeft: -(left + x0),
      actualBoundingBoxRight: left + x1,
      actualBoundingBoxAscent: top - drop,
      actualBoundingBoxDescent: bottom + drop,
      fontBoundingBoxAscent: ascent - drop,
      fontBoundingBoxDescent: descent + drop,
      emHeightAscent: ascent * em - drop,
      emHeightDescent: descent * em + drop,
      hangingBaseline: ascent * 0.8 - drop,
      alphabeticBaseline: 0 - drop,
      ideographicBaseline: -descent - drop
    });
  }
  var LIMIT = Symbol("canvas limit");
  var over2 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.assign(Error(message), { [LIMIT]: true })};
  function record(paintFn, ...args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let ops = new Float64Array(256), length4 = 0;
    const styles = [], styleIndex = /* @__PURE__ */ new Map();
    const texts = [], textIndex = /* @__PURE__ */ new Map();
    let textBytes = 0;
    const textOf2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let index = textIndex.get(value);
      if (index === void 0) {
        textBytes += utf8(value);
        if (textBytes > limits.canvasTextBytes) throw over2(`VIEW_CANVAS: a drawing writes at most ${limits.canvasTextBytes} bytes of text`);
        textIndex.set(value, index = texts.length);
        texts.push(value);
      }
      return index;
    };
    const pixels3 = [];
    let pixelBytes = 0;
    const defined = /* @__PURE__ */ new Map();
    let definitions = 0;
    let commands = 0, marks = 0, styleBytes = 0, depth = 0, relative = false;
    let state2 = initial(), sent3 = initial();
    const stack = [];
    let pathFrom = { at: 0, matrix: IDENTITY, stack: [] };
    const paths = /* @__PURE__ */ new Map();
    let pathCount = 0;
    const command = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (++commands > limits.canvasOps) throw over2(`VIEW_CANVAS: a drawing records at most ${limits.canvasOps} commands`);
    };
    const pushAll = (values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const end3 = length4 + values.length;
      if (end3 > limits.canvasValues) throw over2(`VIEW_CANVAS: a drawing records at most ${limits.canvasValues} numbers`);
      if (end3 > ops.length) {
        const grown = new Float64Array(Math.min(limits.canvasValues, Math.max(end3, ops.length * 2)));
        grown.set(ops.subarray(0, length4));
        ops = grown;
      }
      for (let i = 0; i < values.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;ops[length4++] = values[i];}
    };
    const push2 = (...values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return pushAll(values)};
    const style2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      let index = styleIndex.get(value);
      if (index === void 0) {
        styleBytes += value.length;
        if (styleBytes > limits.canvasStyleBytes) throw over2(`VIEW_CANVAS: a drawing names at most ${limits.canvasStyleBytes} bytes of colors`);
        styleIndex.set(value, index = styles.length);
        styles.push(value);
      }
      return index;
    };
    const version = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (gradients.get(value) ?? patterns.get(value))?.version};
    const patternsSent = /* @__PURE__ */ new Map();
    let patternCount = 0;
    const definePattern = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = patterns.get(value), known = patternsSent.get(value);
      if (known?.version === data.version) return known.index;
      command();
      push2(OP.PATTERN, textOf2(data.src), data.repeat, ...data.matrix);
      const index = patternCount++;
      patternsSent.set(value, { index, version: data.version });
      return index;
    };
    const define2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = gradients.get(value), known = defined.get(value);
      if (known?.version === data.version) return known.index;
      const stops = data.stops.map(([offset, color], at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [offset, at, color]}).sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a[0] - b[0] || a[1] - b[1]});
      const values = [OP.GRADIENT, data.kind, ...data.geometry, stops.length];
      for (const [offset, , color] of stops) {if(__lx_load(__lx_abort,0))throw __lx_abort;values.push(offset, ...color.startsWith("#") ? [1, packed(color)] : [0, style2(color)]);}
      command();
      pushAll(values);
      const index = definitions++;
      defined.set(value, { index, version: data.version });
      return index;
    };
    const ink = (value, colorOp, gradientOp, rgbaOp, patternOp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const [code, arg] = gradients.has(value) ? [gradientOp, define2(value)] : patterns.has(value) ? [patternOp, definePattern(value)] : value.startsWith("#") ? [rgbaOp, packed(value)] : [colorOp, style2(value)];
      command();
      push2(code, arg);
    };
    const syncEffects = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.alpha !== sent3.alpha) {
        command();
        push2(OP.ALPHA, sent3.alpha = state2.alpha);
      }
      if (state2.composite !== sent3.composite) {
        command();
        push2(OP.COMPOSITE, sent3.composite = state2.composite);
      }
      if (state2.shadowColor !== sent3.shadowColor) {
        ink(state2.shadowColor, OP.SHADOW_STYLE, -1, OP.SHADOW_RGBA, -1);
        sent3.shadowColor = state2.shadowColor;
      }
      if (state2.shadowBlur !== sent3.shadowBlur || state2.shadowX !== sent3.shadowX || state2.shadowY !== sent3.shadowY) {
        command();
        push2(OP.SHADOW, sent3.shadowBlur = state2.shadowBlur, sent3.shadowX = state2.shadowX, sent3.shadowY = state2.shadowY);
      }
      if (state2.filter !== sent3.filter) {
        const values = [OP.FILTER, state2.filter.steps.length];
        for (const [kind, ...args2] of state2.filter.steps) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          values.push(kind);
          for (const arg of args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (typeof arg === "number") values.push(arg);
            else values.push(...arg.startsWith("#") ? [1, packed(arg)] : [0, style2(arg)]);
          }
        }
        command();
        pushAll(values);
        sent3.filter = state2.filter;
      }
    };
    const definePath = (path2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = pathData(path2), known = paths.get(path2);
      if (known?.version === data.version) return known.index;
      command();
      push2(OP.PATH, data.ops.length);
      pushAll(data.ops);
      const index = pathCount++;
      paths.set(path2, { index, version: data.version });
      return index;
    };
    const syncText = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (state2.font !== sent3.font) {
        const { size, unit, weight, style: slant, angle: angle2, family: family2 } = state2.font;
        command();
        push2(OP.FONT, size, unit, weight, slant, angle2, textOf2(family2));
        sent3.font = state2.font;
        relative || (relative = state2.font.relative);
      }
      const style3 = textStyleOf(state2);
      if (style3.join() !== sent3.textStyle) {
        command();
        push2(OP.TEXT_STYLE, ...style3);
        sent3.textStyle = style3.join();
        relative || (relative = style3[1] !== 0 || style3[3] !== 0);
      }
      if (state2.align !== sent3.align) {
        command();
        push2(OP.TEXT_ALIGN, sent3.align = state2.align);
      }
      if (state2.baseline !== sent3.baseline) {
        command();
        push2(OP.TEXT_BASELINE, sent3.baseline = state2.baseline);
      }
      const rtl = state2.direction === 1 ? 1 : 0;
      if (rtl !== sent3.rtl) {
        command();
        push2(OP.DIRECTION, sent3.rtl = rtl);
      }
    };
    const text = (code, value, x, y, maxWidth) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!all2(maxWidth === void 0 ? [x, y] : [x, y, maxWidth])) return;
      if (maxWidth !== void 0 && maxWidth <= 0) return;
      const shown2 = String(value).replace(/[\t\n\f\r]/g, " ");
      if (!shown2.length) return;
      sync(code === OP.STROKE_TEXT);
      syncText();
      command();
      push2(code, textOf2(shown2), x, y, ...maxWidth === void 0 ? [0] : [1, maxWidth]);
    };
    const sync = (stroking) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      syncEffects();
      if (!stroking) {
        if (state2.fill !== sent3.fill || version(state2.fill) !== sent3.fillVersion) {
          ink(state2.fill, OP.FILL_STYLE, OP.FILL_GRADIENT, OP.FILL_RGBA, OP.FILL_PATTERN);
          sent3.fill = state2.fill;
          sent3.fillVersion = version(state2.fill);
        }
        return;
      }
      if (state2.stroke !== sent3.stroke || version(state2.stroke) !== sent3.strokeVersion) {
        ink(state2.stroke, OP.STROKE_STYLE, OP.STROKE_GRADIENT, OP.STROKE_RGBA, OP.STROKE_PATTERN);
        sent3.stroke = state2.stroke;
        sent3.strokeVersion = version(state2.stroke);
      }
      if (state2.width !== sent3.width) {
        command();
        push2(OP.LINE_WIDTH, sent3.width = state2.width);
      }
      if (state2.cap !== sent3.cap) {
        command();
        push2(OP.LINE_CAP, sent3.cap = state2.cap);
      }
      if (state2.join !== sent3.join) {
        command();
        push2(OP.LINE_JOIN, sent3.join = state2.join);
      }
      if (state2.miter !== sent3.miter) {
        command();
        push2(OP.MITER_LIMIT, sent3.miter = state2.miter);
      }
      if (state2.dash !== sent3.dash || state2.dashOffset !== sent3.dashOffset) {
        command();
        push2(OP.LINE_DASH, state2.dashOffset, state2.dash.length);
        pushAll(state2.dash);
        sent3.dash = state2.dash;
        sent3.dashOffset = state2.dashOffset;
      }
    };
    const all2 = (values) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (let i = 0; i < values.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!finite2(values[i])) return false;}
      return true;
    };
    const op = (code, ...args2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (all2(args2)) {
        command();
        push2(code, ...args2);
      }
    };
    const path = pathMethods((code, ...args2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      command();
      push2(code, ...args2);
    });
    const ruleOf = (rule, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (rule !== "nonzero" && rule !== "evenodd") throw thrown("TypeError", `${what} takes "nonzero" or "evenodd"`);
      return rule === "evenodd" ? 1 : 0;
    };
    const hitPath = (path2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return path2 ? flatten2(pathData(path2).ops, 0, pathData(path2).ops.length, state2.matrix) : flatten2(ops, pathFrom.at, length4, pathFrom.matrix, pathFrom.stack)};
    const hitArgs = (args2, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const path2 = args2[0] instanceof Path2D ? args2[0] : null;
      if (args2[0] !== void 0 && typeof args2[0] === "object" && args2[0] !== null && !path2) throw thrown("TypeError", `${what} takes a Path2D`);
      const [x, y, rule = "nonzero"] = path2 ? args2.slice(1) : args2;
      return { path: path2, x, y, rule };
    };
    const transform = (code, matrix) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!all2(matrix)) return;
      const next = code === OP.SET_TRANSFORM ? matrix : times2(state2.matrix, matrix);
      if (next.slice(0, 4).some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.abs(v) > SCALE}) || Math.abs(next[4]) > COORD || Math.abs(next[5]) > COORD)
        throw canvasError(`VIEW_CANVAS: a transform scales past ${SCALE} or moves past ${COORD}`);
      command();
      push2(code, ...matrix);
      state2.matrix = next;
    };
    const marksOf = (values, stride, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (values === null || typeof values !== "object" || typeof values.length !== "number" || values.length % stride)
        throw canvasError(`VIEW_CANVAS: ${what} takes a flat list of numbers, ${stride} per mark`);
      const out = [];
      for (let i = 0; i < values.length; i += stride) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        let ok = true;
        for (let j = 0; j < stride; j++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!finite2(values[i + j])) ok = false;}
        if (!ok) continue;
        for (let j = 0; j < stride; j++) {if(__lx_load(__lx_abort,0))throw __lx_abort;out.push(values[i + j]);}
      }
      marks += out.length / stride;
      if (marks > limits.canvasMarks) throw over2(`VIEW_CANVAS: a drawing adds at most ${limits.canvasMarks} marks`);
      return out;
    };
    const setPaint = (key, what, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (gradients.has(value) || patterns.has(value)) {
        state2[key] = value;
        return;
      }
      const wire = wirePaint(value);
      if (typeof wire === "string") state2[key] = wire;
      else ignored(what, value, wire);
    };
    const ctx = Object.freeze({
      get fillStyle() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return shownPaint(state2.fill);
      },
      set fillStyle(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        setPaint("fill", "fillStyle", value);
      },
      createLinearGradient(x0, y0, x1, y1) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return gradient("linear", [x0, y0, x1, y1]);
      },
      createRadialGradient(x0, y0, r0, x1, y1, r1) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return gradient("radial", [x0, y0, r0, x1, y1, r1]);
      },
      createConicGradient(startAngle, x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return gradient("conic", [startAngle, x, y]);
      },
      // The image draws once loaded; until then a fill with the pattern draws nothing.
      createPattern(src, repetition) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return pattern(src, repetition);
      },
      get shadowColor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return shownPaint(state2.shadowColor);
      },
      set shadowColor(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const wire = gradients.has(value) || patterns.has(value) ? { kind: "invalid", message: "VIEW_CANVAS: a shadow takes a color" } : wirePaint(value);
        if (typeof wire === "string") state2.shadowColor = wire;
        else ignored("shadowColor", value, wire);
      },
      get shadowBlur() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.shadowBlur;
      },
      set shadowBlur(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(value) && value >= 0) state2.shadowBlur = value;
      },
      get shadowOffsetX() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.shadowX;
      },
      set shadowOffsetX(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(value)) state2.shadowX = value;
      },
      get shadowOffsetY() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.shadowY;
      },
      set shadowOffsetY(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(value)) state2.shadowY = value;
      },
      get filter() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.filter.shown;
      },
      set filter(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const parsed = parseFilter(value);
        if (parsed.kind) ignored("filter", value, parsed);
        else state2.filter = Object.freeze(parsed);
      },
      createImageData(...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (args2[0] instanceof ImageData) return new ImageData(args2[0].width, args2[0].height);
        if (args2.length < 2) throw thrown("TypeError", "createImageData takes a width and height, or an ImageData");
        return new ImageData(args2[0], args2[1]);
      },
      // Pixels land at canvas points, one per pixel, ignoring the transform, alpha, compositing, shadow, filter and clip.
      putImageData(image2, dx, dy, ...dirty) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!(image2 instanceof ImageData)) throw thrown("TypeError", "putImageData takes an ImageData");
        if (dirty.length !== 0 && dirty.length !== 4) throw thrown("TypeError", "putImageData takes 3 or 7 arguments");
        if (!all2([dx, dy, ...dirty])) return;
        let [x, y, w, h2] = dirty.length ? dirty.map(Math.trunc) : [0, 0, image2.width, image2.height];
        if (w < 0) {
          x += w;
          w = -w;
        }
        if (h2 < 0) {
          y += h2;
          h2 = -h2;
        }
        if (x < 0) {
          w += x;
          x = 0;
        }
        if (y < 0) {
          h2 += y;
          y = 0;
        }
        w = Math.min(w, image2.width - x);
        h2 = Math.min(h2, image2.height - y);
        if (w <= 0 || h2 <= 0) return;
        if (w > PUT_SIDE || h2 > PUT_SIDE) throw over2(`VIEW_CANVAS: putImageData puts at most ${PUT_SIDE} pixels a side`);
        pixelBytes += w * h2 * 4;
        if (pixelBytes > limits.canvasPixelBytes) throw over2(`VIEW_CANVAS: a drawing puts at most ${limits.canvasPixelBytes} bytes of pixels`);
        const crop = new Uint8ClampedArray(w * h2 * 4);
        for (let row = 0; row < h2; row++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const from = ((y + row) * image2.width + x) * 4;
          crop.set(image2.data.subarray(from, from + w * 4), row * w * 4);
        }
        command();
        push2(OP.PUT_IMAGE, pixels3.length, Math.trunc(dx) + x, Math.trunc(dy) + y, w, h2);
        pixels3.push(crop);
      },
      get strokeStyle() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return shownPaint(state2.stroke);
      },
      set strokeStyle(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        setPaint("stroke", "strokeStyle", value);
      },
      get globalAlpha() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.alpha;
      },
      set globalAlpha(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof value === "number" && value >= 0 && value <= 1) state2.alpha = value;
      },
      get lineWidth() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.width;
      },
      set lineWidth(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof value === "number" && value > 0 && value <= LINE_WIDTH) state2.width = value;
      },
      get lineCap() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return caps[state2.cap];
      },
      set lineCap(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = caps.indexOf(value);
        if (at >= 0) state2.cap = at;
      },
      get lineJoin() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return joins[state2.join];
      },
      set lineJoin(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = joins.indexOf(value);
        if (at >= 0) state2.join = at;
      },
      get font() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.font.shown;
      },
      set font(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const parsed = parseFont(value);
        const font = parsed.kind === "font" ? canvasFont(parsed) : parsed;
        if (font.kind) {
          ignored("font", value, font);
          return;
        }
        state2.font = font;
        state2.stretch = Object.keys(stretches).find((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return stretches[key] === parsed.stretch}) ?? "normal";
        state2.caps = parsed.variantCaps === "small-caps" ? 1 : 0;
      },
      get textAlign() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return aligns[state2.align];
      },
      set textAlign(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = aligns.indexOf(value);
        if (at >= 0) state2.align = at;
      },
      get textBaseline() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return baselines[state2.baseline];
      },
      set textBaseline(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = baselines.indexOf(value);
        if (at >= 0) state2.baseline = at;
      },
      get direction() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return directions2[state2.direction];
      },
      set direction(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = directions2.indexOf(value);
        if (at >= 0) state2.direction = at;
      },
      get imageSmoothingEnabled() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.smooth;
      },
      set imageSmoothingEnabled(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        state2.smooth = Boolean(value);
      },
      get imageSmoothingQuality() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return qualities[state2.quality];
      },
      set imageSmoothingQuality(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = qualities.indexOf(value);
        if (at >= 0) state2.quality = at;
      },
      get globalCompositeOperation() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return composites[state2.composite];
      },
      set globalCompositeOperation(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = composites.indexOf(value);
        if (at >= 0) state2.composite = at;
        else ignored("globalCompositeOperation", value, unsupportedComposites.includes(value) ? { kind: "unsupported", message: `VIEW_CANVAS: '${value}' is a compositing keyword the canvas does not draw` } : { kind: "invalid", message: `VIEW_CANVAS: ${show5(value)} is not a compositing operation` });
      },
      get letterSpacing() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.letterSpacing.shown;
      },
      set letterSpacing(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const parsed = spacing(value);
        if (parsed) state2.letterSpacing = parsed;
      },
      get wordSpacing() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.wordSpacing.shown;
      },
      set wordSpacing(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const parsed = spacing(value);
        if (parsed) state2.wordSpacing = parsed;
      },
      get fontKerning() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return kernings[state2.kerning];
      },
      set fontKerning(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = kernings.indexOf(value);
        if (at >= 0) state2.kerning = at;
      },
      get fontStretch() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.stretch;
      },
      set fontStretch(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (Object.hasOwn(stretches, value)) state2.stretch = value;
      },
      get fontVariantCaps() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return variantCaps[state2.caps];
      },
      set fontVariantCaps(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = variantCaps.indexOf(value);
        if (at >= 0) state2.caps = at;
      },
      get textRendering() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return renderings[state2.rendering];
      },
      set textRendering(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = renderings.indexOf(value);
        if (at >= 0) state2.rendering = at;
      },
      measureText(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const text2 = String(value).replace(/[\t\n\f\r]/g, " ");
        return metrics(measured(state2.font, textStyleOf(state2), state2.direction === 1 ? 1 : 0, text2), state2);
      },
      isPointInPath(...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const { path: path2, x, y, rule } = hitArgs(args2, "isPointInPath");
        const evenodd = ruleOf(rule, "isPointInPath");
        if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
        return pointInPath(hitPath(path2), x, y, evenodd === 1);
      },
      isPointInStroke(...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const { path: path2, x, y } = hitArgs(args2, "isPointInStroke");
        if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
        const { width, cap, join: join2, miter, dash, dashOffset } = state2;
        return pointInStroke(hitPath(path2), x, y, { width, cap, join: join2, miter, dash, dashOffset }, state2.matrix);
      },
      // A LingXia extension: one polyline of `[x, y, …]` in one command, stroked as it stands.
      lines(xy) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const values = marksOf(xy, 2, "lines");
        if (values.length < 4) return;
        sync(true);
        command();
        push2(OP.LINES, values.length / 2);
        pushAll(values);
      },
      reset() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        while (depth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          depth--;
          command();
          push2(OP.RESTORE);
        }
        stack.length = 0;
        command();
        push2(OP.RESET);
        state2 = initial();
        sent3 = initial();
        pathFrom = { at: length4, matrix: IDENTITY, stack: [] };
      },
      // The source is an image path or URL, as `<image src>` takes; it draws once loaded.
      drawImage(src, ...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (args2.length !== 2 && args2.length !== 4 && args2.length !== 8)
          throw thrown("TypeError", `drawImage takes 3, 5 or 9 arguments; got ${args2.length + 1}`);
        if (typeof src !== "string") throw thrown("TypeError", `VIEW_CANVAS: drawImage takes an image source string; got ${show5(src)}`);
        if (!src.length || utf8(src) > limits.sourceBytes || src.includes("\0")) throw canvasError("VIEW_CANVAS: drawImage takes a source of 1..8192 bytes");
        if (!all2(args2)) return;
        syncEffects();
        const smoothing = state2.smooth ? 1 + state2.quality : 0;
        if (smoothing !== sent3.smoothing) {
          command();
          push2(OP.SMOOTHING, sent3.smoothing = smoothing);
        }
        command();
        push2(OP.DRAW_IMAGE, textOf2(src), args2.length === 2 ? 0 : args2.length === 4 ? 1 : 2, ...args2);
      },
      fillText(value, x, y, maxWidth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        text(OP.FILL_TEXT, value, x, y, maxWidth);
      },
      strokeText(value, x, y, maxWidth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        text(OP.STROKE_TEXT, value, x, y, maxWidth);
      },
      get miterLimit() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.miter;
      },
      set miterLimit(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(value) && value > 0) state2.miter = value;
      },
      get lineDashOffset() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return state2.dashOffset;
      },
      set lineDashOffset(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(value)) state2.dashOffset = value;
      },
      getLineDash() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return [...state2.dash];
      },
      setLineDash(segments) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!Array.isArray(segments)) throw thrown("TypeError", "setLineDash takes an array of lengths");
        if (segments.length > DASHES) throw canvasError(`VIEW_CANVAS: setLineDash takes up to ${DASHES} lengths`);
        if (segments.some((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof v !== "number" || !Number.isFinite(v) || v < 0 || v > COORD})) return;
        const dash = segments.length % 2 ? [...segments, ...segments] : [...segments];
        if (dash.length > DASHES) throw canvasError(`VIEW_CANVAS: setLineDash takes up to ${DASHES} lengths`);
        state2.dash = dash.every((v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v === 0}) ? solid : dash;
      },
      save() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (depth >= SAVE_DEPTH) throw canvasError(`VIEW_CANVAS: save nests at most ${SAVE_DEPTH} deep`);
        depth++;
        stack.push([state2, sent3]);
        state2 = { ...state2 };
        sent3 = { ...sent3 };
        command();
        push2(OP.SAVE);
      },
      restore() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!depth) return;
        depth--;
        [state2, sent3] = stack.pop();
        command();
        push2(OP.RESTORE);
      },
      translate(x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        transform(OP.TRANSFORM, [1, 0, 0, 1, x, y]);
      },
      scale(x, y) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        transform(OP.TRANSFORM, [x, 0, 0, y, 0, 0]);
      },
      rotate(angle2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (finite2(angle2)) transform(OP.TRANSFORM, [Math.cos(angle2), Math.sin(angle2), -Math.sin(angle2), Math.cos(angle2), 0, 0]);
      },
      transform(a, b, c, d, e, f) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        transform(OP.TRANSFORM, [a, b, c, d, e, f]);
      },
      setTransform(a = {}, b, c, d, e, f) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof a !== "object" || a === null) {
          transform(OP.SET_TRANSFORM, [a, b, c, d, e, f]);
          return;
        }
        transform(OP.SET_TRANSFORM, matrixInit(a));
      },
      getTransform() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const [a, b, c, d, e, f] = state2.matrix;
        return Object.freeze({ a, b, c, d, e, f, m11: a, m12: b, m21: c, m22: d, m41: e, m42: f, is2D: true, isIdentity: a === 1 && b === 0 && c === 0 && d === 1 && e === 0 && f === 0 });
      },
      resetTransform() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        transform(OP.SET_TRANSFORM, [...IDENTITY]);
      },
      beginPath() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        command();
        push2(OP.BEGIN_PATH);
        pathFrom = { at: length4, matrix: state2.matrix, stack: stack.map(([saved2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return saved2.matrix}) };
      },
      ...path,
      fill(...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const shape = args2[0] instanceof Path2D ? args2.shift() : null;
        const rule = ruleOf(args2[0] ?? "nonzero", "fill");
        sync(false);
        if (shape) {
          const index = definePath(shape);
          command();
          push2(OP.FILL_PATH, index, rule);
        } else {
          command();
          push2(OP.FILL, rule);
        }
      },
      stroke(shape) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (shape !== void 0 && !(shape instanceof Path2D)) throw thrown("TypeError", "stroke takes a Path2D");
        sync(true);
        if (shape) {
          const index = definePath(shape);
          command();
          push2(OP.STROKE_PATH, index);
        } else {
          command();
          push2(OP.STROKE);
        }
      },
      clip(...args2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const shape = args2[0] instanceof Path2D ? args2.shift() : null;
        const rule = ruleOf(args2[0] ?? "nonzero", "clip");
        if (shape) {
          const index = definePath(shape);
          command();
          push2(OP.CLIP_PATH, index, rule);
        } else {
          command();
          push2(OP.CLIP, rule);
        }
      },
      fillRect(x, y, w, h2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (all2([x, y, w, h2])) {
          sync(false);
          op(OP.FILL_RECT, x, y, w, h2);
        }
      },
      strokeRect(x, y, w, h2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (all2([x, y, w, h2])) {
          sync(true);
          op(OP.STROKE_RECT, x, y, w, h2);
        }
      },
      // Neither alpha nor color applies: it erases to transparent, within the transform and clips.
      clearRect(x, y, w, h2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        op(OP.CLEAR_RECT, x, y, w, h2);
      },
      points(xy, radius) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof radius !== "number" || !Number.isFinite(radius) || radius <= 0 || radius > RADIUS2)
          throw canvasError(`VIEW_CANVAS: points takes a radius above 0, up to ${RADIUS2}`);
        const values = marksOf(xy, 2, "points");
        if (!values.length) return;
        sync(false);
        command();
        push2(OP.POINTS, radius, values.length / 2);
        pushAll(values);
      },
      rects(xywh) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const values = marksOf(xywh, 4, "rects");
        if (!values.length) return;
        sync(false);
        command();
        push2(OP.RECTS, values.length / 4);
        pushAll(values);
      }
    });
    paintFn(ctx, ...args);
    while (depth) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      depth--;
      command();
      push2(OP.RESTORE);
    }
    return Object.freeze({ ops: ops.slice(0, length4), styles: Object.freeze(styles), texts: Object.freeze(texts), pixels: Object.freeze(pixels3), commands, marks, textBytes, relative });
  }
  var sameDrawing = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (a === b) return true;
    if (!a || !b || a.ops.length !== b.ops.length || a.styles.length !== b.styles.length || a.texts.length !== b.texts.length) return false;
    if (a.pixels.length || b.pixels.length) return false;
    for (let i = 0; i < a.styles.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (a.styles[i] !== b.styles[i]) return false;}
    for (let i = 0; i < a.texts.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (a.texts[i] !== b.texts[i]) return false;}
    for (let i = 0; i < a.ops.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (a.ops[i] !== b.ops[i]) return false;}
    return true;
  };
  var nextCanvas = 1;
  var queue2 = [];
  var queuedWork = 0;
  var workOf = (entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry[2].length + entry[5].reduce((sum, bytes) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sum + bytes.length / 64}, 0)};
  var QUEUED = 8;
  function enqueue(id, append, drawing) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!append) {
      queue2 = queue2.filter((entry2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry2[0] !== id});
      queuedWork = queue2.reduce((sum, entry2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sum + workOf(entry2)}, 0);
    }
    const entry = [id, append ? 1 : 0, drawing.ops, drawing.styles, drawing.texts, drawing.pixels];
    if (queuedWork + workOf(entry) > limits.canvasWork * QUEUED)
      throw over2(`VIEW_CANVAS: more than ${QUEUED} frames of canvas drawing are waiting`);
    queue2.push(entry);
    queuedWork += workOf(entry);
    globalThis.__lingxiaCanvasQueued?.();
  }
  function takeCanvas() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let work = 0, count = 0;
    while (count < queue2.length && (count === 0 || work + workOf(queue2[count]) <= limits.canvasWork)) {if(__lx_load(__lx_abort,0))throw __lx_abort;work += workOf(queue2[count++]);}
    const taken = queue2.slice(0, count);
    queue2 = queue2.slice(count);
    queuedWork = queue2.reduce((sum, entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sum + workOf(entry)}, 0);
    if (queue2.length) globalThis.__lingxiaCanvasQueued?.();
    const ready = held2.filter(([id]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !queue2.some((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry[0] === id})});
    if (ready.length) {
      held2 = held2.filter((picture) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !ready.includes(picture)});
      for (const [, send] of ready) {if(__lx_load(__lx_abort,0))throw __lx_abort;send();}
    }
    return taken;
  }
  var canvasOf = (cell, name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return cell.canvas ?? (cell.canvas = { id: nextCanvas++, name: name2, size: null, shown: null, clock: null, waiting: [], warned: false })};
  var named4 = (canvas) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return canvas.name === void 0 || /^[#~]/.test(canvas.name.split("/").pop()) ? "a canvas" : `canvas ${JSON.stringify(canvas.name)}`};
  function replace(canvas, drawing, force = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!force && !drawing.relative && sameDrawing(drawing, canvas.shown)) return;
    enqueue(canvas.id, false, drawing);
    canvas.shown = drawing;
  }
  function add(canvas, drawing) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!drawing.ops.length) return;
    enqueue(canvas.id, true, drawing);
    canvas.shown = null;
  }
  function withinLimits(canvas, what, run) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      run();
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!error?.[LIMIT]) throw error;
      const key = `limit\0${canvas.id}\0${what}\0${error.message}`;
      if (reported.has(key)) return;
      if (reported.size < REPORTED) reported.add(key);
      fail2(`VIEW_CANVAS: ${what} of ${named4(canvas)} was not shown, the previous picture stays: ${error.message}`);
    }
  }
  var paintNow = (canvas, paintFn, force = false, what = "paint") => {if(__lx_load(__lx_abort,0))throw __lx_abort;return withinLimits(canvas, what, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return replace(canvas, recordFor(canvas, paintFn, canvas.size), force)})};
  var appendNow = (canvas, paintFn) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return withinLimits(canvas, "append", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return add(canvas, recordFor(canvas, paintFn, canvas.size))})};
  var committed = /* @__PURE__ */ new Map();
  var sentAnimating = "";
  var animated = (entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof entry?.paintFrame === "function" && !entry.failed};
  var framing = (entry, canvas) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return animated(entry) && canvas.clock !== null};
  function publishAnimating() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const ids2 = [];
    for (const [cell, entry] of committed) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (animated(entry)) ids2.push(cell.canvas.id);}
    const sent3 = ids2.join(",");
    if (sent3 === sentAnimating) return;
    sentAnimating = sent3;
    globalThis.__lingxiaCanvasAnimating?.(sent3);
  }
  var fail2 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaCanvasFailed?.(message.slice(0, 2048))};
  var messageOf4 = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error instanceof Error ? error.message : String(error)};
  function canvasCell(props, identity2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (props.ref === void 0) return cellOf(local2(identity2, null, "canvas-element")).cell;
    const cell = canvasSource(props.ref);
    if (!cell) throw Error("VIEW_CANVAS: ref takes the handle useCanvas() returns");
    return cell;
  }
  function resolveCanvas(props, identity2, gpu2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { paint: paint2, paintFrame, frameRate } = props;
    if (paint2 !== void 0 && typeof paint2 !== "function") throw Error("VIEW_CANVAS: paint takes a function (ctx, size) => void");
    if (paintFrame !== void 0 && typeof paintFrame !== "function") throw Error("VIEW_CANVAS: paintFrame takes a function (ctx, frame) => void");
    if (frameRate !== void 0 && !(typeof frameRate === "number" && frameRate > 0 && frameRate <= 1e3))
      throw Error("VIEW_CANVAS: frameRate takes frames a second, above 0");
    const cell = canvasCell(props, identity2);
    const canvas = canvasOf(cell, props.ref === void 0 ? void 0 : cell.canvas?.name);
    const { candidate } = render;
    const held3 = committed.get(cell);
    const entry = { paint: paint2, paintFrame, rate: frameRate ?? 0, failed: paintFrame !== void 0 && held3?.paintFrame === paintFrame && held3.failed, gpu: gpu2 };
    for (const set of [candidate.canvases, ...render.frames.map((frame) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return frame.canvases})]) {if(__lx_load(__lx_abort,0))throw __lx_abort;set.set(cell, entry);}
    if (paint2) {
      noteEnv("textScale");
      if (canvas.size && !framing(entry, canvas)) paintNow(canvas, paint2);
    }
    return canvas.id;
  }
  function commitCanvases(canvases, mounted) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const next = /* @__PURE__ */ new Map();
    for (const [cell, entry] of canvases ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (mounted.has(cell)) next.set(cell, entry);}
    for (const [cell] of committed) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!animated(next.get(cell))) cell.canvas.clock = null;}
    committed = next;
    commitGpuCanvases(next);
    publishAnimating();
  }
  function canvasLayout(cell, width, height, scale) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (cell?.canvasKind === "webgpu") return gpuCanvasLayout(cell, width, height, scale);
    const canvas = cell?.canvas;
    if (!canvas || !Number.isFinite(width) || !Number.isFinite(height)) return;
    if (canvas.size?.width === width && canvas.size?.height === height) return;
    canvas.size = Object.freeze({ width, height });
    const entry = committed.get(cell) ?? render.candidate?.canvases?.get(cell);
    if (entry?.paint && !framing(entry, canvas)) paintNow(canvas, entry.paint);
    const waiting3 = canvas.waiting;
    canvas.waiting = [];
    for (const [append, paintFn] of waiting3)
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (append) appendNow(canvas, paintFn);
      else paintNow(canvas, paintFn, false, "draw");}
  }
  var SLACK_MS = 2;
  var DELTA_MS = 100;
  var earliest = (due2, at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return due2 < 0 ? at : Math.min(due2, at)};
  function canvasFrame(time2, ids2, firstOnly = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let due2 = -1, stopped = false;
    if (render.active || typeof time2 !== "number" || !Number.isFinite(time2) || !Array.isArray(ids2) || !ids2.length) return due2;
    const shown2 = new Set(ids2);
    for (const [cell, entry] of committed) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const canvas = cell.canvas;
      if (!animated(entry) || !shown2.has(canvas.id)) continue;
      if (!canvas.size) {
        due2 = earliest(due2, 0);
        continue;
      }
      const { clock: clock5 } = canvas;
      if (clock5 && firstOnly) continue;
      const period = entry.rate ? 1e3 / entry.rate : 0;
      if (clock5 && period && time2 < clock5.at + period - SLACK_MS) {
        due2 = earliest(due2, clock5.at + period - SLACK_MS);
        continue;
      }
      const delta = clock5 ? Math.min(Math.max(time2 - clock5.at, 0), DELTA_MS) : 0;
      const frame = Object.freeze({ width: canvas.size.width, height: canvas.size.height, timeMs: (clock5?.time ?? 0) + delta, deltaMs: delta });
      try {
        replace(canvas, recordFor(canvas, entry.paintFrame, frame));
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (error?.[LIMIT]) {
          withinLimits(canvas, "paintFrame", () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            throw error;
          });
          if (!firstOnly) due2 = earliest(due2, 0);
          continue;
        }
        entry.failed = stopped = true;
        fail2(`VIEW_CANVAS: paintFrame of ${named4(canvas)} threw and stopped until a render passes a new one: ${messageOf4(error)}`);
        if (entry.paint) {
          try {
            paintNow(canvas, entry.paint);
          } catch (cause) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            fail2(`VIEW_CANVAS: paint of ${named4(canvas)} threw: ${messageOf4(cause)}`);
          }
        }
        continue;
      }
      canvas.clock = { time: frame.timeMs, at: time2 };
      if (!firstOnly) due2 = earliest(due2, period ? time2 + period - SLACK_MS : 0);
    }
    if (stopped) publishAnimating();
    return due2;
  }
  function canvasRepaint(ids2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (render.active) return;
    const wanted = Array.isArray(ids2) ? new Set(ids2) : null;
    for (const [cell, entry] of committed) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const canvas = cell.canvas;
      if (wanted && !wanted.has(canvas.id)) continue;
      if (!entry.paint || !canvas.size || framing(entry, canvas)) continue;
      try {
        paintNow(canvas, entry.paint, true);
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        fail2(`VIEW_CANVAS: paint of ${named4(canvas)} threw: ${messageOf4(error)}`);
      }
    }
  }
  function resetCanvas() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    queue2 = [];
    queuedWork = 0;
    held2 = [];
    committed = /* @__PURE__ */ new Map();
    reported = /* @__PURE__ */ new Set();
    publishAnimating();
    resetGpuCanvases();
    for (const [, pending3] of pictures) {if(__lx_load(__lx_abort,0))throw __lx_abort;pending3.reject(Object.assign(Error("VIEW_CANVAS: the page was reset before the picture was ready"), { code: "VIEW_CANVAS" }));}
    pictures.clear();
  }
  var pictures = /* @__PURE__ */ new Map();
  var held2 = [];
  var nextPicture = 1;
  var PICTURE_TYPES = { png: 0, jpeg: 1 };
  function canvasPicture(token2, path, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const pending3 = pictures.get(token2);
    if (!pending3) return;
    pictures.delete(token2);
    if (typeof path === "string") pending3.resolve(path);
    else pending3.reject(Object.assign(Error(String(error ?? "VIEW_CANVAS: the picture failed")), { code: "VIEW_CANVAS" }));
  }
  function toImage(canvas, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (options3 === null || typeof options3 !== "object") throw thrown("TypeError", "toImage takes { scale?, type?, quality? }");
    const { scale, type: type2 = "png", quality = 0.92 } = options3;
    if (scale !== void 0 && !(typeof scale === "number" && scale > 0 && scale <= 4)) throw thrown("RangeError", "toImage takes a scale above 0, up to 4");
    if (!Object.hasOwn(PICTURE_TYPES, type2)) throw thrown("TypeError", `toImage takes type 'png' or 'jpeg'; got ${show5(type2)}`);
    if (!(typeof quality === "number" && quality >= 0 && quality <= 1)) throw thrown("RangeError", "toImage takes a quality from 0 to 1");
    const ask = globalThis.__lingxiaCanvasToImage;
    if (typeof ask !== "function") return Promise.reject(Object.assign(Error("VIEW_CANVAS: toImage needs the native renderer"), { code: "VIEW_CANVAS" }));
    const token2 = nextPicture++;
    const promise = new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return pictures.set(token2, { resolve, reject })});
    const send = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (ask(token2, canvas.id, scale ?? 0, PICTURE_TYPES[type2], quality) === false)
        canvasPicture(token2, null, "VIEW_CANVAS: toImage: the page is hidden");
    };
    if (queue2.some((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry[0] === canvas.id})) held2.push([canvas.id, send]);
    else send();
    return promise;
  }
  function useCanvas() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_CANVAS: useCanvas takes no arguments");
    const key = hookKey("useCanvas");
    const binding = local2(key, null, "canvas");
    const { cell } = cellOf(binding);
    if (cell.handle) return cell.handle;
    const canvas = canvasOf(cell, key);
    cell.elementName = siteName(key);
    const reach2 = (what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (render.active) throw Error(`VIEW_CANVAS: ${what} runs in a handler; in render, pass the picture as the <canvas> paint prop`);
      if (committed.has(cell) || render.candidate?.canvases?.has(cell)) return true;
      if (!canvas.warned) {
        canvas.warned = true;
        globalThis.__lingxiaWarn?.(`VIEW_CANVAS: ${what} on ${named4(canvas)} did nothing: its <canvas> is not on the page`);
      }
      return false;
    };
    const handle2 = cell.handle = Object.freeze(Object.defineProperties({
      draw(paintFn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof paintFn !== "function") throw Error("VIEW_CANVAS: draw takes a function (ctx, size) => void");
        if (!reach2("draw")) return;
        if (!canvas.size) {
          canvas.waiting = [[false, paintFn]];
          return;
        }
        paintNow(canvas, paintFn, false, "draw");
      },
      append(paintFn) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof paintFn !== "function") throw Error("VIEW_CANVAS: append takes a function (ctx, size) => void");
        if (!reach2("append")) return;
        if (!canvas.size) {
          canvas.waiting.push([true, paintFn]);
          return;
        }
        appendNow(canvas, paintFn);
      },
      // The picture as an image file, once every image it draws has loaded.
      toImage(options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (render.active) throw Error("VIEW_CANVAS: toImage runs in a handler, not in render");
        return toImage(canvas, options3);
      }
    }, elementMembers(cell, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return named4(canvas)})));
    registerHandle(handle2, cell, "canvas");
    return handle2;
  }

  // src/runtime/fullscreen.js
  function shownInDialog(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    ((_a2 = render.candidate).fullscreenDrawn ?? (_a2.fullscreenDrawn = /* @__PURE__ */ new Set())).add(name2);
  }
  function fullscreenDrawn() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const name2 = fullscreenPlayer();
    return name2 !== null && render.candidate.fullscreenDrawn?.has(name2) === true;
  }
  function resolveBare(resolve) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const kept2 = render.candidate.fullscreenDrawn;
    render.candidate.fullscreenDrawn = new Set(kept2);
    try {
      return resolve();
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.candidate.fullscreenDrawn = kept2;
    }
  }
  function BareFullscreen({ name: name2 }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const player2 = usePlayer(name2);
    return h(
      "dialog",
      {
        open: true,
        closedBy: "closerequest",
        onOpenChange: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return player2.exitFullscreen()},
        "aria-label": "Full screen video",
        "data-testid": "lx-fullscreen-video",
        style: {
          width: "100%",
          height: "100%",
          maxWidth: "100%",
          maxHeight: "100%",
          marginTop: 0,
          marginBottom: 0,
          marginLeft: 0,
          marginRight: 0,
          paddingTop: 0,
          paddingBottom: 0,
          paddingLeft: 0,
          paddingRight: 0,
          borderRadius: 0,
          backgroundColor: "#000000"
        }
      },
      h("video", { player: player2, style: { width: "100%", flexGrow: 1, objectFit: "contain" } })
    );
  }
  function fullscreenFallback() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const name2 = fullscreenPlayer();
    return name2 === null || fullscreenDrawn() ? null : h(BareFullscreen, { name: name2, key: `lx-fullscreen:${name2}` });
  }

  // src/generated/words.js
  var source2 = "en";
  var words2 = {
    "ar": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0625\u0644\u063A\u0627\u0621"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0645\u0633\u062D"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u062A\u0645"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0644\u0645 \u062A\u0646\u062C\u062D \u0627\u0644\u0639\u0645\u0644\u064A\u0629. \u062D\u0627\u0648\u0644 \u0645\u0631\u0629 \u0623\u062E\u0631\u0649."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0644\u0642\u062F \u0628\u0644\u063A\u062A \u0627\u0644\u062D\u062F \u0627\u0644\u0645\u0633\u0645\u0648\u062D. \u062D\u0627\u0648\u0644 \u0645\u0631\u0629 \u0623\u062E\u0631\u0649 \u0644\u0627\u062D\u0642\u064B\u0627."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u062A\u0639\u0630\u0651\u0631 \u0627\u0644\u0627\u062A\u0635\u0627\u0644. \u062A\u062D\u0642\u0642 \u0645\u0646 \u0627\u062A\u0635\u0627\u0644\u0643 \u0648\u062D\u0627\u0648\u0644 \u0645\u0631\u0629 \u0623\u062E\u0631\u0649."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0644\u0645 \u064A\u0639\u062F \u0647\u0630\u0627 \u0645\u062A\u0627\u062D\u064B\u0627."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u064A\u0644\u0632\u0645 \u0627\u0644\u062D\u0635\u0648\u0644 \u0639\u0644\u0649 \u0625\u0630\u0646\u0643. \u064A\u0645\u0643\u0646\u0643 \u0645\u0646\u062D\u0647 \u0645\u0646 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u064A\u0633\u062A\u063A\u0631\u0642 \u0630\u0644\u0643 \u0648\u0642\u062A\u064B\u0627 \u0637\u0648\u064A\u0644\u0627\u064B. \u062D\u0627\u0648\u0644 \u0645\u0631\u0629 \u0623\u062E\u0631\u0649."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u063A\u064A\u0631 \u0645\u062A\u0627\u062D \u0639\u0644\u0649 \u0647\u0630\u0627 \u0627\u0644\u062C\u0647\u0627\u0632."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u0633\u0627\u0639\u0629"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u062F\u0642\u064A\u0642\u0629"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u0634\u0647\u0631 \u0627\u0644\u062A\u0627\u0644\u064A"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u0622\u0646"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u062E\u064A\u0627\u0631\u0627\u062A"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0635/\u0645"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u0634\u0647\u0631 \u0627\u0644\u0633\u0627\u0628\u0642"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u062B\u0627\u0646\u064A\u0629"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0627\u0644\u064A\u0648\u0645"}
    },
    "de": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Abbrechen"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "L\xF6schen"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Fertig"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Das hat nicht geklappt. Versuche es noch einmal."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Du hast ein Limit erreicht. Versuche es sp\xE4ter noch einmal."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Keine Verbindung. Pr\xFCfe deine Verbindung und versuche es noch einmal."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Das ist nicht mehr verf\xFCgbar."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Daf\xFCr ist deine Erlaubnis n\xF6tig. Du kannst sie in den Einstellungen erteilen."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Das dauert zu lange. Versuche es noch einmal."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Auf diesem Ger\xE4t nicht verf\xFCgbar."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Stunde"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Minute"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "N\xE4chster Monat"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Jetzt"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Optionen"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "AM/PM"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Vorheriger Monat"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Sekunde"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Heute"}
    },
    "en": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Cancel"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Clear"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Done"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "That didn't work. Try again."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "You've reached a limit. Try again later."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Can't connect. Check your connection and try again."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "This is no longer available."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "This needs your permission. You can allow it in Settings."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "This is taking too long. Try again."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "This isn't available on this device."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Hour"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Minute"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Next month"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Now"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Options"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "AM/PM"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Previous month"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Second"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Today"}
    },
    "es": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Cancelar"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Borrar"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Listo"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "No ha funcionado. Int\xE9ntalo de nuevo."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Has alcanzado un l\xEDmite. Int\xE9ntalo m\xE1s tarde."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "No se puede conectar. Comprueba tu conexi\xF3n e int\xE9ntalo de nuevo."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Ya no est\xE1 disponible."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Se necesita tu permiso. Puedes concederlo en Ajustes."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Est\xE1 tardando demasiado. Int\xE9ntalo de nuevo."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "No est\xE1 disponible en este dispositivo."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Hora"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Minuto"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Mes siguiente"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Ahora"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Opciones"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "a. m./p. m."},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Mes anterior"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Segundo"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Hoy"}
    },
    "fr": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Annuler"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Effacer"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "OK"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Cela n'a pas fonctionn\xE9. R\xE9essayez."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Vous avez atteint une limite. R\xE9essayez plus tard."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Connexion impossible. V\xE9rifiez votre connexion et r\xE9essayez."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Ce contenu n'est plus disponible."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Votre autorisation est n\xE9cessaire. Vous pouvez l'accorder dans les R\xE9glages."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Cela prend trop de temps. R\xE9essayez."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Non disponible sur cet appareil."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Heure"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Minute"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Mois suivant"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Maintenant"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Options"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "AM/PM"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Mois pr\xE9c\xE9dent"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Seconde"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Aujourd\u2019hui"}
    },
    "ja": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u30AD\u30E3\u30F3\u30BB\u30EB"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u30AF\u30EA\u30A2"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5B8C\u4E86"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u3046\u307E\u304F\u3044\u304D\u307E\u305B\u3093\u3067\u3057\u305F\u3002\u3082\u3046\u4E00\u5EA6\u304A\u8A66\u3057\u304F\u3060\u3055\u3044\u3002"},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4E0A\u9650\u306B\u9054\u3057\u307E\u3057\u305F\u3002\u3057\u3070\u3089\u304F\u3057\u3066\u304B\u3089\u304A\u8A66\u3057\u304F\u3060\u3055\u3044\u3002"},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u63A5\u7D9A\u3067\u304D\u307E\u305B\u3093\u3002\u30CD\u30C3\u30C8\u30EF\u30FC\u30AF\u3092\u78BA\u8A8D\u3057\u3066\u3001\u3082\u3046\u4E00\u5EA6\u304A\u8A66\u3057\u304F\u3060\u3055\u3044\u3002"},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u3053\u306E\u30B3\u30F3\u30C6\u30F3\u30C4\u306F\u5229\u7528\u3067\u304D\u306A\u304F\u306A\u308A\u307E\u3057\u305F\u3002"},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u8A31\u53EF\u304C\u5FC5\u8981\u3067\u3059\u3002\u300C\u8A2D\u5B9A\u300D\u3067\u8A31\u53EF\u3067\u304D\u307E\u3059\u3002"},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6642\u9593\u304C\u304B\u304B\u308A\u3059\u304E\u3066\u3044\u307E\u3059\u3002\u3082\u3046\u4E00\u5EA6\u304A\u8A66\u3057\u304F\u3060\u3055\u3044\u3002"},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u3053\u306E\u30C7\u30D0\u30A4\u30B9\u3067\u306F\u3054\u5229\u7528\u3044\u305F\u3060\u3051\u307E\u305B\u3093\u3002"},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6642"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5206"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6B21\u306E\u6708"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u73FE\u5728"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u30AA\u30D7\u30B7\u30E7\u30F3"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5348\u524D/\u5348\u5F8C"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u524D\u306E\u6708"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u79D2"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4ECA\u65E5"}
    },
    "ko": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uCDE8\uC18C"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC9C0\uC6B0\uAE30"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC644\uB8CC"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC791\uC5C5\uC744 \uC644\uB8CC\uD558\uC9C0 \uBABB\uD588\uC2B5\uB2C8\uB2E4. \uB2E4\uC2DC \uC2DC\uB3C4\uD558\uC138\uC694."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uD55C\uB3C4\uC5D0 \uB3C4\uB2EC\uD588\uC2B5\uB2C8\uB2E4. \uB098\uC911\uC5D0 \uB2E4\uC2DC \uC2DC\uB3C4\uD558\uC138\uC694."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC5F0\uACB0\uD560 \uC218 \uC5C6\uC2B5\uB2C8\uB2E4. \uB124\uD2B8\uC6CC\uD06C\uB97C \uD655\uC778\uD55C \uD6C4 \uB2E4\uC2DC \uC2DC\uB3C4\uD558\uC138\uC694."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uB354 \uC774\uC0C1 \uC0AC\uC6A9\uD560 \uC218 \uC5C6\uC2B5\uB2C8\uB2E4."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uAD8C\uD55C\uC774 \uD544\uC694\uD569\uB2C8\uB2E4. \uC124\uC815\uC5D0\uC11C \uD5C8\uC6A9\uD560 \uC218 \uC788\uC2B5\uB2C8\uB2E4."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC2DC\uAC04\uC774 \uB108\uBB34 \uC624\uB798 \uAC78\uB9BD\uB2C8\uB2E4. \uB2E4\uC2DC \uC2DC\uB3C4\uD558\uC138\uC694."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC774 \uAE30\uAE30\uC5D0\uC11C\uB294 \uC0AC\uC6A9\uD560 \uC218 \uC5C6\uC2B5\uB2C8\uB2E4."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC2DC"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uBD84"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uB2E4\uC74C \uB2EC"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC9C0\uAE08"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC635\uC158"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC624\uC804/\uC624\uD6C4"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC774\uC804 \uB2EC"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uCD08"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\uC624\uB298"}
    },
    "pt": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Cancelar"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Limpar"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "OK"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "N\xE3o funcionou. Tente novamente."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Voc\xEA atingiu um limite. Tente novamente mais tarde."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "N\xE3o foi poss\xEDvel conectar. Verifique sua conex\xE3o e tente novamente."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Isto n\xE3o est\xE1 mais dispon\xEDvel."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\xC9 necess\xE1ria sua permiss\xE3o. Voc\xEA pode conced\xEA-la em Ajustes."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Est\xE1 demorando demais. Tente novamente."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "N\xE3o dispon\xEDvel neste dispositivo."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Hora"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Minuto"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Pr\xF3ximo m\xEAs"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Agora"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Op\xE7\xF5es"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "AM/PM"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "M\xEAs anterior"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Segundo"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "Hoje"}
    },
    "ru": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041E\u0442\u043C\u0435\u043D\u0430"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041E\u0447\u0438\u0441\u0442\u0438\u0442\u044C"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0413\u043E\u0442\u043E\u0432\u043E"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041D\u0435 \u043F\u043E\u043B\u0443\u0447\u0438\u043B\u043E\u0441\u044C. \u041F\u043E\u043F\u0440\u043E\u0431\u0443\u0439\u0442\u0435 \u0435\u0449\u0451 \u0440\u0430\u0437."},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0414\u043E\u0441\u0442\u0438\u0433\u043D\u0443\u0442 \u043B\u0438\u043C\u0438\u0442. \u041F\u043E\u043F\u0440\u043E\u0431\u0443\u0439\u0442\u0435 \u043F\u043E\u0437\u0436\u0435."},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041D\u0435\u0442 \u043F\u043E\u0434\u043A\u043B\u044E\u0447\u0435\u043D\u0438\u044F. \u041F\u0440\u043E\u0432\u0435\u0440\u044C\u0442\u0435 \u0441\u043E\u0435\u0434\u0438\u043D\u0435\u043D\u0438\u0435 \u0438 \u043F\u043E\u043F\u0440\u043E\u0431\u0443\u0439\u0442\u0435 \u0435\u0449\u0451 \u0440\u0430\u0437."},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u042D\u0442\u043E \u0431\u043E\u043B\u044C\u0448\u0435 \u043D\u0435\u0434\u043E\u0441\u0442\u0443\u043F\u043D\u043E."},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0422\u0440\u0435\u0431\u0443\u0435\u0442\u0441\u044F \u0432\u0430\u0448\u0435 \u0440\u0430\u0437\u0440\u0435\u0448\u0435\u043D\u0438\u0435. \u0415\u0433\u043E \u043C\u043E\u0436\u043D\u043E \u0434\u0430\u0442\u044C \u0432 \u043D\u0430\u0441\u0442\u0440\u043E\u0439\u043A\u0430\u0445."},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u042D\u0442\u043E \u0437\u0430\u043D\u0438\u043C\u0430\u0435\u0442 \u0441\u043B\u0438\u0448\u043A\u043E\u043C \u043C\u043D\u043E\u0433\u043E \u0432\u0440\u0435\u043C\u0435\u043D\u0438. \u041F\u043E\u043F\u0440\u043E\u0431\u0443\u0439\u0442\u0435 \u0435\u0449\u0451 \u0440\u0430\u0437."},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041D\u0435\u0434\u043E\u0441\u0442\u0443\u043F\u043D\u043E \u043D\u0430 \u044D\u0442\u043E\u043C \u0443\u0441\u0442\u0440\u043E\u0439\u0441\u0442\u0432\u0435."},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0427\u0430\u0441"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041C\u0438\u043D\u0443\u0442\u0430"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0421\u043B\u0435\u0434\u0443\u044E\u0449\u0438\u0439 \u043C\u0435\u0441\u044F\u0446"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0421\u0435\u0439\u0447\u0430\u0441"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041F\u0430\u0440\u0430\u043C\u0435\u0442\u0440\u044B"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "AM/PM"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u041F\u0440\u0435\u0434\u044B\u0434\u0443\u0449\u0438\u0439 \u043C\u0435\u0441\u044F\u0446"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0421\u0435\u043A\u0443\u043D\u0434\u0430"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u0421\u0435\u0433\u043E\u0434\u043D\u044F"}
    },
    "zh": {
      "@view.cancel": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u53D6\u6D88"},
      "@view.clear": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6E05\u9664"},
      "@view.done": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5B8C\u6210"},
      "@view.error.failed": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u64CD\u4F5C\u6CA1\u6709\u6210\u529F\uFF0C\u8BF7\u91CD\u8BD5\u3002"},
      "@view.error.limit": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5DF2\u8FBE\u5230\u4F7F\u7528\u4E0A\u9650\uFF0C\u8BF7\u7A0D\u540E\u518D\u8BD5\u3002"},
      "@view.error.network": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u65E0\u6CD5\u8FDE\u63A5\uFF0C\u8BF7\u68C0\u67E5\u7F51\u7EDC\u540E\u91CD\u8BD5\u3002"},
      "@view.error.notFound": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5185\u5BB9\u5DF2\u4E0D\u5B58\u5728\u3002"},
      "@view.error.permission": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u9700\u8981\u4F60\u7684\u6388\u6743\uFF0C\u53EF\u4EE5\u5728\u201C\u8BBE\u7F6E\u201D\u4E2D\u5F00\u542F\u3002"},
      "@view.error.timeout": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u7B49\u5F85\u65F6\u95F4\u8FC7\u957F\uFF0C\u8BF7\u91CD\u8BD5\u3002"},
      "@view.error.unsupported": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6B64\u8BBE\u5907\u4E0D\u652F\u6301\u8BE5\u529F\u80FD\u3002"},
      "@view.hour": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u65F6"},
      "@view.minute": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u5206"},
      "@view.nextMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4E0B\u4E2A\u6708"},
      "@view.now": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u6B64\u523B"},
      "@view.options": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u9009\u9879"},
      "@view.period": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4E0A\u5348/\u4E0B\u5348"},
      "@view.previousMonth": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4E0A\u4E2A\u6708"},
      "@view.second": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u79D2"},
      "@view.today": (a, f) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return "\u4ECA\u5929"}
    }
  };

  // src/runtime/i18n.js
  var catalogues = null;
  var resolvedCatalogues = /* @__PURE__ */ new Map();
  var strictMissing = true;
  var warnedMissing = /* @__PURE__ */ new Set();
  function configureI18n(strict) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    strictMissing = strict !== false;
  }
  function registerCatalogues(compiled) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    catalogues = compiled;
    formatters.clear();
    resolvedCatalogues.clear();
    warnedMissing.clear();
    warnedTagged.clear();
  }
  function registerLanguageCatalogue(tag, messages, formatter3, source3, declared2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    catalogues ?? (catalogues = { source: source3, declared: declared2, languages: {}, formatter: formatter3 });
    catalogues.languages[tag] = messages;
    formatters.clear();
    resolvedCatalogues.clear();
  }
  function effectiveScript(tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const parts2 = String(tag ?? "").toLowerCase().split(/[-_]/);
    const lang = parts2[0];
    let script = null;
    let region = null;
    for (let i = 1; i < parts2.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const p = parts2[i];
      if (!script && !region && p.length === 4 && /^[a-z]{4}$/.test(p)) script = p;
      else if (!region && (/^[a-z]{2}$/.test(p) || /^\d{3}$/.test(p))) region = p;
    }
    if (script) return script;
    if (lang === "zh") {
      if (region === "tw" || region === "hk" || region === "mo") return "hant";
      if (region === "cn" || region === "sg" || region === "my") return "hans";
    }
    return null;
  }
  function narrowTag(language, tags2, source3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const lower = String(language ?? "").toLowerCase();
    const exact = tags2.find((tag) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return tag.toLowerCase() === lower});
    if (exact) return exact;
    const primary = lower.split(/[-_]/)[0];
    const wantScript = effectiveScript(lower);
    let best = null;
    let bestScore = -1;
    for (const tag of tags2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const candLower = tag.toLowerCase();
      if (candLower.split(/[-_]/)[0] !== primary) continue;
      const candScript = effectiveScript(candLower);
      if (wantScript && candScript && wantScript !== candScript) continue;
      const score = wantScript && candScript && wantScript === candScript ? 2 : 1;
      if (score > bestScore) {
        bestScore = score;
        best = tag;
      }
    }
    return best ?? source3;
  }
  var PSEUDO_MAP = {
    a: "\xE1",
    b: "\u0180",
    c: "\xE7",
    d: "\xF0",
    e: "\xE9",
    f: "\u0192",
    g: "\u011D",
    h: "\u0125",
    i: "\xED",
    j: "\u0135",
    k: "\u0137",
    l: "\u013C",
    m: "\u0271",
    n: "\xF1",
    o: "\xF3",
    p: "\xFE",
    q: "\u01EB",
    r: "\u0155",
    s: "\u0161",
    t: "\u0163",
    u: "\xFA",
    v: "\u1E7D",
    w: "\u0175",
    x: "\u1E8B",
    y: "\xFD",
    z: "\u017E",
    A: "\xC1",
    B: "\u0181",
    C: "\xC7",
    D: "\xD0",
    E: "\xC9",
    F: "\u0191",
    G: "\u011C",
    H: "\u0124",
    I: "\xCD",
    J: "\u0134",
    K: "\u0136",
    L: "\u013B",
    M: "\u2C6E",
    N: "\xD1",
    O: "\xD3",
    P: "\xDE",
    Q: "\u01EA",
    R: "\u0154",
    S: "\u0160",
    T: "\u0162",
    U: "\xDA",
    V: "\u1E7C",
    W: "\u0174",
    X: "\u1E8A",
    Y: "\xDD",
    Z: "\u017D"
  };
  function pseudoText(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const s = String(text);
    let out = "";
    for (let i = 0; i < s.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;out += PSEUDO_MAP[s[i]] ?? s[i];}
    const length4 = [...s].length;
    return `[${out}${"~".repeat(Math.ceil(length4 / 5) * 2)}]`;
  }
  function isPseudoEnXA(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return String(language ?? "").toLowerCase() === "en-xa";
  }
  function catalogueFor(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = String(language ?? "");
    let found = resolvedCatalogues.get(key);
    if (found) return found;
    const tags2 = catalogues.declared ?? Object.keys(catalogues.languages);
    const tag = narrowTag(key, tags2, catalogues.source);
    found = { tag, messages: catalogues.languages[tag] };
    resolvedCatalogues.set(key, found);
    return found;
  }
  function lookup2(call2, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!catalogues) throw Error(`VIEW_I18N: ${call2}('${key}') but the lxapp has no i18n/ catalogues`);
    const view2 = render.active ? render.view : page.committed?.view;
    if (!view2) throw Error(`VIEW_SCOPE: ${call2}('${key}') before the page's first frame; call it in render or an event handler`);
    if (render.active) {
      noteEnv("language");
      noteEnv("timeZone");
    }
    const env = envOf(view2);
    const { tag, messages } = catalogueFor(env?.language);
    const message = messages?.[key] ?? catalogues.languages[catalogues.source]?.[key];
    if (message) return { message, f: formatter(tag, env?.timeZone) };
    if (strictMissing) throw Error(`VIEW_I18N: no message '${key}'`);
    if (!warnedMissing.has(key)) {
      warnedMissing.add(key);
      console.warn(`VIEW_I18N: missing message '${key}'`);
    }
    return null;
  }
  var warnedTagged = /* @__PURE__ */ new Set();
  function t(key, args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const found = lookup2("t", key);
    if (!found) return `[${key}]`;
    const { message, f } = found;
    return join(message(args ?? {}, {
      ...f,
      tag: (fn, contents) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (strictMissing) throw Error(`VIEW_I18N: t('${key}') has tags; use t.rich or t.plain`);
        if (!warnedTagged.has(key)) {
          warnedTagged.add(key);
          console.warn(`VIEW_I18N: t('${key}') has tags; use t.rich or t.plain`);
        }
        return contents;
      }
    }));
  }
  t.plain = function plain3(key, args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const found = lookup2("t.plain", key);
    if (!found) return `[${key}]`;
    const { message, f } = found;
    return join(message(args ?? {}, { ...f, tag: (fn, contents) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return contents} }));
  };
  t.rich = function rich(key, args) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const found = lookup2("t.rich", key);
    if (!found) return `[${key}]`;
    const { message, f } = found;
    const seen = /* @__PURE__ */ Object.create(null);
    return message(args ?? {}, {
      ...f,
      tag: (fn, contents, name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof fn !== "function") {
          if (strictMissing) throw Error(`VIEW_I18N: t.rich('${key}') needs a function for <${name2}>`);
          return contents;
        }
        const node = fn(contents);
        const type2 = elementType(node);
        if (strictMissing && type2 !== "span" && type2 !== "link")
          throw Error(`VIEW_I18N: t.rich('${key}') <${name2}> returns ${type2 === void 0 ? "no element" : `<${typeof type2 === "string" ? type2 : type2.name || "component"}>`}; return a <span> or <link>`);
        seen[name2] = (seen[name2] ?? 0) + 1;
        const text = textOf(contents);
        const isolated = f.i(text)[0] !== text;
        return h(Fragment, { key: `${name2}#${seen[name2]}` }, ...isolated ? ["\u2068", node, "\u2069"] : [node]);
      }
    });
  };
  var textOf = (contents) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof contents === "string" ? contents : Array.isArray(contents) ? contents.map((part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof part === "string" || typeof part === "number" ? part : ""}).join("") : ""};
  var join = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.isArray(text) ? text.join("") : String(text)};
  function lxappText(key, language, args, timeZone) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!catalogues) return void 0;
    const { tag, messages } = catalogueFor(language);
    const message = messages?.[key];
    return message ? join(message(args ?? {}, formatter(tag, timeZone))) : void 0;
  }
  var zone = (timeZone) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return timeZone || "UTC"};
  var formatters = /* @__PURE__ */ new Map();
  function formatter(tag, timeZone) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const key = `${tag}\0${zone(timeZone)}`;
    let f = formatters.get(key);
    if (!f) formatters.set(key, f = catalogues.formatter(tag, zone(timeZone)));
    return f;
  }

  // src/runtime/words.js
  function word(key, language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = lxappText(key, language);
    if (own2 !== void 0) return own2;
    const tag = narrowTag(language, Object.keys(words2), source2);
    const text = (words2[tag][key] ?? words2[source2][key])({}, null);
    return isPseudoEnXA(language) ? pseudoText(text) : text;
  }

  // src/runtime/calendar.js
  var localeCache = /* @__PURE__ */ new Map();
  var dateFormatCache = /* @__PURE__ */ new Map();
  var periodCache = /* @__PURE__ */ new Map();
  var dateSizeCache = /* @__PURE__ */ new Map();
  function normalizeLocale(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const tag = String(language ?? "").trim().replace(/_/g, "-");
    if (!tag) return "en-US";
    try {
      return Intl.getCanonicalLocales(tag)[0] || "en-US";
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "en-US";
    }
  }
  function localeTable(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const locale = normalizeLocale(language);
    let table = localeCache.get(locale);
    if (table) return table;
    const titleFmt = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric", timeZone: "UTC" });
    const fullFmt = new Intl.DateTimeFormat(locale, { weekday: "long", year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });
    const shortDayFmt = new Intl.DateTimeFormat(locale, { weekday: "short", timeZone: "UTC" });
    const longDayFmt = new Intl.DateTimeFormat(locale, { weekday: "long", timeZone: "UTC" });
    const months = Array.from({ length: 12 }, (_, m) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return titleFmt.formatToParts(new Date(Date.UTC(2026, m, 15))).find((p) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return p.type === "month"})?.value ?? ""});
    const days = Array.from({ length: 7 }, (_, d) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return shortDayFmt.format(new Date(Date.UTC(2026, 2, 1 + d)))});
    const longDays = Array.from({ length: 7 }, (_, d) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return longDayFmt.format(new Date(Date.UTC(2026, 2, 1 + d)))});
    const { am, pm, periodFirst, periodGap } = periods(locale);
    table = {
      months,
      days,
      longDays,
      am,
      pm,
      periodFirst,
      periodGap,
      title: (month, year) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const idx = months.indexOf(month);
        return idx >= 0 ? titleFmt.format(new Date(Date.UTC(year, idx, 15))) : `${month} ${year}`;
      },
      full: (day, month, year, weekdayName) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const idx = months.indexOf(month);
        return idx >= 0 ? fullFmt.format(new Date(Date.UTC(year, idx, day))) : `${weekdayName}, ${month} ${day}, ${year}`;
      }
    };
    localeCache.set(locale, table);
    return table;
  }
  function periods(locale) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let found = periodCache.get(locale);
    if (found) return found;
    const fmt = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit", hour12: true, timeZone: "UTC" });
    const partsAt = (hour) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return fmt.formatToParts(new Date(Date.UTC(2026, 0, 1, hour)))};
    const period = (hour) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return partsAt(hour).find((p) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return p.type === "dayPeriod"})?.value};
    const parts2 = partsAt(9);
    const at = parts2.findIndex((p) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return p.type === "dayPeriod"});
    const periodFirst = at >= 0 && at < parts2.findIndex((p) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return p.type === "hour"});
    const beside = parts2[periodFirst ? at + 1 : at - 1];
    const periodGap = at < 0 || beside?.type === "literal" && /\s/.test(beside.value) ? " " : "";
    found = { am: period(9) || "AM", pm: period(21) || "PM", periodFirst, periodGap };
    periodCache.set(locale, found);
    return found;
  }
  function clockText({ hour, minute, second }, words3, hourCycle) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const rest = `:${pad(minute)}${second === void 0 ? "" : `:${pad(second)}`}`;
    if (hourCycle !== "h12") return `${pad(hour)}${rest}`;
    const clock5 = `${hour % 12 || 12}${rest}`;
    const period = hour < 12 ? words3.am : words3.pm;
    return words3.periodFirst ? `${period}${words3.periodGap}${clock5}` : `${clock5}${words3.periodGap}${period}`;
  }
  function fieldText(kind, value, { seconds, language, hourCycle }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (kind === "date") {
      const format = dateFormat(language);
      const date = parseDate(value);
      const locale = normalizeLocale(language);
      let sizeText3 = dateSizeCache.get(locale);
      if (sizeText3 === void 0) {
        sizeText3 = [...new Set(Array.from({ length: 12 }, (_, month) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return format({ year: 2e3, month: month + 1, day: 10 }).replace(/\d/g, "0")}))].join("\n");
        dateSizeCache.set(locale, sizeText3);
      }
      return { displayValue: date ? format(date) : value, sizeText: sizeText3 };
    }
    const words3 = periods(normalizeLocale(language));
    const shown2 = parseTime(value);
    const widest = (second) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [words3.am, words3.pm].map((period) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return clockText({ hour: 12, minute: 0, second }, { ...words3, am: period, pm: period }, hourCycle).replace(/\d/g, "0")})};
    const sizeText2 = [...new Set(widest(seconds || shown2?.second !== void 0 ? 0 : void 0))].join("\n");
    return { displayValue: shown2 ? clockText(shown2, words3, hourCycle) : value, sizeText: sizeText2 };
  }
  function dateFormat(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const locale = normalizeLocale(language);
    let fn = dateFormatCache.get(locale);
    if (fn) return fn;
    const fmt = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" });
    fn = ({ year, month, day }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return fmt.format(new Date(Date.UTC(year, month - 1, day)))};
    dateFormatCache.set(locale, fn);
    return fn;
  }
  function wordsFor(language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const table = localeTable(language);
    const w = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return word(`@view.${key}`, language)};
    return {
      ...table,
      cancel: w("cancel"),
      done: w("done"),
      clear: w("clear"),
      today: w("today"),
      now: w("now"),
      previous: w("previousMonth"),
      next: w("nextMonth"),
      hour: w("hour"),
      minute: w("minute"),
      second: w("second"),
      period: w("period"),
      options: w("options")
    };
  }
  var pad = (value, width = 2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return String(value).padStart(width, "0")};
  var isLeap = (year) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0)};
  var daysIn = (year, month) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [31, isLeap(year) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1]};
  function weekday(year, month, day) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const t2 = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    const y = month < 3 ? year - 1 : year;
    return (y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + t2[month - 1] + day) % 7;
  }
  var iso2 = ({ year, month, day }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${pad(year, 4)}-${pad(month)}-${pad(day)}`};
  function parseDate(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value ?? "");
    if (!match) return null;
    const [year, month, day] = match.slice(1).map(Number);
    return month >= 1 && month <= 12 && day >= 1 && day <= daysIn(year, month) ? { year, month, day } : null;
  }
  function parseTime(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const match = /^(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(value ?? "");
    if (!match) return null;
    const [hour, minute] = match.slice(1, 3).map(Number);
    if (hour > 23 || minute > 59) return null;
    if (match[3] === void 0) return { hour, minute };
    const second = Number(match[3]);
    return second < 60 ? { hour, minute, second } : null;
  }
  function addDays({ year, month, day }, days) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let ordinal = toOrdinal(year, month, day) + days;
    return fromOrdinal(ordinal);
  }
  function addMonths({ year, month, day }, months) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const index = year * 12 + (month - 1) + months;
    const y = Math.floor(index / 12), m = index - y * 12 + 1;
    return { year: y, month: m, day: Math.min(day, daysIn(y, m)) };
  }
  function toOrdinal(year, month, day) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const y = month <= 2 ? year - 1 : year, m = month <= 2 ? month + 9 : month - 3;
    return 365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + Math.floor((153 * m + 2) / 5) + day - 1;
  }
  function fromOrdinal(ordinal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let y = Math.floor((1e4 * ordinal + 14780) / 3652425);
    let rest = ordinal - (365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400));
    if (rest < 0) {
      y -= 1;
      rest = ordinal - (365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400));
    }
    const mi = Math.floor((100 * rest + 52) / 3060);
    const month = (mi + 2) % 12 + 1, year = y + Math.floor((mi + 2) / 12), day = rest - Math.floor((mi * 306 + 5) / 10) + 1;
    return { year, month, day };
  }
  var compare = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a.year - b.year || a.month - b.month || a.day - b.day};
  function monthGrid({ year, month }, firstWeekday = 7) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const lead = (weekday(year, month, 1) - firstWeekday % 7 + 7) % 7;
    const start = addDays({ year, month, day: 1 }, -lead);
    return Array.from({ length: 42 }, (_, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const date = addDays(start, index);
      return { date, inMonth: date.month === month && date.year === year };
    });
  }
  var weekdayOrder = (firstWeekday) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.from({ length: 7 }, (_, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (firstWeekday + index) % 7})};
  function moveDate(date, key, rtl = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    switch (key) {
      case "ArrowLeft":
        return addDays(date, rtl ? 1 : -1);
      case "ArrowRight":
        return addDays(date, rtl ? -1 : 1);
      case "ArrowUp":
        return addDays(date, -7);
      case "ArrowDown":
        return addDays(date, 7);
      case "PageUp":
        return addMonths(date, -1);
      case "PageDown":
        return addMonths(date, 1);
      default:
        return null;
    }
  }
  var within = (date, min, max) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (!min || compare(date, min) >= 0) && (!max || compare(date, max) <= 0)};
  var clampDate = (date, min, max) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return min && compare(date, min) < 0 ? min : max && compare(date, max) > 0 ? max : date};
  function hourValues(cycle) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return cycle === "h12" ? [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] : Array.from({ length: 24 }, (_, hour) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hour});
  }
  function minuteValues(step2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const every = Number.isFinite(step2) && step2 >= 60 ? Math.max(1, Math.round(step2 / 60)) : 1;
    return Array.from({ length: Math.ceil(60 / every) }, (_, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return index * every}).filter((minute) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return minute < 60});
  }
  function secondValues(step2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!Number.isFinite(step2) || step2 <= 0 || step2 >= 60) return null;
    const every = Math.max(1, Math.round(step2));
    return Array.from({ length: Math.ceil(60 / every) }, (_, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return index * every}).filter((second) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return second < 60});
  }
  var timeIso = ({ hour, minute, second }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${pad(hour)}:${pad(minute)}${second === void 0 ? "" : `:${pad(second)}`}`};

  // src/runtime/webview.js
  var fields2 = ["url", "title", "error", "fullscreen"];
  var empty3 = Object.freeze({ url: "", title: "", error: null, fullscreen: false });
  var sessions = /* @__PURE__ */ new WeakMap();
  var readers2 = /* @__PURE__ */ new Map();
  var latest3 = /* @__PURE__ */ new Map();
  var latestSource = /* @__PURE__ */ new Map();
  var latestLabel = /* @__PURE__ */ new Map();
  var bareSessionMark = Symbol("bare fullscreen webview session");
  var fullscreenSession = null;
  function resetWebViews() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    fullscreenSession = null;
    latest3.clear();
    latestSource.clear();
    latestLabel.clear();
  }
  var webSessionName = (handle2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sessions.get(handle2)};
  var same5 = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.is(a, b) || typeof a === "object" && typeof b === "object" && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b)};
  function updateStatus(name2, patch) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const prev = latest3.get(name2) ?? empty3;
    const session2 = `name:${name2}`;
    const next = Object.freeze({
      url: patch.url !== void 0 ? patch.url : prev.url,
      title: patch.title !== void 0 ? patch.title : prev.title,
      error: patch.error !== void 0 ? patch.error ? Object.freeze({ ...patch.error }) : null : prev.error,
      fullscreen: fullscreenSession === session2
    });
    latest3.set(name2, next);
    const named6 = readers2.get(name2);
    for (const reader of named6 ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { key, cell } = cellOf(reader.binding);
      if (page.locals.get(key) !== cell) {
        named6.delete(reader);
        continue;
      }
      const current3 = reader.binding.value;
      if (page.updates.has(cell) || [...reader.read].some((field2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !same5(current3[field2], next[field2])})) reader.binding.set(next);
      else cell.value = next;
    }
  }
  function setWebFullscreen(session2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (fullscreenSession === session2) return;
    const touched = [fullscreenSession, session2].filter((s) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return s !== null});
    fullscreenSession = session2;
    page.invalidated = true;
    for (const each of touched) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (each.startsWith("name:")) {
        const name2 = each.slice(5);
        const prev = latest3.get(name2) ?? empty3;
        const next = Object.freeze({ ...prev, fullscreen: fullscreenSession === each });
        latest3.set(name2, next);
        for (const reader of readers2.get(name2) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { key, cell } = cellOf(reader.binding);
          if (page.locals.get(key) === cell) reader.binding.set(next);
        }
      }
      for (const handler of page.committed?.webFullscreenHandlers?.get(each) ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        try {
          handler(Object.freeze({ fullscreen: fullscreenSession === each, timeStamp: Date.now() }));
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          report(sited(error));
        }
      }
    }
  }
  function useWebView() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (arguments.length) throw Error("VIEW_WEBVIEW: useWebView takes no arguments");
    const key = hookKey("useWebView"), name2 = siteName(key);
    const session2 = `name:${name2}`;
    const binding = local2(key, latest3.get(name2) ?? empty3, "webview");
    const { cell } = cellOf(binding);
    let reader = cell.webReader;
    if (!reader) {
      reader = cell.webReader = { binding, read: /* @__PURE__ */ new Set() };
      if (!readers2.has(name2)) readers2.set(name2, /* @__PURE__ */ new Set());
      readers2.get(name2).add(reader);
    }
    reader.read.clear();
    if (cell.webHandle) return cell.webHandle;
    const handle2 = cell.webHandle = {};
    for (const field2 of fields2) {if(__lx_load(__lx_abort,0))throw __lx_abort;Object.defineProperty(handle2, field2, { enumerable: true, get() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (render.active) reader.read.add(field2);
      return field2 === "fullscreen" ? fullscreenSession === session2 : binding.value[field2];
    } });}
    Object.assign(handle2, {
      requestFullscreen: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("webview command");
        setWebFullscreen(session2);
        return Promise.resolve();
      },
      exitFullscreen: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        outsideRender("webview command");
        if (fullscreenSession === session2) setWebFullscreen(null);
        return Promise.resolve();
      }
    });
    Object.freeze(handle2);
    sessions.set(handle2, name2);
    return handle2;
  }
  function shownWebInDialog(session2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2;
    ((_a2 = render.candidate).webFullscreenDrawn ?? (_a2.webFullscreenDrawn = /* @__PURE__ */ new Set())).add(session2);
  }
  function webFullscreenDrawn() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return fullscreenSession !== null && render.candidate.webFullscreenDrawn?.has(fullscreenSession) === true;
  }
  function resolveBareWeb(resolve) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const kept2 = render.candidate.webFullscreenDrawn;
    render.candidate.webFullscreenDrawn = new Set(kept2);
    try {
      return resolve();
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.candidate.webFullscreenDrawn = kept2;
    }
  }
  function BareWebFullscreen({ session: session2 }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const src = render.candidate.webSources?.get(session2) ?? latestSource.get(session2);
    const label2 = latestLabel.get(session2) ?? "Full screen web page";
    if (!src) return null;
    return h("dialog", {
      open: true,
      closedBy: "closerequest",
      onOpenChange: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (fullscreenSession === session2) setWebFullscreen(null);
      },
      "aria-label": label2,
      "data-testid": "lx-fullscreen-webview",
      style: {
        width: "100%",
        height: "100%",
        maxWidth: "100%",
        maxHeight: "100%",
        marginTop: 0,
        marginBottom: 0,
        marginLeft: 0,
        marginRight: 0,
        paddingTop: 0,
        paddingBottom: 0,
        paddingLeft: 0,
        paddingRight: 0,
        borderRadius: 0,
        backgroundColor: "surface"
      }
    }, h("webview", {
      [bareSessionMark]: session2,
      src,
      "aria-label": label2,
      style: { width: "100%", flexGrow: 1 }
    }));
  }
  function webFullscreenFallback() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (fullscreenSession === null || webFullscreenDrawn()) return null;
    return h(BareWebFullscreen, { session: fullscreenSession, key: `lx-web-fullscreen:${fullscreenSession}` });
  }
  function resolveWebView(props, identity2, parent, wire, on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _a2, _b2;
    const bareSession = props[bareSessionMark];
    const name2 = props.webView === void 0 ? void 0 : webSessionName(props.webView);
    if (props.webView !== void 0 && name2 === void 0)
      throw Error("VIEW_WEBVIEW: webView on <webview> takes the handle useWebView() returns");
    const session2 = bareSession ?? (name2 === void 0 ? `el:${identity2}` : `name:${name2}`);
    const candidateSources = (_a2 = render.candidate).webSources ?? (_a2.webSources = /* @__PURE__ */ new Map());
    if (props.src !== void 0) {
      candidateSources.set(session2, props.src);
      latestSource.set(session2, props.src);
    }
    const src = props.src ?? candidateSources.get(session2) ?? latestSource.get(session2);
    if (src === void 0)
      throw Error("VIEW_WEBVIEW: a <webview> needs src, or a useWebView() handle another <webview> gives one");
    latestLabel.set(session2, props.ariaLabel);
    wire("webSrc", src);
    wire("webSession", session2);
    if (props.handlesDrags) wire("webHandlesDrags", 1);
    if (parent.inDialog && bareSession === void 0) shownWebInDialog(session2);
    if (props.onFullscreenChange !== void 0) {
      const handlers2 = (_b2 = render.candidate).webFullscreenHandlers ?? (_b2.webFullscreenHandlers = /* @__PURE__ */ new Map());
      if (!handlers2.has(session2)) handlers2.set(session2, []);
      handlers2.get(session2).push(props.onFullscreenChange);
    }
    if (bareSession !== void 0) return;
    on("onWebEvent", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { events } = JSON.parse(payload2);
      if (!Array.isArray(events)) return;
      for (const event of events) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        try {
          switch (event.type) {
            case "load":
              if (name2 !== void 0) updateStatus(name2, { url: event.url, title: event.title, error: null });
              props.onLoad?.(Object.freeze({ url: event.url, title: event.title, timeStamp }));
              break;
            case "title":
              if (name2 !== void 0) updateStatus(name2, { title: event.title });
              break;
            case "message":
              props.onMessage?.(Object.freeze({ data: JSON.parse(event.json), origin: event.origin, timeStamp }));
              break;
            case "blocked":
              props.onBlocked?.(Object.freeze({ url: event.url, timeStamp }));
              break;
            case "error": {
              const error = hostFailure(event);
              if (name2 !== void 0) updateStatus(name2, { error });
              props.onError?.(Object.freeze({ error, timeStamp }));
              break;
            }
            case "fullscreenchange": {
              const next = Boolean(event.fullscreen);
              if (next) setWebFullscreen(session2);
              else if (fullscreenSession === session2) setWebFullscreen(null);
              break;
            }
          }
        } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          report(sited(error));
        }
      }
    }, "text", true);
  }

  // src/runtime/scroll-edge.js
  var waits = /* @__PURE__ */ new Map();
  function resetScrollEdges() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    waits.clear();
  }
  function scrollEdgeCallback(identity2, handler, site) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const callback = (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { edge, at, reason } = JSON.parse(payload2);
      if (edge !== "start" && edge !== "end" || typeof at !== "boolean") return;
      const key = `${identity2}\0${edge}`;
      const wait = waits.get(key);
      if (wait) {
        if (at !== wait.at || reason === "layout") wait.owed = true;
        wait.at = at;
        return;
      }
      return tell(key, handler, { edge, at, reason: reason === "layout" ? "layout" : "scroll", timeStamp }, site);
    };
    callback.scrollEdge = { identity: identity2, handler };
    return callback;
  }
  function tell(key, handler, event, site) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = handler(Object.freeze(event));
    if (!result2 || typeof result2.then !== "function") return result2;
    const wait = { at: event.at, told: event.at, owed: false };
    waits.set(key, wait);
    const settle5 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (waits.get(key) !== wait) return;
      waits.delete(key);
      const changed2 = wait.at !== wait.told;
      if (!wait.owed || !changed2 && !wait.at) return;
      const identity2 = key.slice(0, key.lastIndexOf("\0"));
      let current3;
      for (const entry of page.callbacks.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (entry.callback?.scrollEdge?.identity === identity2) current3 = entry.callback.scrollEdge.handler;}
      if (!current3) return;
      const next = { edge: event.edge, at: wait.at, reason: changed2 ? "scroll" : "layout", timeStamp: Date.now() };
      let again;
      try {
        again = tell(key, current3, next, site);
      } catch (thrown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        fail3(site, thrown2, "threw");
        return;
      }
      if (again && typeof again.then === "function") Promise.resolve(again).catch((thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return fail3(site, thrown2, "rejected")});
    };
    Promise.resolve(result2).then(settle5, settle5);
    return result2;
  }
  function fail3(site, thrown2, how) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const error = sited(thrown2);
    reportHandlerFailure(site, error);
    failHandler(`VIEW_HANDLER: scrollEdgeAction of <${site[1]}> ${how}: ${error instanceof Error ? error.message : String(error)}`);
  }

  // src/runtime/elements.js
  var videoFlags = [["videoMuted", "muted"], ["videoLoop", "loop"]];
  var videoEvents = [
    ["loadedmetadata", "onLoadedMetadata"],
    ["play", "onPlay"],
    ["playing", "onPlaying"],
    ["pause", "onPause"],
    ["waiting", "onWaiting"],
    ["seeked", "onSeeked"],
    ["timeupdate", "onTimeUpdate"],
    ["ended", "onEnded"],
    ["error", "onError"],
    ["ratechange", "onRateChange"],
    ["volumechange", "onVolumeChange"],
    ["qualitychange", "onQualityChange"]
  ];
  var common2 = new Set(commonProps);
  var semanticStates = { pressed: "ariaPressed", selected: "ariaSelected", expanded: "ariaExpanded", busy: "ariaBusy", invalid: "ariaInvalid", required: "ariaRequired", checked: "ariaChecked" };
  var acceptsState = (name2, tag) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return admission.states[name2].includes(kindOf(tag).wire)};
  var warnedPicker = /* @__PURE__ */ new Set();
  function warnNoPicker(identity2, tag, keyboard) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (warnedPicker.has(identity2) || typeof globalThis.__lingxiaWarn !== "function") return;
    warnedPicker.add(identity2);
    globalThis.__lingxiaWarn(`VIEW_INPUT: showPicker() does nothing on <${tag}${keyboard ? ` type="${keyboard}"` : ""}>; only a date or time editor opens a picker`);
  }
  var interactiveTags = /* @__PURE__ */ new Set(["button", "link", "checkbox", "switch", "input", "textarea", "select", "slider", "webview"]);
  var bindCodes = { input: "VIEW_INPUT", textarea: "VIEW_INPUT", checkbox: "VIEW_CHECK", switch: "VIEW_CHECK", slider: "VIEW_SLIDER", select: "VIEW_SELECT" };
  var componentIds = /* @__PURE__ */ new WeakMap();
  var componentNames = /* @__PURE__ */ new Map();
  var nextHandle = 1;
  function componentId(tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof tag.__lxid === "string") return tag.__lxid;
    let id = componentIds.get(tag);
    if (id !== void 0) return id;
    const name2 = tag.name || "anonymous";
    const count = (componentNames.get(name2) ?? 0) + 1;
    componentNames.set(name2, count);
    id = count === 1 ? name2 : `${name2}#${count}`;
    componentIds.set(tag, id);
    return id;
  }
  function takeComponentNames() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const taken = new Map(componentNames);
    componentNames.clear();
    return taken;
  }
  function restoreComponentNames(names) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    componentNames.clear();
    for (const [name2, count] of names) {if(__lx_load(__lx_abort,0))throw __lx_abort;componentNames.set(name2, count);}
  }
  var handle = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return nextHandle++};
  var handlesIssued = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return nextHandle};
  var skipHandle = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    nextHandle++;
  };
  var pointerCrossing = ["onPointerEnter", "onPointerLeave"];
  var modifierKeys = (shift, alt, meta, ctrl) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ shiftKey: shift === true, altKey: alt === true, metaKey: meta === true, ctrlKey: ctrl === true })};
  var pinchEvent = ({ dx, dy, pointer, ...event }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze({ ...event, panX: dx, panY: dy, source: pointer })};
  var wheelEvent = ({ dx, dy, shift, alt, meta, ctrl, ...event }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze({ ...event, deltaX: dx, deltaY: dy, ...modifierKeys(shift, alt, meta, ctrl) })};
  var boxTags = /* @__PURE__ */ new Set(["view", "popover", "dialog", "text", "button", "vector", "scroll", "list", "canvas", "image", "input", "textarea", "checkbox", "switch", "slider", "select", "video", "webview"]);
  var editingKeys = /* @__PURE__ */ new Set([
    "ArrowUp",
    "ArrowDown",
    "Enter",
    "Shift+Enter",
    "Escape",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Backspace",
    "Tab",
    "Shift+Tab"
  ]);
  var shiftLetterKey = /^Mod\+Shift\+[A-Z]$/;
  var pointerTags = /* @__PURE__ */ new Set(["view", "popover", "button", "vector", "canvas"]);
  var pointerAxes = /* @__PURE__ */ new Set(["x", "y", "both", "none"]);
  var callbackOf = (callback, kind = "void", isolated = false, press = void 0, site = void 0) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ callback, kind, isolated, press, site })};
  var dataProp = /^data-[a-z][a-z0-9-]*$/;
  function dataOf(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let data;
    for (const key in props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = props[key];
      if (!key.startsWith("data-") || !dataProp.test(key) || value === false || value == null) continue;
      (data ?? (data = {}))[key.slice(5)] = value === true ? "" : String(value);
    }
    return data;
  }
  var linkKeys = ["page", "tab", "app", "url", "back"];
  function linkTarget(to, props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (props.onClick !== void 0 || props.popoverTarget !== void 0) throw Error("VIEW_PROP: a link takes to, onClick or popoverTarget, not two");
    if (!to || typeof to !== "object" || Array.isArray(to)) throw Error("VIEW_PROP: to is a target object");
    const named6 = linkKeys.filter((key2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return to[key2] !== void 0 && !(key2 === "page" && to.app !== void 0)});
    if (named6.length !== 1) throw Error("VIEW_PROP: to names exactly one of page, tab, app, url or back");
    const [key] = named6;
    if (key === "back" ? !Number.isInteger(to.back) || to.back < 1 : typeof to[key] !== "string" || !to[key])
      throw Error(`VIEW_PROP: to.${key} must be ${key === "back" ? "a positive integer" : "a non-empty string"}`);
    return to;
  }
  var RARE = 1;
  var ARIA = 2;
  var SEMANTIC = 4;
  var DATA = 8;
  var rareKeys = [
    "title",
    "bleed",
    "interestFor",
    "ref",
    "drag",
    "snapIndex",
    "snapBind",
    ...pointerCrossing,
    "onPointer",
    "onAdjust",
    "pointerAxis",
    "multiPointer",
    "pointerHold",
    "onPinch",
    "onWheel",
    "onPageTurn",
    "onContextMenu",
    "onReorder",
    "onDrop",
    "onDropOver",
    "reorderHandle",
    "reorderFixed",
    "onLayout",
    "inert",
    "aria-actions",
    "aria-describedby",
    "id"
  ];
  var semanticKeys = [
    "role",
    "tabIndex",
    "accessibilityState",
    "ariaLabel",
    "ariaHidden",
    "ariaLive",
    "ariaValueNow",
    "ariaValueMin",
    "ariaValueMax",
    "ariaValueText",
    "ariaLevel",
    "ariaModal",
    "ariaDisabled"
  ];
  var keyBits = /* @__PURE__ */ new Map();
  function bitsOf(key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let bits = keyBits.get(key);
    if (bits !== void 0) return bits;
    bits = (rareKeys.includes(key) ? RARE : 0) | (semanticKeys.includes(key) ? SEMANTIC : 0) | (key.startsWith("aria-") ? ARIA : 0) | (key.startsWith("data-") && key !== "data-testid" ? DATA : 0);
    if (keyBits.size < 1024) keyBits.set(key, bits);
    return bits;
  }
  function admit2(tag, element, props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let data = 0, bits = 0;
    for (const key in props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      bits |= bitsOf(key);
      if (common2.has(key) || has(element.props, key)) continue;
      const value = props[key];
      if (dataProp.test(key)) {
        if (!["string", "number", "boolean"].includes(typeof value) && value != null) throw Error(`VIEW_PROP: ${key} must be a string, number or boolean`);
        if (typeof value === "string" && value.length > 256) throw Error(`VIEW_PROP: ${key} exceeds 256 characters`);
        if (++data > 16) throw Error("VIEW_PROP: more than 16 data-* props");
        continue;
      }
      if (element.binding && (key === "bind" || key === "value" || key === "defaultValue" || key === element.binding.event || key === element.binding.end)) continue;
      if (element.open && key === "bind") continue;
      throw Error(`VIEW_PROP: ${key} is not a property of <${tag}>${key === "onPinch" || key === "onWheel" ? "; wrap it in a <view>" : ""}`);
    }
    if (props.key !== void 0 && typeof props.key !== "string") throw Error("VIEW_PROP: a key is a string or a number");
    if (props["data-testid"] !== void 0 && typeof props["data-testid"] !== "string") throw Error("VIEW_PROP: data-testid must be a string");
    if (props.disabled !== void 0 && typeof props.disabled !== "boolean") throw Error("VIEW_PROP: disabled");
    if (props.style !== void 0 && (!props.style || typeof props.style !== "object" || Array.isArray(props.style))) throw Error("VIEW_PROP: style");
    return bits;
  }
  var nativeDefaultTags = /* @__PURE__ */ new Set(["checkbox", "switch", "slider", "select"]);
  function bind(tag, element, props, identity2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { type: type2, event } = element.binding;
    const code = bindCodes[tag];
    if (props.bind !== void 0) {
      const cell = cellOf(props.bind);
      if (!cell || render.candidate.locals.get(cell.key) !== cell.cell || typeof props.bind.value !== type2 || props.value !== void 0 || props.defaultValue !== void 0)
        throw Error(`${code}: bind requires a mounted ${type2} useLocal cell without value or defaultValue`);
      if (props[event] !== void 0 && typeof props[event] !== "function") throw Error(`${code}: ${event}`);
      const binding = props.bind, heard = props[event];
      props.value = binding.value;
      props[event] = heard ? (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        editorEcho(binding, value);
        heard(value);
      } : (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return editorEcho(binding, value)};
      return binding;
    } else if (props.defaultValue !== void 0 && !nativeDefaultTags.has(tag)) {
      if (typeof props.defaultValue !== type2) throw Error(`${code}: defaultValue must be ${type2}`);
      if (props.value !== void 0) throw Error(`${code}: defaultValue starts a control without value or bind`);
      const binding = local2(identity2, props.defaultValue, "default");
      const heard = props[event];
      props.value = binding.value;
      props[event] = heard ? (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        editorEcho(binding, value);
        heard(value);
      } : (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return editorEcho(binding, value)};
      return binding;
    }
    if (props[event] !== void 0 && typeof props[event] !== "function") throw Error(`${code}: ${event}`);
  }
  var lowered = /* @__PURE__ */ new Map();
  var loweredEnv = null;
  var loweredClasses = classGeneration;
  var fresh = /* @__PURE__ */ new Set();
  var seeded = null;
  var loweringFields = ["appearance", "viewport", "pointer", "reducedMotion", "highContrast", "insets", "safeArea", "keyboard", "sizeClass", "hinge"];
  var loweringEnv = (env, scoped, modal, direction) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const base = Object.fromEntries(loweringFields.map((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [name2, env?.[name2]]}));
    if (scoped) base.sizeClass = scoped;
    if (modal && base.safeArea) base.insets = base.safeArea;
    const fold2 = modal ? foldInsets(base, direction === "rtl") : null;
    if (fold2) base.insets = clearOfFold(base.insets, fold2, direction === "rtl");
    return base;
  };
  var keyedEnv = {};
  var keyedEnvKey;
  function envKey(env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (env !== keyedEnv) {
      keyedEnv = env;
      keyedEnvKey = JSON.stringify(loweringFields.map((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return env?.[name2]}));
    }
    return keyedEnvKey;
  }
  function visibleEvent({ items = [], timeStamp }, keys2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const shown2 = items.map(({ id, index, ratio, top }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze(index === void 0 ? { id: String(id), ratio, top } : { id: keys2 ? String(keys2[index]) : String(index), index, ratio, top })});
    let current3 = shown2[0];
    for (const item of shown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (item.top <= 0) current3 = item;}
    return Object.freeze({
      items: Object.freeze(shown2),
      ...current3 ? { current: current3.id } : {},
      timeStamp: typeof timeStamp === "number" ? timeStamp : Date.now()
    });
  }
  function takeLowered() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!fresh.size) return "";
    fresh.clear();
    if (lowered.size > 400) return "";
    return JSON.stringify({ env: loweredEnv, entries: [...lowered].filter(([, style2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return portable(style2)}) });
  }
  var droppable = /* @__PURE__ */ new Set(["children", "every", "release", "descendants"]);
  function portable(style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return Object.entries(style2).every(([name2, value]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === void 0 ? droppable.has(name2) : name2 === "typography" ? Object.entries(value).every(([field2, size]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return size === void 0 ? field2 === "lineHeight" : plainJson(size)}) : plainJson(value)});
  }
  function plainJson(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === null || typeof value === "string" || typeof value === "boolean") return true;
    if (typeof value === "number") return Number.isFinite(value) && !Object.is(value, -0);
    if (Array.isArray(value)) return value.every(plainJson);
    if (typeof value !== "object" || Object.getPrototypeOf(value) !== Object.prototype) return false;
    return Object.values(value).every(plainJson);
  }
  function seedLowered(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let value;
    try {
      value = JSON.parse(text);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return false;
    }
    const entry = (item) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.isArray(item) && item.length === 2 && typeof item[0] === "string" && item[1] !== null && typeof item[1] === "object"};
    if (typeof value?.env !== "string" || !Array.isArray(value.entries) || !value.entries.every(entry)) return false;
    seeded = value;
    if (loweredClasses !== classGeneration) {
      loweredClasses = classGeneration;
      loweredEnv = null;
    }
    if (value.env === loweredEnv) {
      for (const [key, style2] of value.entries) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!lowered.has(key)) lowered.set(key, style2);}
    }
    return true;
  }
  var warnedClamp = /* @__PURE__ */ new Set();
  var refuseStyle = (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return dropValue(`${message}; ${name2} was left off its node`)};
  function resetStyleWarnings() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    warnedClamp.clear();
    resetDropped();
  }
  function nodeStyle(tag, props, data, extra, inherited2, direction, sibling, flat, every, sizeClass, identity2, modal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const info = typeof props.className === "string" ? classInfo(props.className) : void 0;
    if (info) noteEnv(info.envFields);
    if (usesViewportUnits(props.style) || usesViewportUnits(extra) || usesViewportUnits(every)) {
      noteViewportRead();
      noteEnv(VIEWPORT_FIELDS);
    }
    if (tag === "span" && props.className === void 0 && props.style === void 0 && extra === void 0 && every === void 0 && !props[presenceStyle]) {
      return { fields: {}, states: {}, typography: inherited2, author: void 0, children: void 0, every: void 0, release: void 0 };
    }
    const inline2 = props.style === void 0 ? "" : flatStyleKey(props.style);
    const extraKey = extra === void 0 ? "" : flatStyleKey(extra);
    if (inline2 === null || extraKey === null || every !== void 0 || props.className !== void 0 && typeof props.className !== "string" || props[presenceStyle] || props.style?.display === "contents" || extra?.display === "contents") {
      return lowerNodeStyle(tag, props, data, extra, inherited2, direction, structure(sibling, flat), every, sizeClass, identity2, modal);
    }
    const environment = envKey(envOf(render.view));
    if (loweredClasses !== classGeneration) {
      loweredClasses = classGeneration;
      seeded = null;
      loweredEnv = null;
    }
    if (environment !== loweredEnv) {
      loweredGeneration++;
      lowered.clear();
      fresh.clear();
      loweredEnv = environment;
      if (seeded?.env === environment) for (const [key2, style3] of seeded.entries) {if(__lx_load(__lx_abort,0))throw __lx_abort;lowered.set(key2, style3);}
    }
    const className = props.className ?? "";
    const reads = info ? info.reads : 0;
    const lineHeight = inherited2.lineHeight;
    const dataPart = reads & 2 && data ? JSON.stringify(data) : "", state2 = stateOf(props), mixed = mixedCheckbox(tag, props);
    const sized2 = sizeClass ?? "", structural = reads & 1 ? structure(sibling, flat).join(",") : "", fontSize = inherited2.fontSize;
    const height = typeof lineHeight === "object" && lineHeight !== null ? JSON.stringify(lineHeight) : lineHeight;
    const weight = inherited2.fontWeight ?? "", dialog2 = modal ? 1 : 0;
    const near = info ?? unclassed;
    if (near.generation !== loweredGeneration) {
      near.generation = loweredGeneration;
      near.styles.clear();
      near.last = void 0;
    }
    const last2 = near.last;
    if (last2 !== void 0 && last2.tag === tag && last2.dataPart === dataPart && last2.state === state2 && last2.mixed === mixed && last2.direction === direction && last2.sized === sized2 && last2.structural === structural && last2.fontSize === fontSize && last2.height === height && last2.weight === weight && last2.inline === inline2 && last2.extraKey === extraKey && last2.dialog === dialog2)
      return warnClamped(last2.style, identity2);
    const rest = `${dataPart}\0${state2}\0${mixed}\0${direction}\0${sized2}\0${structural}\0${fontSize}\0${height}\0${weight}\0${inline2}\0${extraKey}\0${dialog2}`;
    const nearKey = `${tag}\0${rest}`;
    let style2 = near.styles.get(nearKey);
    if (style2) {
      near.last = { tag, dataPart, state: state2, mixed, direction, sized: sized2, structural, fontSize, height, weight, inline: inline2, extraKey, dialog: dialog2, style: style2 };
      return warnClamped(style2, identity2);
    }
    const key = `${tag}\0${className}\0${rest}`;
    style2 = lowered.get(key);
    if (!style2) {
      style2 = lowerNodeStyle(tag, props, data, extra, inherited2, direction, structure(sibling, flat), void 0, sizeClass, identity2, modal);
      fresh.add(key);
      if (lowered.size >= 2048) lowered.delete(lowered.keys().next().value);
      Object.freeze(style2.fields);
      lowered.set(key, style2);
    } else warnClamped(style2, identity2);
    if (near.styles.size >= 256) near.styles.clear();
    near.styles.set(nearKey, style2);
    near.last = { tag, dataPart, state: state2, mixed, direction, sized: sized2, structural, fontSize, height, weight, inline: inline2, extraKey, dialog: dialog2, style: style2 };
    return style2;
  }
  function warnClamped(style2, identity2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (style2.clampWarnings?.length && typeof globalThis.__lingxiaWarn === "function") {
      for (const [name2, message] of style2.clampWarnings) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const warnKey = `${identity2 ?? ""}\0${name2}`;
        if (warnedClamp.has(warnKey)) continue;
        warnedClamp.add(warnKey);
        globalThis.__lingxiaWarn(message);
      }
    }
    return style2;
  }
  var classInfos = /* @__PURE__ */ new Map();
  var infoClasses = classGeneration;
  var loweredGeneration = 0;
  var unclassed = { generation: -1, styles: /* @__PURE__ */ new Map(), last: void 0 };
  var lastClassName;
  var lastInfo;
  function classInfo(className) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (infoClasses !== classGeneration) {
      infoClasses = classGeneration;
      classInfos.clear();
      lastClassName = void 0;
    }
    if (className === lastClassName) return lastInfo;
    let info = classInfos.get(className);
    if (info === void 0) {
      if (classInfos.size >= 1024) classInfos.clear();
      info = { envFields: classEnvFields(className), reads: className ? classNodeReads(className) : 0, generation: -1, styles: /* @__PURE__ */ new Map(), last: void 0 };
      classInfos.set(className, info);
    }
    lastClassName = className;
    lastInfo = info;
    return info;
  }
  function authoredClass(className, key, env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const token2 of className.split(/\s+/).filter(Boolean)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const one = resolveClasses(token2, env);
      if (one?.base && key in one.base || one?.disabled && key in one.disabled || one?.readOnly && key in one.readOnly) return token2;
    }
    return className;
  }
  var fieldTags = /* @__PURE__ */ new Set(["input", "textarea", "select"]);
  var runTags = /* @__PURE__ */ new Set(["span", "link"]);
  var disabledField = { color: "text-muted", backgroundColor: "surface-sunken", borderColor: "line" };
  var videoBacking = { backgroundColor: "#000000" };
  var disabledStyle = (props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props.disabled === true || props.ariaDisabled === true};
  var stateOf = (props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return disabledStyle(props) ? "disabled" : props.readOnly === true ? "readOnly" : ""};
  var mixedCheckbox = (tag, props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return tag === "checkbox" && props.indeterminate === true};
  function flatStyleKey(style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (style2 === null || typeof style2 !== "object" || Array.isArray(style2)) return null;
    const proto = Object.getPrototypeOf(style2);
    if (proto !== Object.prototype && proto !== null) return null;
    let key = "";
    for (const name2 in style2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!Object.prototype.hasOwnProperty.call(style2, name2)) continue;
      const value = style2[name2];
      if (value === void 0) key += `${name2}:u`;
      else if (typeof value === "number") key += `${name2}:n${value}`;
      else if (typeof value === "string") key += `${name2}:s${JSON.stringify(value)}`;
      else return null;
    }
    return key;
  }
  function lowerNodeStyle(tag, props, data, extra, inherited2, direction, structure2, every, sizeClass, identity2, modal) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const env = { ...loweringEnv(envOf(render.view), sizeClass, modal, direction), direction, structure: structure2, data, indeterminate: mixedCheckbox(tag, props) };
    const classes = resolveClasses(props.className, env);
    if (classes?.pairedLeading && runTags.has(tag)) delete classes.base.lineHeight;
    const disabled = disabledStyle(props), readOnly = !disabled && props.readOnly === true;
    const muted = disabled && !classes?.disabled && fieldTags.has(tag) ? disabledField : void 0;
    const base = disabled && classes?.disabled ? classes.disabled : readOnly && classes?.readOnly ? classes.readOnly : classes?.base;
    const stray = base && Object.keys(base).find((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !kindOf(tag).style.includes(key) && !(props.style && key in props.style)});
    if (stray) throw Error(classElementProblem(authoredClass(props.className, stray, env), stray, tag));
    const author = mergeStyle(direction, tag === "video" ? videoBacking : void 0, extra, base, every, muted, props.style);
    const flexOnly = author?.display === "grid" && base && gridRefuses(Object.keys(base).filter((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !(props.style && key in props.style)}));
    if (flexOnly) throw Error(gridProblem(authoredClass(props.className, flexOnly, env), flexOnly));
    if (author?.display === "contents") contentsRefusal(tag, props, author, extra, classes);
    if ((tag === "view" || tag === "page") && (author?.display === "flex" || author?.display === "inline-flex") && author.flexDirection === void 0)
      author.flexDirection = "row";
    const clampWarnings = [];
    const warn6 = typeof globalThis.__lingxiaWarn === "function" ? (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      clampWarnings.push([name2, message]);
      const key = `${identity2 ?? ""}\0${name2}`;
      if (warnedClamp.has(key)) return;
      warnedClamp.add(key);
      globalThis.__lingxiaWarn(message);
    } : void 0;
    const refuse = isolatesRefusals() ? refuseStyle : void 0;
    const { fields: fields3, typography } = lowerStyle(tag, author, env, inherited2, warn6, refuse);
    const states3 = {};
    const state2 = (name2, wire, allowed, requirement) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const delta = classes?.[name2];
      if (!delta || !Object.keys(delta).length) return;
      if (!allowed) throw Error(`VIEW_STYLE: ${name2}: requires ${requirement}, not <${tag}>`);
      paintOnly(name2, tag, delta);
      states3[wire] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, void 0, refuse).fields;
    };
    const takesFocus = ["button", "checkbox", "switch", "slider", "link", "select", "input", "textarea"].includes(tag) || props.tabIndex === -1 || props.drag !== void 0 || props.onAdjust !== void 0 && props.ariaValueNow !== void 0 || props.onPinch !== void 0;
    state2("focus", "focus", acceptsState("focus", tag), "an editor or <select>");
    state2("focusVisible", "focusVisible", acceptsState("focusVisible", tag) && takesFocus, "an element that takes focus");
    const activeCursor = classes?.active?.cursor;
    if (activeCursor !== void 0) {
      const { cursor, ...paint2 } = classes.active;
      classes.active = paint2;
      if (!disabled && !readOnly) fields3.cursorActive = lowerStyle(tag, { cursor }, env, void 0, void 0, refuse).fields.cursor;
    }
    if (!disabled) {
      if (!readOnly) state2("active", "pressed", acceptsState("pressed", tag), "a control");
      state2("hover", "hover", true);
    }
    state2("starting", "starting", true);
    state2("exit", "exit", true);
    const presence = props[presenceStyle];
    if (presence) for (const name2 of ["starting", "exit"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!presence[name2] || !Object.keys(presence[name2]).length) continue;
      paintOnly(`backdrop:${name2}`, tag, presence[name2]);
      states3[name2] = lowerStyle(tag, presence[name2], env, { fontSize: typography.fontSize }, void 0, refuse).fields;
    }
    state2("focusWithin", "focusWithin", true);
    state2("groupActive", "groupPressed", true);
    for (const side2 of ["Top", "Bottom", "Start", "End"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const delta = classes?.[`side${side2}`];
      if (!delta || !Object.keys(delta).length) continue;
      paintOnly(`side-${side2.toLowerCase()}`, tag, delta);
      states3[`side${side2}`] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, void 0, refuse).fields;
    }
    const checked2 = classes?.checked && (disabled ? classes.checked.disabled : readOnly ? classes.checked.readOnly : classes.checked.base);
    if (checked2 && Object.keys(checked2).length) {
      if (!acceptsState("checked", tag)) throw Error(`VIEW_STYLE: checked: requires a <checkbox> or <switch>, not <${tag}>`);
      paintOnly("checked", tag, checked2);
      states3.checked = lowerStyle(tag, checked2, env, { fontSize: typography.fontSize }, void 0, refuse).fields;
    }
    if (classes?.hasChecked && Object.keys(classes.hasChecked).length) {
      paintOnly("has-checked", tag, classes.hasChecked);
      states3.hasChecked = lowerStyle(tag, classes.hasChecked, env, { fontSize: typography.fontSize }, void 0, refuse).fields;
    }
    if (classes?.backdrop && !props[backdropOwner]) throw Error(`VIEW_STYLE: backdrop: styles the backdrop of a <dialog>, a light-dismiss popover or a spotlight, not <${tag}>`);
    const hasDisabled = classes?.hasDisabled && Object.keys(classes.hasDisabled).length ? classes.hasDisabled : void 0;
    if (hasDisabled) paintOnly("has-disabled", tag, hasDisabled);
    const descendants = hasDisabled ? lowerStyle(tag, hasDisabled, env, { fontSize: typography.fontSize }, void 0, refuse).fields : void 0;
    return { fields: fields3, states: states3, typography, author, children: classes?.children, every: classes?.every, descendants, release: classes?.release, ...clampWarnings.length ? { clampWarnings } : {} };
  }
  var spacedContents = "VIEW_STYLE: space-*/divide-* with a display: contents child: use gap; a contents child takes no margin or divider";
  var contentsInput = [
    "onPointer",
    "onPointerEnter",
    "onPointerLeave",
    "onDrop",
    "onDropOver",
    "onContextMenu",
    "onWheel",
    "onPinch",
    "onAdjust",
    "drag",
    "onReorder",
    "reorderHandle",
    "reorderFixed",
    "onFocus",
    "onBlur",
    "onKeyDown",
    "tabIndex",
    "onLayout",
    "ref",
    "anchorName",
    "interestFor"
  ];
  var contentsStates = ["hover", "active", "focus", "focusVisible", "focusWithin", "groupActive", "starting", "exit", "hasChecked", "hasDisabled"];
  var stateClass = { focusVisible: "focus-visible", focusWithin: "focus-within", groupActive: "group-active", hasChecked: "has-checked", hasDisabled: "has-disabled" };
  function contentsRefusal(tag, props, author, extra, classes) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (tag !== "view") throw Error(`VIEW_STYLE: display: contents applies only to <view>, not <${tag}>`);
    if (extra && Object.keys(extra).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !contentsStyle.includes(key)})) throw Error(spacedContents);
    const boxed = Object.keys(author).find((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !contentsStyle.includes(key)});
    if (boxed) throw Error(`VIEW_STYLE: display: contents draws no box and takes only text styles; ${boxed} goes on its children, or on the parent that lays them out`);
    const input = contentsInput.find((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props[name2] !== void 0}) ?? contentsStates.filter((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return classes?.[name2] && Object.keys(classes[name2]).length}).map((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${stateClass[name2] ?? name2}:`})[0];
    if (input) throw Error(`VIEW_STYLE: display: contents draws no box to press, focus, hover, measure or anchor; put ${input} on its children`);
  }
  var listTag = Object.freeze({});
  var inline = (child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof child === "string" || typeof child === "number"};
  function editorRuns(tag, value, runs) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (runs.some((run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return run.element === "link"})) throw Error("VIEW_PROP: a <link> cannot sit in an editor; style the run and offer the link from the caret");
    const spelled = runs.map((run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return run.text}).join("");
    if (spelled === value) {
      let edge = 0;
      for (const run of runs) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        edge += run.text.length;
        if (edge < value.length && /[\uD800-\uDBFF]/.test(value[edge - 1]) && /[\uDC00-\uDFFF]/.test(value[edge]))
          throw Error(`VIEW_PROP: a run of <${tag}> ends inside a character at offset ${edge}; cut runs between characters`);
      }
      return;
    }
    let at = 0;
    while (at < spelled.length && spelled[at] === value[at]) {if(__lx_load(__lx_abort,0))throw __lx_abort;at++;}
    const near = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return JSON.stringify(text.slice(at, at + 16))};
    throw Error(`VIEW_PROP: the runs of <${tag}> spell ${near(spelled)} where its value has ${near(value)} at offset ${at}; build them from the same render's value`);
  }
  function shorthandGroups(runs, editor2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const total = runs.reduce((sum, run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return sum + run.text.length}, 0);
    let at = 0;
    return runs.map((run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = run.group === void 0 && (run.shorthand || run.props?.shorthand === true);
      const group = own2 ? editor2 ? [0, run.text.length] : [-at, total] : run.group;
      const placed = own2 ? { ...run, shorthand: true, group } : run;
      if (editor2 && placed.shorthand) {
        const start = at + group[0];
        placed.wire = [...placed.wire, ["shorthand", [start, start + group[1]]]];
      }
      at += run.text.length;
      return placed;
    });
  }
  function entrySite(site, inner) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return site.key === void 0 ? { slot: inner.slot === void 0 ? void 0 : `${site.slot}.${inner.slot}`, key: inner.key } : { slot: void 0, key: JSON.stringify([site.key, inner.key ?? `#${inner.slot}`]) };
  }
  var sitePart = (run, slot2, key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (run ? slot2 === void 0 : key !== void 0) ? `key:${JSON.stringify(key)}` : `position:${slot2}`};
  function openFragment(fragment, site, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (site.nesting > 128) throw Error("VIEW_LIMIT: children too deep");
    const out = [];
    for (const inner of fragment) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const at = entrySite(site, inner);
      const child = site.run && inline(inner.child) ? h("span", {}, inner.child) : inner.child;
      const node = resolveNode(child, `${site.base}${sitePart(site.run, at.slot, at.key)}`, site.depth, parent, { ...site, ...at, nesting: site.nesting + 1 });
      if (node?.fragment) out.push({ node: null, key: at.key, claimOnly: true }, ...node.fragment);
      else out.push({ node, ...at });
    }
    return { fragment: out };
  }
  function resolveNode(node, identity2, depth = 0, parent = {}, site = void 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (depth > limits.depth) throw Error("VIEW_LIMIT: children too deep");
    if (node == null || typeof node === "boolean" || node === "") return null;
    if (typeof node === "string" || typeof node === "number") node = h("text", {}, node);
    if (Array.isArray(node) || isFragment(node)) {
      const fragment = Array.isArray(node) ? entries(node) : entries([node]).map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.slot ? { ...entry, slot: entry.slot.slice(2) } : entry});
      return site ? openFragment(fragment, site, parent) : { fragment, unresolved: true };
    }
    if (!isNode(node)) throw Error("VIEW_ROOT: expected one node");
    const record3 = readNode(node);
    const authored = record3[0], original = record3[1], children = record3[2], location2 = record3[3];
    if (authored === "list") throw located(Error("VIEW_TAG: <list> is not an element; use <List> from @lingxia/view"), `<list>${location2 ? ` (${location2})` : ""}`);
    const tag = authored === listTag ? "list" : authored;
    if (location2) render.site = `${typeof tag === "function" ? tag.name || "<anonymous>" : `<${tag}>`} (${location2})`;
    if (typeof tag === "function") {
      const own2 = original.key === void 0 || identity2.endsWith(`/key:${JSON.stringify(original.key)}`) ? "" : `/key:${JSON.stringify(original.key)}`;
      const previous = render.scope, scope2 = `${identity2}${own2}/component:${componentId(tag)}`, outerPath = render.hookPath, outerSig = render.sig;
      render.scope = scope2;
      render.hookPath = [];
      if (!isProvider(tag)) render.sig = enterScope(scope2, tag);
      const supplied = children.length === 0 ? void 0 : children.length === 1 ? children[0] : children;
      try {
        if (isProvider(tag)) {
          if (render.candidate) render.candidate.components++;
          return provide(
            tag,
            original,
            children,
            parent.contexts,
            (child, contexts2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return resolveNode(child, scope2, depth + 1, { ...parent, contexts: contexts2 }, site)}
          );
        }
        const recalled = recall(scope2, tag, original, children, parent);
        if (recalled !== void 0) return recalled;
        if (render.candidate) render.candidate.components++;
        const frame = enter(scope2, parent.contexts);
        const outerContexts = render.contexts;
        let result2;
        try {
          render.contexts = parent.contexts;
          const output = tag({ ...original, children: supplied });
          render.contexts = outerContexts;
          result2 = resolveNode(output, scope2, depth + 1, parent, site);
        } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
          render.contexts = outerContexts;
          leave(frame);
        }
        remember(frame, tag, original, children, parent, result2);
        return result2;
      } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        throw located(error, `${tag.name || "<anonymous>"}${location2 ? ` (${location2})` : ""}`);
      } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
        render.scope = previous;
        render.hookPath = outerPath;
        render.sig = outerSig;
      }
    }
    try {
      if (!original[panelMark]) authoredRules(tag, original, parent);
      let expansion = expand(tag, original, children, identity2, parent);
      if (expansion === null) return null;
      if (tag === "slider" && (original.values !== void 0 || original.bind !== void 0 && original.thumbLabels !== void 0)) expansion = rangeSlider(original);
      if (expansion) {
        const result2 = resolveNode(expansion.node, identity2, depth + 1, { ...parent, extra: void 0, every: void 0, sibling: void 0 });
        expansion.finish(result2);
        return result2;
      }
      return resolveElement(tag, original, children, identity2, depth, parent);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw located(error, `<${tag}>${location2 ? ` (${location2})` : ""}`);
    }
  }
  var rtlScripts = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/u;
  function strongDirection(children, depth = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const child of Array.isArray(children) ? children : [children]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof child === "string") {
        const letter = child.match(/[A-Za-z\xAA\xB5\xBA\xC0-\xD6\xD8-\xF6\xF8-\u02C1\u02C6-\u02D1\u02E0-\u02E4\u02EC\u02EE\u0370-\u0374\u0376\u0377\u037A-\u037D\u037F\u0386\u0388-\u038A\u038C\u038E-\u03A1\u03A3-\u03F5\u03F7-\u0481\u048A-\u052F\u0531-\u0556\u0558\u0559\u0560-\u0588\u058B\u058C\u05D0-\u05EA\u05EF-\u05F2\u0620-\u064A\u066E\u066F\u0671-\u06D3\u06D5\u06E5\u06E6\u06EE\u06EF\u06FA-\u06FC\u06FF\u0710\u0712-\u072F\u074D-\u07A5\u07B1\u07CA-\u07EA\u07F4\u07F5\u07FA\u0800-\u0815\u081A\u0824\u0828\u0840-\u0858\u0860-\u086A\u0870-\u0887\u0889-\u088F\u08A0-\u08C9\u0904-\u0939\u093D\u0950\u0958-\u0961\u0971-\u0980\u0985-\u098C\u098F\u0990\u0993-\u09A8\u09AA-\u09B0\u09B2\u09B6-\u09B9\u09BD\u09CE\u09DC\u09DD\u09DF-\u09E1\u09F0\u09F1\u09FC\u0A05-\u0A0A\u0A0F\u0A10\u0A13-\u0A28\u0A2A-\u0A30\u0A32\u0A33\u0A35\u0A36\u0A38\u0A39\u0A59-\u0A5C\u0A5E\u0A72-\u0A74\u0A85-\u0A8D\u0A8F-\u0A91\u0A93-\u0AA8\u0AAA-\u0AB0\u0AB2\u0AB3\u0AB5-\u0AB9\u0ABD\u0AD0\u0AE0\u0AE1\u0AF9\u0B05-\u0B0C\u0B0F\u0B10\u0B13-\u0B28\u0B2A-\u0B30\u0B32\u0B33\u0B35-\u0B39\u0B3D\u0B5C\u0B5D\u0B5F-\u0B61\u0B71\u0B83\u0B85-\u0B8A\u0B8E-\u0B90\u0B92-\u0B95\u0B99\u0B9A\u0B9C\u0B9E\u0B9F\u0BA3\u0BA4\u0BA8-\u0BAA\u0BAE-\u0BB9\u0BD0\u0C05-\u0C0C\u0C0E-\u0C10\u0C12-\u0C28\u0C2A-\u0C39\u0C3D\u0C58-\u0C5A\u0C5C\u0C5D\u0C60\u0C61\u0C80\u0C85-\u0C8C\u0C8E-\u0C90\u0C92-\u0CA8\u0CAA-\u0CB3\u0CB5-\u0CB9\u0CBD\u0CDC-\u0CDE\u0CE0\u0CE1\u0CF1\u0CF2\u0D04-\u0D0C\u0D0E-\u0D10\u0D12-\u0D3A\u0D3D\u0D4E\u0D54-\u0D56\u0D5F-\u0D61\u0D7A-\u0D7F\u0D85-\u0D96\u0D9A-\u0DB1\u0DB3-\u0DBB\u0DBD\u0DC0-\u0DC6\u0E01-\u0E30\u0E32\u0E33\u0E40-\u0E46\u0E81\u0E82\u0E84\u0E86-\u0E8A\u0E8C-\u0EA3\u0EA5\u0EA7-\u0EB0\u0EB2\u0EB3\u0EBD\u0EC0-\u0EC4\u0EC6\u0EDC-\u0EDF\u0F00\u0F40-\u0F47\u0F49-\u0F6C\u0F88-\u0F8C\u1000-\u102A\u103F\u1050-\u1055\u105A-\u105D\u1061\u1065\u1066\u106E-\u1070\u1075-\u1081\u108E\u10A0-\u10C5\u10C7\u10CD\u10D0-\u10FA\u10FC-\u1248\u124A-\u124D\u1250-\u1256\u1258\u125A-\u125D\u1260-\u1288\u128A-\u128D\u1290-\u12B0\u12B2-\u12B5\u12B8-\u12BE\u12C0\u12C2-\u12C5\u12C8-\u12D6\u12D8-\u1310\u1312-\u1315\u1318-\u135A\u1380-\u138F\u13A0-\u13F5\u13F8-\u13FD\u1401-\u166C\u166F-\u167F\u1681-\u169A\u16A0-\u16EA\u16F1-\u16F8\u1700-\u1711\u171F-\u1731\u1740-\u1751\u1760-\u176C\u176E-\u1770\u1780-\u17B3\u17D7\u17DC\u1820-\u1878\u1880-\u1884\u1887-\u18A8\u18AA\u18B0-\u18F5\u1900-\u191E\u1950-\u196D\u1970-\u1974\u1980-\u19AB\u19B0-\u19C9\u1A00-\u1A16\u1A20-\u1A54\u1AA7\u1B05-\u1B33\u1B45-\u1B4C\u1B83-\u1BA0\u1BAE\u1BAF\u1BBA-\u1BE5\u1C00-\u1C23\u1C4D-\u1C4F\u1C5A-\u1C7D\u1C80-\u1C8A\u1C90-\u1CBA\u1CBD-\u1CBF\u1CE9-\u1CEC\u1CEE-\u1CF3\u1CF5\u1CF6\u1CFA\u1D00-\u1DBF\u1E00-\u1F15\u1F18-\u1F1D\u1F20-\u1F45\u1F48-\u1F4D\u1F50-\u1F57\u1F59\u1F5B\u1F5D\u1F5F-\u1F7D\u1F80-\u1FB4\u1FB6-\u1FBC\u1FBE\u1FC2-\u1FC4\u1FC6-\u1FCC\u1FD0-\u1FD3\u1FD6-\u1FDB\u1FE0-\u1FEC\u1FF2-\u1FF4\u1FF6-\u1FFC\u2071\u207F\u208F-\u209F\u2102\u2107\u210A-\u2113\u2115\u2119-\u211D\u2124\u2126\u2128\u212A-\u212D\u212F-\u2139\u213C-\u213F\u2145-\u2149\u214E\u2183\u2184\u2C00-\u2CE4\u2CEB-\u2CEE\u2CF2\u2CF3\u2D00-\u2D25\u2D27\u2D2D\u2D30-\u2D67\u2D6F\u2D80-\u2D96\u2DA0-\u2DA6\u2DA8-\u2DAE\u2DB0-\u2DB6\u2DB8-\u2DBE\u2DC0-\u2DC6\u2DC8-\u2DCE\u2DD0-\u2DD6\u2DD8-\u2DDE\u2E2F\u3005\u3006\u3031-\u3035\u303B\u303C\u3041-\u3096\u309D-\u309F\u30A1-\u30FA\u30FC-\u30FF\u3105-\u312F\u3131-\u318E\u31A0-\u31BF\u31F0-\u31FF\u3400-\u4DBF\u4E00-\uA48C\uA4D0-\uA4FD\uA500-\uA60C\uA610-\uA61F\uA62A\uA62B\uA640-\uA66E\uA67F-\uA69D\uA6A0-\uA6E5\uA717-\uA71F\uA722-\uA788\uA78B-\uA7DD\uA7E2\uA7F1-\uA801\uA803-\uA805\uA807-\uA80A\uA80C-\uA822\uA840-\uA873\uA882-\uA8B3\uA8F2-\uA8F7\uA8FB\uA8FD\uA8FE\uA90A-\uA925\uA930-\uA946\uA960-\uA97C\uA984-\uA9B2\uA9CF\uA9E0-\uA9E4\uA9E6-\uA9EF\uA9FA-\uA9FE\uAA00-\uAA28\uAA40-\uAA42\uAA44-\uAA4B\uAA60-\uAA76\uAA7A\uAA7E-\uAAAF\uAAB1\uAAB5\uAAB6\uAAB9-\uAABD\uAAC0\uAAC2\uAADB-\uAADD\uAAE0-\uAAEA\uAAF2-\uAAF4\uAB01-\uAB06\uAB09-\uAB0E\uAB11-\uAB16\uAB20-\uAB26\uAB28-\uAB2E\uAB30-\uAB5A\uAB5C-\uAB69\uAB6C\uAB6D\uAB70-\uABE2\uAC00-\uD7A3\uD7B0-\uD7C6\uD7CB-\uD7FB\uF900-\uFA6D\uFA70-\uFAD9\uFB00-\uFB06\uFB13-\uFB17\uFB1D\uFB1F-\uFB28\uFB2A-\uFB36\uFB38-\uFB3C\uFB3E\uFB40\uFB41\uFB43\uFB44\uFB46-\uFBB1\uFBD3-\uFD3D\uFD50-\uFD8F\uFD92-\uFDC7\uFDF0-\uFDFB\uFE70-\uFE74\uFE76-\uFEFC\uFF21-\uFF3A\uFF41-\uFF5A\uFF66-\uFFBE\uFFC2-\uFFC7\uFFCA-\uFFCF\uFFD2-\uFFD7\uFFDA-\uFFDC\u{10000}-\u{1000B}\u{1000D}-\u{10026}\u{10028}-\u{1003A}\u{1003C}\u{1003D}\u{1003F}-\u{1004D}\u{10050}-\u{1005D}\u{10080}-\u{100FA}\u{10280}-\u{1029C}\u{102A0}-\u{102D0}\u{10300}-\u{1031F}\u{1032D}-\u{10340}\u{10342}-\u{10349}\u{10350}-\u{10375}\u{10380}-\u{1039D}\u{103A0}-\u{103C3}\u{103C8}-\u{103CF}\u{10400}-\u{1049D}\u{104B0}-\u{104D3}\u{104D8}-\u{104FB}\u{10500}-\u{10527}\u{10530}-\u{10563}\u{10570}-\u{1057A}\u{1057C}-\u{1058A}\u{1058C}-\u{10592}\u{10594}\u{10595}\u{10597}-\u{105A1}\u{105A3}-\u{105B1}\u{105B3}-\u{105B9}\u{105BB}\u{105BC}\u{105C0}-\u{105F3}\u{10600}-\u{10736}\u{10740}-\u{10755}\u{10760}-\u{10767}\u{10780}-\u{10785}\u{10787}-\u{107B0}\u{107B2}-\u{107BF}\u{10800}-\u{10805}\u{10808}\u{1080A}-\u{10835}\u{10837}\u{10838}\u{1083C}\u{1083F}-\u{10855}\u{10860}-\u{10876}\u{10880}-\u{1089E}\u{108E0}-\u{108F2}\u{108F4}\u{108F5}\u{10900}-\u{10915}\u{10920}-\u{10939}\u{10940}-\u{10959}\u{10980}-\u{109B7}\u{109BE}\u{109BF}\u{10A00}\u{10A10}-\u{10A13}\u{10A15}-\u{10A17}\u{10A19}-\u{10A35}\u{10A60}-\u{10A7C}\u{10A80}-\u{10A9C}\u{10AC0}-\u{10AC7}\u{10AC9}-\u{10AE4}\u{10B00}-\u{10B35}\u{10B40}-\u{10B55}\u{10B60}-\u{10B72}\u{10B80}-\u{10B91}\u{10C00}-\u{10C48}\u{10C80}-\u{10CB2}\u{10CC0}-\u{10CF2}\u{10D00}-\u{10D23}\u{10D4A}-\u{10D65}\u{10D6F}-\u{10D85}\u{10E80}-\u{10EA9}\u{10EB0}\u{10EB1}\u{10EC2}-\u{10EC7}\u{10ED9}-\u{10EEE}\u{10F00}-\u{10F1C}\u{10F27}\u{10F30}-\u{10F45}\u{10F70}-\u{10F81}\u{10FB0}-\u{10FC4}\u{10FE0}-\u{10FF6}\u{11003}-\u{11037}\u{11071}\u{11072}\u{11075}\u{11083}-\u{110AF}\u{110D0}-\u{110E8}\u{11103}-\u{11126}\u{11144}\u{11147}\u{11150}-\u{11172}\u{11176}\u{11183}-\u{111B2}\u{111C1}-\u{111C4}\u{111DA}\u{111DC}\u{11200}-\u{11211}\u{11213}-\u{1122B}\u{1123F}\u{11240}\u{11280}-\u{11286}\u{11288}\u{1128A}-\u{1128D}\u{1128F}-\u{1129D}\u{1129F}-\u{112A8}\u{112B0}-\u{112DE}\u{11305}-\u{1130C}\u{1130F}\u{11310}\u{11313}-\u{11328}\u{1132A}-\u{11330}\u{11332}\u{11333}\u{11335}-\u{11339}\u{1133D}\u{11350}\u{1135D}-\u{11361}\u{11380}-\u{11389}\u{1138B}\u{1138E}\u{11390}-\u{113B5}\u{113B7}\u{113D1}\u{113D3}\u{11400}-\u{11434}\u{11447}-\u{1144A}\u{1145F}-\u{11461}\u{11480}-\u{114AF}\u{114C4}\u{114C5}\u{114C7}\u{11580}-\u{115AE}\u{115D8}-\u{115DB}\u{11600}-\u{1162F}\u{11644}\u{11680}-\u{116AA}\u{116B8}\u{11700}-\u{1171A}\u{11740}-\u{11746}\u{11800}-\u{1182B}\u{118A0}-\u{118DF}\u{118FF}-\u{11906}\u{11909}\u{1190C}-\u{11913}\u{11915}\u{11916}\u{11918}-\u{1192F}\u{1193F}\u{11941}\u{119A0}-\u{119A7}\u{119AA}-\u{119D0}\u{119E1}\u{119E3}\u{11A00}\u{11A0B}-\u{11A32}\u{11A3A}\u{11A50}\u{11A5C}-\u{11A89}\u{11A9D}\u{11AB0}-\u{11AF8}\u{11B0A}\u{11BC0}-\u{11BE0}\u{11C00}-\u{11C08}\u{11C0A}-\u{11C2E}\u{11C40}\u{11C72}-\u{11C8F}\u{11D00}-\u{11D06}\u{11D08}\u{11D09}\u{11D0B}-\u{11D30}\u{11D46}\u{11D60}-\u{11D65}\u{11D67}\u{11D68}\u{11D6A}-\u{11D89}\u{11D98}\u{11DB0}-\u{11DDB}\u{11DF1}\u{11EE0}-\u{11EF2}\u{11F02}\u{11F04}-\u{11F10}\u{11F12}-\u{11F33}\u{11FB0}\u{12000}-\u{12399}\u{12480}-\u{12543}\u{12F90}-\u{12FF0}\u{13000}-\u{1342F}\u{13441}-\u{13446}\u{13460}-\u{143FA}\u{14400}-\u{14646}\u{16100}-\u{1611D}\u{16800}-\u{16A38}\u{16A40}-\u{16A5E}\u{16A70}-\u{16ABE}\u{16AD0}-\u{16AED}\u{16B00}-\u{16B2F}\u{16B40}-\u{16B43}\u{16B63}-\u{16B77}\u{16B7D}-\u{16B8F}\u{16D40}-\u{16D6C}\u{16E40}-\u{16E7F}\u{16EA0}-\u{16EB8}\u{16EBB}-\u{16ED3}\u{16F00}-\u{16F4A}\u{16F50}\u{16F93}-\u{16F9F}\u{16FE0}\u{16FE1}\u{16FE3}\u{16FF2}\u{16FF3}\u{17000}-\u{18CDA}\u{18CFF}-\u{18D20}\u{18D80}-\u{18DF2}\u{18E00}-\u{19191}\u{191A0}-\u{191D2}\u{1AFF0}-\u{1AFF3}\u{1AFF5}-\u{1AFFB}\u{1AFFD}\u{1AFFE}\u{1B000}-\u{1B128}\u{1B132}\u{1B150}-\u{1B152}\u{1B155}\u{1B164}-\u{1B168}\u{1B170}-\u{1B2FB}\u{1BC00}-\u{1BC6A}\u{1BC70}-\u{1BC7C}\u{1BC80}-\u{1BC88}\u{1BC90}-\u{1BC99}\u{1D400}-\u{1D454}\u{1D456}-\u{1D49C}\u{1D49E}\u{1D49F}\u{1D4A2}\u{1D4A5}\u{1D4A6}\u{1D4A9}-\u{1D4AC}\u{1D4AE}-\u{1D4B9}\u{1D4BB}\u{1D4BD}-\u{1D4C3}\u{1D4C5}-\u{1D505}\u{1D507}-\u{1D50A}\u{1D50D}-\u{1D514}\u{1D516}-\u{1D51C}\u{1D51E}-\u{1D539}\u{1D53B}-\u{1D53E}\u{1D540}-\u{1D544}\u{1D546}\u{1D54A}-\u{1D550}\u{1D552}-\u{1D6A6}\u{1D6A8}-\u{1D6C0}\u{1D6C2}-\u{1D6DA}\u{1D6DC}-\u{1D6FA}\u{1D6FC}-\u{1D714}\u{1D716}-\u{1D734}\u{1D736}-\u{1D74E}\u{1D750}-\u{1D76E}\u{1D770}-\u{1D788}\u{1D78A}-\u{1D7A8}\u{1D7AA}-\u{1D7C2}\u{1D7C4}-\u{1D7CB}\u{1DF00}-\u{1DF81}\u{1DF90}-\u{1DF96}\u{1DFCD}-\u{1DFFF}\u{1E030}-\u{1E06D}\u{1E100}-\u{1E12C}\u{1E137}-\u{1E13D}\u{1E14E}\u{1E290}-\u{1E2AD}\u{1E2C0}-\u{1E2EB}\u{1E4D0}-\u{1E4EB}\u{1E5D0}-\u{1E5ED}\u{1E5F0}\u{1E6C0}-\u{1E6DE}\u{1E6E0}-\u{1E6E2}\u{1E6E4}\u{1E6E5}\u{1E6E7}-\u{1E6ED}\u{1E6F0}-\u{1E6F4}\u{1E6FE}\u{1E6FF}\u{1E7E0}-\u{1E7E6}\u{1E7E8}-\u{1E7EB}\u{1E7ED}\u{1E7EE}\u{1E7F0}-\u{1E7FE}\u{1E800}-\u{1E8C4}\u{1E900}-\u{1E943}\u{1E94B}\u{1EE00}-\u{1EE03}\u{1EE05}-\u{1EE1F}\u{1EE21}\u{1EE22}\u{1EE24}\u{1EE27}\u{1EE29}-\u{1EE32}\u{1EE34}-\u{1EE37}\u{1EE39}\u{1EE3B}\u{1EE42}\u{1EE47}\u{1EE49}\u{1EE4B}\u{1EE4D}-\u{1EE4F}\u{1EE51}\u{1EE52}\u{1EE54}\u{1EE57}\u{1EE59}\u{1EE5B}\u{1EE5D}\u{1EE5F}\u{1EE61}\u{1EE62}\u{1EE64}\u{1EE67}-\u{1EE6A}\u{1EE6C}-\u{1EE72}\u{1EE74}-\u{1EE77}\u{1EE79}-\u{1EE7C}\u{1EE7E}\u{1EE80}-\u{1EE89}\u{1EE8B}-\u{1EE9B}\u{1EEA1}-\u{1EEA3}\u{1EEA5}-\u{1EEA9}\u{1EEAB}-\u{1EEBB}\u{20000}-\u{2A6DF}\u{2A700}-\u{2B81E}\u{2B820}-\u{2CEAD}\u{2CEB0}-\u{2EBE0}\u{2EBF0}-\u{2EE5D}\u{2F800}-\u{2FA1D}\u{30000}-\u{3134A}\u{31350}-\u{33479}\u{3D000}-\u{3FC3F}]/u)?.[0];
        if (letter) return rtlScripts.test(letter) ? "rtl" : "ltr";
      } else if (Array.isArray(child) && depth < 32) {
        const found = strongDirection(child, depth + 1);
        if (found) return found;
      } else if (isNode(child) && depth < 32) {
        const found = strongDirection(readNode(child)[2], depth + 1);
        if (found) return found;
      }
    }
    return void 0;
  }
  var ariaNames = [
    ["aria-label", "ariaLabel"],
    ["aria-hidden", "ariaHidden"],
    ["aria-live", "ariaLive"],
    ["aria-valuenow", "ariaValueNow"],
    ["aria-valuemin", "ariaValueMin"],
    ["aria-valuemax", "ariaValueMax"],
    ["aria-valuetext", "ariaValueText"],
    ["aria-level", "ariaLevel"],
    ["aria-modal", "ariaModal"],
    ["aria-disabled", "ariaDisabled"]
  ];
  var ariaStates = [
    ["aria-pressed", "pressed"],
    ["aria-selected", "selected"],
    ["aria-expanded", "expanded"],
    ["aria-busy", "busy"],
    ["aria-invalid", "invalid"],
    ["aria-required", "required"],
    ["aria-checked", "checked"]
  ];
  function ariaProps(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (let i = 0; i < ariaNames.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const authored = ariaNames[i][0];
      if (!(authored in props)) continue;
      const value = props[authored];
      delete props[authored];
      if (authored === "aria-label" && typeof value === "string" && !value.trim()) continue;
      props[ariaNames[i][1]] = value;
    }
    let state2;
    for (let i = 0; i < ariaStates.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const authored = ariaStates[i][0];
      if (props[authored] === void 0) continue;
      (state2 ?? (state2 = {}))[ariaStates[i][1]] = props[authored];
      delete props[authored];
    }
    if (state2) props.accessibilityState = state2;
  }
  function focusEvents(props, disabled, on) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const name2 of ["onFocus", "onBlur"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (props[name2] === void 0) continue;
      if (typeof props[name2] !== "function") throw Error(`VIEW_PROP: ${name2} takes a function`);
      if (!disabled) on(name2, props[name2], "focus");
    }
  }
  function resolveElement(tag, original, children, identity2, depth, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof tag !== "string" || !has(elements, tag)) throw Error(`VIEW_TAG: ${String(tag)}${tagHint(tag)}`);
    if (tag === "link" && !parent.inText) throw Error("VIEW_PROP: a <link> is a run inside <text>; a block that navigates is <button to>");
    const kind = tag;
    const element = kindOf(kind);
    const linked = tag === "button" && original.to !== void 0;
    if (linked && parent.inLinkButton) throw Error("VIEW_LINK: a <button to> cannot sit inside another");
    const props = { ...original };
    const bits = admit2(tag, element, props);
    if (props["data-testid"] !== void 0) {
      props.testId = props["data-testid"];
      delete props["data-testid"];
    }
    if (bits & ARIA) ariaProps(props);
    if (parent.inControl && (tag === "scroll" || tag === "list" || tag === "webview"))
      throw Error(`VIEW_BUTTON: a ${tag === "webview" ? "<webview>" : "scroll or list"} cannot sit inside a pressable control`);
    const binding = element.binding ? bind(tag, element, props, identity2) : void 0;
    const editor2 = tag === "input" || tag === "textarea";
    if (props.dir !== void 0 && !["ltr", "rtl", "auto"].includes(props.dir)) throw Error('VIEW_PROP: dir must be "ltr", "rtl" or "auto"');
    const own2 = props.dir === "auto" && !editor2 ? strongDirection(children) : props.dir === "auto" ? void 0 : props.dir;
    if (props.dir === "auto" && !editor2) props.dir = own2;
    if (own2 === void 0 && parent.direction === void 0) noteEnv("direction");
    const direction = own2 ?? parent.direction ?? (envOf(render.view)?.direction === "rtl" ? "rtl" : "ltr");
    const authored = entries(children), flat = authored.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.child});
    const data = bits & DATA ? dataOf(props) : void 0;
    const rootFamily = !parent.typography && pageFamily && element.style.includes("fontFamily") ? { fontFamily: pageFamily } : void 0;
    const scopedSize = scopedSizeClass(parent.contexts, classesUseSizeClass(props.className));
    const style2 = nodeStyle(kind, props, data, parent.extra ?? rootFamily, parent.typography ?? { fontSize: 14 }, direction, parent.sibling, flat, parent.every, scopedSize, identity2, parent.inDialog || tag === "dialog");
    if (admission.tags[element.wire].parent !== void 0 && !parent.inText) throw Error(`VIEW_TEXT: <${tag}> belongs inside <text>; wrap it in a <text>`);
    if (tag === "link" && parent.inLink) throw Error("VIEW_TEXT: links do not nest");
    if (props.shorthand !== void 0) {
      if (typeof props.shorthand !== "boolean") throw Error("VIEW_PROP: shorthand is a boolean");
      if (props.shorthand && !parent.inEditor) throw Error("VIEW_PROP: shorthand goes on a <span> inside an editor's runs");
      if (props.shorthand && parent.inShorthand) throw Error("VIEW_PROP: a shorthand <span> cannot sit inside another; the outer one already hides its text");
    }
    const composed2 = element.children === "content" && flat.some((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !inline(child)});
    const runs = element.children === "runs" && (editor2 ? flat.length > 0 : flat.some((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !inline(child)}));
    const leaf = element.children === "text" || element.children === "content" && !composed2 || element.children === "runs" && !runs;
    if (leaf && flat.some((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof child !== "string" && typeof child !== "number"})) throw Error(`VIEW_CHILD: <${tag}> accepts only text`);
    if (element.children === "none" && flat.length) throw Error(`VIEW_CHILD: <${tag}> takes no children`);
    const disabled = props.disabled === true;
    const result2 = {
      tag: element.wire,
      element: tag,
      props,
      fields: style2.fields,
      states: style2.states,
      typography: style2.typography,
      identity: identity2,
      text: leaf ? flat.join("") : "",
      wire: [],
      handlers: [],
      children: []
    };
    if (leaf && overText(result2.text)) throw textTooLong(tag);
    const wire = (key, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      result2.wire.push([key, value]);
    };
    const on = (key, callback, kind2, isolated) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return result2.handlers.push([key, handle(), callbackOf(callback, kind2, isolated, void 0, [key, tag, props.testId])])};
    if (disabled) wire("enabled", 0);
    const rare = bits & RARE || tag === "canvas" || tag === "button" && (props[scrimMark] || props[spotlightMark] !== void 0);
    if (rare && tag === "page" && props.title !== void 0) {
      if (typeof props.title !== "string") throw Error("VIEW_PROP: <page> title must be a string");
      wire("pageTitle", props.title);
    }
    if (rare && props.bleed !== void 0 && props.bleed !== false) {
      if (parent.tag !== "page") {
        throw Error("VIEW_BLEED_PARENT: bleed is only allowed on direct children of <page>");
      }
      const mode = props.bleed === true ? "all" : props.bleed;
      if (!["all", "top", "bottom", "horizontal"].includes(mode)) {
        throw Error('VIEW_PROP: bleed must be boolean, "top", "bottom" or "horizontal"');
      }
      wire("bleed", mode);
    }
    if (data) wire("dataAttributes", data);
    if (props.dir !== void 0) wire("direction", props.dir);
    if (bits & (ARIA | SEMANTIC)) semantics(tag, props, wire, parent);
    let refCell;
    if (rare) {
      if ((tag === "text" || tag === "view") && props.interestFor !== void 0) {
        interestTrigger(props, identity2, parent.popovers ?? [], true);
        wire("interestFor", props.interestFor);
      }
      refCell = props.ref === void 0 ? void 0 : attachRef(tag, props, wire, binding);
      if (refCell?.focusCount > (refCell?.focusLeft ?? 0)) wire("focusRequest", refCell.focusCount);
      if (props.drag !== void 0) dragElement(tag, props, wire, on, style2.release, `${identity2}#drag`);
      if (tag === "scroll" && props.snapIndex !== void 0) {
        const { snapIndex, onSnapIndexChange } = props;
        if (!Number.isInteger(snapIndex) || snapIndex < 0) throw Error("VIEW_PROP: snapIndex is a snap point index, an integer from 0");
        if (onSnapIndexChange !== void 0 && typeof onSnapIndexChange !== "function") throw Error("VIEW_PROP: onSnapIndexChange takes a function");
        const key = `${identity2}#scroll`;
        wire("snapIndex", controlledSnap(key, snapIndex));
        if (onSnapIndexChange) on("onSnapChange", (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const index = Number(payload2);
          if (!Number.isInteger(index) || index < 0) return;
          snapSettled(key, index, snapIndex, index !== snapIndex ? () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onSnapIndexChange(index)} : void 0);
        }, "text");
      }
      if (tag === "scroll" && props.snapBind !== void 0) {
        const cell = props.snapBind, bound = cellOf(cell);
        if (!bound || render.candidate.locals.get(bound.key) !== bound.cell || !Number.isInteger(cell.value) || cell.value < 0)
          throw Error("VIEW_PROP: snapBind on a <scroll> takes a mounted useLocal cell holding a snap index");
        wire("snapIndex", cell.value);
        on("onSnapChange", (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const index = Number(payload2);
          if (Number.isInteger(index) && index >= 0 && cell.value !== index) cell.set(index);
        }, "text");
      }
      if (props[scrimMark]) wire("dragScrim", 1);
      if (props[spotlightMark] !== void 0) wire("spotlight", props[spotlightMark]);
      for (const key of pointerCrossing) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (props[key] === void 0) continue;
        if (tag !== "view" && tag !== "button") throw Error(`VIEW_PROP: ${key} belongs to a <view> or <button>`);
        if (typeof props[key] !== "function") throw Error(`VIEW_PROP: ${key} takes a function`);
        on(key, props[key]);
      }
      if (props.onPointer !== void 0 || props.onAdjust !== void 0 || props.pointerAxis !== void 0 || props.multiPointer !== void 0 || props.pointerHold !== void 0) {
        if (!pointerTags.has(tag)) throw Error("VIEW_PROP: onPointer and onAdjust belong to a <view>, <popover>, <button>, <vector> or <canvas>");
        const { onPointer, onAdjust, pointerAxis = "both", multiPointer, pointerHold } = props;
        if (onPointer !== void 0 && typeof onPointer !== "function") throw Error("VIEW_PROP: onPointer takes a function");
        if (onAdjust !== void 0 && typeof onAdjust !== "function") throw Error("VIEW_PROP: onAdjust takes a function");
        if (multiPointer !== void 0 && typeof multiPointer !== "boolean") throw Error("VIEW_PROP: multiPointer is a boolean");
        if (pointerHold !== void 0 && typeof pointerHold !== "boolean") throw Error("VIEW_PROP: pointerHold is a boolean");
        if (!pointerAxes.has(pointerAxis)) throw Error('VIEW_PROP: pointerAxis must be "x", "y", "both" or "none"');
        if (onPointer !== void 0 || onAdjust !== void 0) on("onPointer", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { phase, pointer, shift, alt, meta, ctrl, ...event } = JSON.parse(payload2);
          if (phase === "increment" || phase === "decrement") return onAdjust?.(Object.freeze({ direction: phase, timeStamp }));
          return onPointer?.(Object.freeze({ timeStamp, phase, ...event, pointerType: pointer, ...modifierKeys(shift, alt, meta, ctrl) }));
        }, "text");
        if (pointerAxis !== "both") wire("pointerAxis", pointerAxis);
        if (multiPointer) wire("multiPointer", 1);
        if (pointerHold) wire("pointerHold", 1);
      }
      for (const key of ["onPinch", "onWheel"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (props[key] === void 0) continue;
        if (typeof props[key] !== "function") throw Error(`VIEW_PROP: ${key} takes a function`);
        if (parent.inControl) throw Error(`VIEW_BUTTON: ${key} cannot sit inside a pressable control; put it on a <view> around the control`);
        const handler = props[key];
        on(key, (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return handler(key === "onPinch" ? pinchEvent(JSON.parse(payload2)) : wheelEvent(JSON.parse(payload2)))}, "text");
      }
      if (props.onPageTurn !== void 0) {
        const { onPageTurn } = props;
        if (typeof onPageTurn !== "function") throw Error("VIEW_PROP: onPageTurn takes a function");
        on("onPage", (direction2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onPageTurn(Object.freeze({ direction: direction2, timeStamp }))}, "text");
      }
      if (props.onContextMenu !== void 0) {
        if (!["view", "button", "link", "text"].includes(tag)) throw Error("VIEW_PROP: onContextMenu belongs to a <view>, <button>, <link> or <text>");
        const { onContextMenu } = props;
        if (typeof onContextMenu !== "function") throw Error("VIEW_PROP: onContextMenu takes a function");
        if (!props.ariaDisabled) on("onContextMenu", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { x, y, pageX, pageY, pointer } = JSON.parse(payload2);
          return onContextMenu(Object.freeze({ x, y, pageX, pageY, source: pointer, timeStamp }));
        }, "text");
      }
      if (props.onReorder !== void 0) {
        const { onReorder } = props;
        if (typeof onReorder !== "function") throw Error("VIEW_PROP: onReorder takes a function");
        on("onReorder", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { fromIndex, toIndex } = JSON.parse(payload2);
          onReorder(Object.freeze({ fromIndex, toIndex, timeStamp }));
        }, "text");
      }
      if (props.onDrop !== void 0 || props.onDropOver !== void 0) {
        if (tag !== "view") throw Error("VIEW_PROP: onDrop and onDropOver belong to a <view>");
        const { onDrop, onDropOver } = props;
        if (typeof onDrop !== "function") throw Error("VIEW_PROP: onDrop takes a function");
        if (onDropOver !== void 0 && typeof onDropOver !== "function") throw Error("VIEW_PROP: onDropOver takes a function");
        on("onDrop", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { files, omitted = [] } = JSON.parse(payload2);
          onDrop(Object.freeze({ files: hostFiles(files), omitted: Object.freeze([...omitted]), timeStamp }));
        }, "text");
        if (onDropOver) on("onDropOver", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onDropOver(Object.freeze({ over: JSON.parse(payload2).over === true, timeStamp }))}, "text");
      }
      if (props.reorderHandle !== void 0) {
        if (typeof props.reorderHandle !== "boolean") throw Error("VIEW_PROP: reorderHandle is a boolean");
        if (props.reorderHandle) wire("reorderHandle", 1);
      }
      if (props.reorderFixed !== void 0) {
        if (typeof props.reorderFixed !== "boolean") throw Error("VIEW_PROP: reorderFixed is a boolean");
        if (props.reorderFixed) wire("reorderFixed", 1);
      }
      if (props.onLayout !== void 0 || tag === "canvas" || refCell && boxTags.has(tag)) {
        if (!boxTags.has(tag)) throw Error(`VIEW_PROP: onLayout belongs to an element with a box; <${tag}> has none`);
        const { onLayout } = props;
        if (onLayout !== void 0 && typeof onLayout !== "function") throw Error("VIEW_PROP: onLayout takes a function");
        const sized2 = tag === "canvas" ? canvasCell(props, identity2) : void 0;
        on("onLayout", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { width, height, minContentWidth, maxContentWidth, truncated = false, scale } = JSON.parse(payload2);
          const size = { width, height, minContentWidth, maxContentWidth, truncated };
          if (sized2) canvasLayout(sized2, width, height, scale);
          if (refCell) layoutReached(refCell, size);
          onLayout?.(Object.freeze({ ...size, timeStamp }));
        }, "text");
      }
      if (props.inert !== void 0) {
        if (tag !== "view") throw Error("VIEW_PROP: inert belongs to a <view>");
        if (typeof props.inert !== "boolean") throw Error("VIEW_PROP: inert is a boolean");
        if (props.inert) wire("inert", 1);
      }
      if (props["aria-actions"] !== void 0) {
        const ids2 = typeof props["aria-actions"] === "string" ? props["aria-actions"].trim().split(/\s+/) : [];
        if (!ids2.length || ids2.length > 8 || ids2.some((id) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !id || id.length > 256})) throw Error("VIEW_PROP: aria-actions lists 1..8 element ids");
        wire("ariaActions", ids2.join(" "));
      }
      if (props["aria-describedby"] !== void 0) {
        const ids2 = typeof props["aria-describedby"] === "string" ? props["aria-describedby"].trim().split(/\s+/) : [];
        if (!ids2.length || ids2.length > 8 || ids2.some((id) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !id || id.length > 256})) throw Error("VIEW_PROP: aria-describedby lists 1..8 element ids");
        wire("ariaDescribedBy", ids2.join(" "));
      }
      if (props.id !== void 0) {
        if (typeof props.id !== "string" || !props.id.length || props.id.length > 256 || /\s/.test(props.id)) throw Error("VIEW_ID: an id is 1..256 characters without spaces");
        wire("elementId", props.id);
      }
    }
    if (tag === "dialog") {
      if (!props.ariaLabel) throw Error('VIEW_A11Y: <dialog> needs an accessible name; add aria-label="\u2026"');
      wire("role", props.role ?? "dialog");
      wire("modal", 1);
    }
    switch (tag) {
      case "link": {
        label(props.ariaLabel, "VIEW_TEXT");
        if (props.onClick !== void 0 && typeof props.onClick !== "function") throw Error("VIEW_PROP: onClick");
        if (props.ariaLabel !== void 0) wire("ariaLabel", props.ariaLabel);
        const to = props.to === void 0 ? void 0 : linkTarget(props.to, props);
        if (!to && props.onClick === void 0 && props.popoverTarget === void 0 && props.interestFor === void 0) throw Error("VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press");
        const click = invokerHandler(to ? { ...props, onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return requestNavigation(to)} } : props, identity2, parent.popovers ?? []);
        interestTrigger(props, identity2, parent.popovers ?? []);
        if (props.interestFor !== void 0) wire("interestFor", props.interestFor);
        if (click && !disabled && !props.ariaDisabled) on("onClick", click, "press");
        focusEvents(props, disabled, on);
        break;
      }
      case "button": {
        label(props.ariaLabel, "VIEW_BUTTON");
        if (props.onClick !== void 0 && typeof props.onClick !== "function") throw Error("VIEW_PROP: onClick");
        if (props.ariaLabel !== void 0) wire("ariaLabel", props.ariaLabel);
        const to = props.to === void 0 ? void 0 : linkTarget(props.to, props);
        if (to) wire("link", 1);
        const click = invokerHandler(to ? { ...props, onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return requestNavigation(to)} } : props, identity2, parent.popovers ?? []);
        interestTrigger(props, identity2, parent.popovers ?? []);
        if (props.interestFor !== void 0) wire("interestFor", props.interestFor);
        if (props.keepFocus !== void 0 && typeof props.keepFocus !== "boolean") throw Error("VIEW_PROP: keepFocus is a boolean");
        if (props.keepFocus) wire("keepFocus", 1);
        if (props.repeat !== void 0 && typeof props.repeat !== "boolean") throw Error("VIEW_PROP: repeat is a boolean");
        if (props.repeat) wire("repeat", 1);
        if (props.readOnly !== void 0) {
          if (typeof props.readOnly !== "boolean" || props.role !== "radio") throw Error('VIEW_PROP: readOnly is a boolean on a <button role="radio">');
          if (props.readOnly) wire("readOnly", 1);
        }
        if (click && !disabled && !props.ariaDisabled) {
          if (props.repeat) result2.handlers.push(["onClick", handle(), callbackOf(click, "press", false, { identity: identity2, callback: click }, ["onClick", tag, props.testId])]);
          else on("onClick", click, "press");
        }
        focusEvents(props, disabled, on);
        break;
      }
      case "checkbox":
      case "switch":
        label(props.ariaLabel, "VIEW_CHECK");
        if (props.value !== void 0 && typeof props.value !== "boolean") throw Error("VIEW_CHECK: value must be boolean");
        if (props.ariaLabel !== void 0) wire("ariaLabel", props.ariaLabel);
        if (props.value !== void 0) wire("checked", +props.value);
        if (props.defaultValue !== void 0) {
          if (typeof props.defaultValue !== "boolean") throw Error("VIEW_CHECK: defaultValue must be boolean");
          if (props.value !== void 0) throw Error("VIEW_CHECK: defaultValue starts a control without value or bind");
          wire("defaultValue", +props.defaultValue);
        }
        if (props.indeterminate !== void 0) {
          if (tag !== "checkbox" || typeof props.indeterminate !== "boolean") throw Error("VIEW_CHECK: indeterminate is a boolean on a <checkbox>");
          if (props.indeterminate) wire("mixed", 1);
        }
        if (props.readOnly !== void 0 && typeof props.readOnly !== "boolean") throw Error("VIEW_CHECK: readOnly is a boolean");
        if (props.readOnly) wire("readOnly", 1);
        if (props.trackPlacement !== void 0) {
          if (tag !== "switch" || props.trackPlacement !== "start" && props.trackPlacement !== "end") throw Error('VIEW_CHECK: trackPlacement is "start" or "end" on a <switch>');
          if (props.trackPlacement === "start") wire("trackStart", 1);
        }
        if (!disabled && !props.readOnly && (props.onChange || props.value === void 0)) {
          const { onChange, value, indeterminate } = props;
          on("onCheckedChange", (next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onChange?.(next ?? (indeterminate === true || !value))}, "check");
        }
        break;
      case "slider": {
        slider(props);
        if (props.orientation !== void 0 && props.orientation !== "horizontal" && props.orientation !== "vertical")
          throw Error('VIEW_SLIDER: orientation is "horizontal" or "vertical"');
        if (props.orientation === "vertical") wire("vertical", 1);
        const thumb = props[thumbMark];
        const within2 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !thumb ? value : thumb.upper ? Math.max(value, thumb.other) : Math.min(value, thumb.other)};
        const unbound = props.value === void 0;
        if (!unbound) {
          props.value = within2(props.value);
          wire("sliderValue", props.value);
        }
        if (props.defaultValue !== void 0) {
          if (!unbound) throw Error("VIEW_SLIDER: defaultValue starts a slider without value or bind");
          wire("defaultValue", sliderDefault(props));
        }
        for (const [key, name2] of [["sliderMin", "min"], ["sliderMax", "max"], ["sliderStep", "step"], ["ariaLabel", "ariaLabel"]])
          {if(__lx_load(__lx_abort,0))throw __lx_abort;wire(key, props[name2]);}
        if (thumb) {
          wire("sliderOther", thumb.other);
          wire("sliderThumb", thumb.upper ? "upper" : "lower");
        }
        if (props.bufferedValue !== void 0) wire("sliderSecondary", sliderSecondary(props));
        const { onChange, onChangeEnd, onPressChange } = props;
        if (onChangeEnd !== void 0 && typeof onChangeEnd !== "function") throw Error("VIEW_SLIDER: onChangeEnd takes a function");
        if ((onChange || onChangeEnd || unbound) && !disabled) on("onSliderChange", (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const next = within2(sliderValue(props, value));
          if (!unbound && next === props.value) return;
          onChange?.(next);
          if (onChangeEnd) changeEnd(identity2, next, onChangeEnd);
        }, "number");
        if (onPressChange !== void 0 || onChangeEnd) {
          if (onPressChange !== void 0 && typeof onPressChange !== "function") throw Error("VIEW_SLIDER: onPressChange takes a function");
          const report2 = (pressed) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (onChangeEnd) pressEnd(identity2, pressed, onChangeEnd);
            return onPressChange?.(Object.freeze({ pressed, timeStamp: Date.now() }));
          };
          result2.handlers.push([
            "onSliderPress",
            handle(),
            callbackOf(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return pressChange(identity2, report2)}, "void", false, { identity: identity2, callback: report2 })
          ]);
        }
        break;
      }
      case "input":
      case "textarea":
        label(props.ariaLabel, "VIEW_INPUT");
        if (!validInputText(props.value === void 0 ? "" : props.value) || !validInputText(props.placeholder === void 0 ? "" : props.placeholder)) throw Error("VIEW_INPUT: invalid text");
        if (props.autoFocus !== void 0 && typeof props.autoFocus !== "boolean") throw Error("VIEW_INPUT: autoFocus");
        const { keyboard, secure, inputFilter } = editorKind(tag, props);
        const attributes = editor(tag, props, keyboard);
        if (props.onSubmit !== void 0 && typeof props.onSubmit !== "function") throw Error("VIEW_INPUT: onSubmit");
        if (props.ariaLabel !== void 0) wire("ariaLabel", props.ariaLabel);
        if (props.value !== void 0) wire("inputValue", props.value);
        if (props.placeholder !== void 0) wire("placeholder", props.placeholder);
        if (keyboard !== void 0) wire("keyboard", keyboard);
        if (inputFilter !== void 0) wire("inputFilter", inputFilter);
        if (keyboard === "date" || keyboard === "time") {
          const env = envOf(render.view);
          noteEnv(["language", "hourCycle"]);
          const shown2 = fieldText(keyboard, props.value ?? "", {
            seconds: typeof props.step === "number" && props.step < 60,
            language: env?.language,
            hourCycle: env?.hourCycle
          });
          if (props.value !== void 0) wire("displayValue", shown2.displayValue);
          wire("sizeText", shown2.sizeText);
        }
        if (flat.length) {
          if (props.value === void 0) throw Error(`VIEW_PROP: runs on <${tag}> describe its value; give it value or bind`);
          if (["password", "number", "date", "time"].includes(props.type))
            throw Error(`VIEW_PROP: <input type="${props.type}"> shows ${props.type === "password" ? "a mask" : "its own form of the value"}; it takes no runs`);
        }
        if (secure) wire("secure", 1);
        if (props.autoFocus !== void 0) wire("autoFocus", +props.autoFocus);
        if (tag === "textarea" && ["done", "go", "search", "send"].includes(props.enterKeyHint)) wire("submitOnEnter", 1);
        const selection = refCell && editorRequest(refCell);
        if (selection) wire("selectionRequest", selection);
        if (refCell?.picker) {
          if (keyboard === "date" || keyboard === "time") {
            if (!disabled && props.readOnly !== true) wire("pickerRequest", refCell.picker);
          } else warnNoPicker(identity2, tag, keyboard);
        }
        for (const [key, value] of attributes) {if(__lx_load(__lx_abort,0))throw __lx_abort;wire(key, value);}
        if (tag === "textarea") {
          const { rows, maxRows } = props;
          const valid = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === void 0 || Number.isInteger(value) && value >= 1 && value <= 100};
          if (!valid(rows) || !valid(maxRows) || maxRows !== void 0 && (rows === void 0 || maxRows < rows))
            throw Error("VIEW_INPUT: rows and maxRows are integers 1..100, maxRows needs rows and is at least rows");
          if (rows !== void 0) wire("rows", rows);
          if (maxRows !== void 0) wire("maxRows", maxRows);
        }
        if (!disabled && props.onChange) on("onInput", props.onChange, "text");
        if (!disabled && props.onSubmit) {
          const { onSubmit } = props;
          on("onSubmit", (value, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onSubmit(Object.freeze({ value, timeStamp }))}, "text");
        }
        if (props.keys !== void 0) {
          const map = props.keys, keys2 = map && typeof map === "object" ? Object.keys(map) : null;
          if (!keys2 || !keys2.length || keys2.some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !(editingKeys.has(key) || shiftLetterKey.test(key) || isCommandChord(key)) || typeof map[key] !== "function"}))
            throw Error(`VIEW_INPUT: keys maps ${[...editingKeys].join(", ")}, Mod+Shift+<A-Z> or a useKeyCommand chord to functions`);
          if (!disabled) {
            wire("keyMap", keys2.join(" "));
            result2.handlers.push(["onKeyDown", handle(), callbackOf((event) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
              if (Object.hasOwn(map, event.key)) return map[event.key](event);
            }, "key", false, void 0, ["keys", tag, props.testId])]);
          }
        }
        if (props.onSelectionChange !== void 0) {
          if (typeof props.onSelectionChange !== "function") throw Error("VIEW_INPUT: onSelectionChange takes a function");
          const { onSelectionChange } = props;
          if (!disabled) on("onSelectionChange", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            const { start, end: end3, caret, rects, line, lineCount } = JSON.parse(payload2);
            onSelectionChange(Object.freeze({ start, end: end3, caret, rects, ...line === void 0 ? {} : { line, lineCount }, timeStamp }));
          }, "text");
        }
        if (props.onPaste !== void 0) {
          if (typeof props.onPaste !== "function") throw Error("VIEW_INPUT: onPaste takes a function");
          if (!disabled && props.readOnly !== true) on("onPaste", props.onPaste, "paste");
        }
        focusEvents(props, disabled, on);
        break;
      case "select": {
        label(props.ariaLabel, "VIEW_SELECT");
        const options3 = selectOptions(props);
        if (props.value !== void 0 && typeof props.value !== "string") throw Error("VIEW_SELECT: value must be a string");
        if (props.placeholder !== void 0 && !validInputText(props.placeholder)) {
          let got;
          if (typeof props.placeholder === "number") got = String(props.placeholder);
          else {
            try {
              got = (JSON.stringify(props.placeholder) ?? typeof props.placeholder).slice(0, 40);
            } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
              got = typeof props.placeholder;
            }
          }
          throw Error(`VIEW_SELECT: placeholder takes a UTF-8 string up to 65536 bytes; got ${got}`);
        }
        if (props.defaultValue !== void 0 && (props.value !== void 0 || !options3.some((option2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return option2.value === props.defaultValue})))
          throw Error("VIEW_SELECT: defaultValue names an option of a select without value or bind");
        const chosen = options3.find((option2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return option2.value === (props.value ?? props.defaultValue)});
        result2.text = chosen?.label ?? props.placeholder ?? "";
        if (props.ariaLabel !== void 0) wire("ariaLabel", props.ariaLabel);
        const unbound = props.value === void 0;
        if (!unbound) wire("inputValue", chosen ? chosen.value : "");
        else if (props.defaultValue !== void 0) wire("defaultValue", props.defaultValue);
        if (props.placeholder !== void 0) wire("placeholder", props.placeholder);
        wire("selectOptions", options3);
        if ((props.onChange || unbound) && !disabled) {
          const { onChange } = props;
          on("onSelect", (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (unbound || value !== props.value) onChange?.(value);
          }, "text");
        }
        focusEvents(props, disabled, on);
        break;
      }
      case "image":
        image(props);
        wire("imageSrc", props.src);
        if (props.alt !== void 0) wire("imageAlt", props.alt);
        if (props.retryKey !== void 0) wire("imageRetryKey", props.retryKey);
        if (props.placeholder !== void 0) wire("imagePlaceholder", props.placeholder);
        if (props.onLoad) on("onImageLoad", props.onLoad, "void", true);
        if (props.onError) {
          const { onError } = props;
          on("onImageError", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            onError(Object.freeze({ error: hostFailure(JSON.parse(payload2)), timeStamp }));
          }, "text", true);
        }
        break;
      case "video": {
        video(props);
        const name2 = props.player === void 0 ? void 0 : playerName(props.player);
        if (props.player !== void 0 && name2 === void 0) throw Error("VIEW_VIDEO: player on <video> takes the handle useVideo() returns");
        const source3 = props.src ?? props.sources;
        if (source3 === void 0 && name2 === void 0) throw Error(`VIEW_PROP: ${authoringRules.exclusive.videoSource.missing}`);
        if (props.src !== void 0) wire("videoSrc", props.src);
        if (props.sources !== void 0) wire("videoSources", props.sources.map(({ src, label: label2 }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ src, label: label2 })}));
        wire("videoPlayer", name2 === void 0 ? `el:${identity2}` : `name:${name2}`);
        if (name2 !== void 0 && parent.inDialog) shownInDialog(name2);
        if (props.poster !== void 0) wire("videoPoster", props.poster);
        if (source3 !== void 0) wire("videoPaused", +!props.autoPlay);
        for (const [key, prop] of videoFlags) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[prop] !== void 0) wire(key, +props[prop]);}
        if (props.ariaLabel !== void 0) {
          label(props.ariaLabel, "VIEW_VIDEO");
          wire("ariaLabel", props.ariaLabel);
        }
        if (name2 !== void 0 && props.onFullscreenChange !== void 0) {
          if (typeof props.onFullscreenChange !== "function") throw Error("VIEW_VIDEO: onFullscreenChange takes a function");
          fullscreenHandler(name2, props.onFullscreenChange);
        }
        const handlers2 = videoEvents.filter(([, prop]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return props[prop]});
        if (name2 !== void 0 || handlers2.length) on("onVideoEvent", (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const { status, events, timeStamp = Date.now() } = JSON.parse(payload2);
          if (name2 !== void 0) videoStatus(name2, status);
          for (const { type: type2, ...detail } of events) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            const handler = props[videoEvents.find(([event]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return event === type2})?.[1]];
            if (handler) handler(Object.freeze(type2 === "error" ? { error: videoError(status.error), timeStamp } : { ...detail, timeStamp }));
          }
        }, "text", true);
        break;
      }
      case "webview":
        webview(props);
        wire("ariaLabel", props.ariaLabel);
        resolveWebView(props, identity2, parent, wire, on);
        break;
      case "canvas": {
        label(props.ariaLabel, "VIEW_CANVAS", true);
        wire("ariaLabel", props.ariaLabel);
        const cell = canvasCell(props, identity2);
        const gpu2 = canvasKind(props, cell) === "webgpu" ? resolveWebGPUCanvas(props, cell) : void 0;
        wire("canvasDrawing", resolveCanvas(props, identity2, gpu2));
        break;
      }
      case "vector": {
        const { imageFit: fit, ...fields3 } = result2.fields;
        result2.fields = fields3;
        wire("vectorSource", vector(props, fit));
        break;
      }
    }
    if ((tag === "scroll" || tag === "list") && props.scrollEdgeAction !== void 0) {
      const { scrollEdgeAction } = props;
      if (typeof scrollEdgeAction !== "function") throw Error("VIEW_PROP: scrollEdgeAction takes a function");
      on("scrollEdgeAction", scrollEdgeCallback(identity2, scrollEdgeAction, ["scrollEdgeAction", tag, props.testId]), "text");
    }
    if ((tag === "scroll" || tag === "list") && props.onVisibleChange !== void 0) {
      const { onVisibleChange, itemKeys: itemKeys2 } = props;
      if (typeof onVisibleChange !== "function") throw Error("VIEW_PROP: onVisibleChange takes a function");
      on("onVisibleChange", (payload2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onVisibleChange(visibleEvent(JSON.parse(payload2), tag === "list" ? itemKeys2 : void 0))}, "text");
    }
    if (tag === "list") {
      listKeys(props);
      result2.list = listState(props, identity2, direction, parent.contexts, refCell);
      result2.list.inGrid = parent.inGrid || props.role === "grid";
      render.lists++;
    } else if (runs) {
      const extra = tag === "span" || tag === "link" ? style2.author : void 0;
      const lifted = [];
      const runParent = {
        tag,
        typography: style2.typography,
        direction,
        extra,
        inText: true,
        inControl: parent.inControl,
        inLink: parent.inLink || tag === "link",
        inDialog: parent.inDialog,
        popovers: parent.popovers,
        contexts: parent.contexts,
        inEditor: parent.inEditor || editor2,
        inShorthand: parent.inShorthand || props.shorthand === true
      };
      const runOf = (child, slot2, key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (inline(child) && extra === void 0) {
          if (depth + 1 > limits.depth) throw Error("VIEW_LIMIT: children too deep");
          const text = String(child);
          if (overText(text)) throw textTooLong("span");
          return [{
            tag: "span",
            element: "span",
            props: {},
            fields: {},
            states: {},
            typography: style2.typography,
            identity: `${identity2}/${tag}/${sitePart(true, slot2, key)}`,
            text,
            wire: [],
            handlers: [],
            children: []
          }];
        }
        const run = resolveNode(
          inline(child) ? h("span", {}, child) : child,
          `${identity2}/${tag}/${sitePart(true, slot2, key)}`,
          depth + 1,
          runParent,
          { base: `${identity2}/${tag}/`, slot: slot2, key, run: true, depth: depth + 1, nesting: 0 }
        );
        return run?.fragment ? run.fragment.flatMap((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return entry.claimOnly ? [] : takeRun(entry.node, true)}) : takeRun(run, false);
      };
      const takeRun = (run, inFragment) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (run === null) return [];
        if (run.lifted) lifted.push(...run.lifted);
        if (run.wire.some(([name2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return name2 === "topLayer"})) {
          lifted.push(run);
          return [];
        }
        if (inFragment && run.element !== "span" && run.element !== "link")
          throw Error(`VIEW_TEXT: a component inside <${tag}> returns a <${run.element}> beside its text; with text it may return <span>, <link>, a popover or a <dialog>`);
        return (run.element === "span" || run.element === "link") && run.children.length ? run.children : [run];
      };
      result2.children = flat.flatMap((child, position) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return runOf(child, authored[position].slot, authored[position].key)});
      if (props.shorthand === true) result2.children = result2.children.map((run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ ...run, shorthand: true })});
      else if (tag === "span" || editor2) result2.children = shorthandGroups(result2.children, editor2);
      if (editor2) editorRuns(tag, props.value, result2.children);
      if (!parent.inText && overText(result2.children.map((run) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return run.text}).join(""))) throw textTooLong(tag);
      if (lifted.length) result2.lifted = lifted;
      if (tag === "link") result2.children = result2.children.map((piece, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
        ...piece,
        tag: "link",
        element: "link",
        states: result2.states,
        handlers: result2.handlers.map((entry) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [...entry]}),
        // The first piece stands for the whole link, so it answers to the link's test id.
        props: i === 0 && props.testId !== void 0 ? { ...piece.props, testId: props.testId } : piece.props,
        wire: [...piece.wire, ...result2.wire.filter(([key]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return i === 0 || key !== "ariaLabel"})]
      })});
    } else if (!leaf) {
      const keys2 = /* @__PURE__ */ new Set(), last2 = flat.length - 1, placed = [], slots2 = [];
      const claim = (key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (key !== void 0 && typeof key !== "string") throw Error("VIEW_KEY: expected string");
        if (key !== void 0 && keys2.has(key)) throw Error(`VIEW_KEY: duplicate sibling key ${JSON.stringify(key)} under <${tag}>`);
        if (key !== void 0) keys2.add(key);
      };
      const resolvedAlike = /* @__PURE__ */ new Map();
      const place = ({ child, slot: at, key }, position) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        claim(key);
        const alike = plainBox(child) ? `${readNode(child)[1].className ?? ""}\0${position < last2}` : void 0;
        const twin = alike === void 0 ? void 0 : resolvedAlike.get(alike);
        if (twin) {
          take({ ...twin, identity: `${identity2}/${tag}/${sitePart(false, at, key)}`, props: { ...twin.props, key }, wire: [...twin.wire], handlers: [], children: [] }, at, key);
          return;
        }
        const node = resolveNode(child, `${identity2}/${tag}/${sitePart(false, at, key)}`, depth + 1, {
          tag,
          typography: style2.typography,
          direction,
          extra: position < last2 ? style2.children : void 0,
          every: style2.every,
          sibling: { index: position, count: flat.length },
          inControl: parent.inControl || admission.tags[element.wire].children === "content",
          inLinkButton: parent.inLinkButton || linked,
          inDialog: parent.inDialog || tag === "dialog",
          inGrid: parent.inGrid || props.role === "grid",
          popovers: props[popoverScope] ?? parent.popovers,
          contexts: parent.contexts
        }, { base: `${identity2}/${tag}/`, slot: at, key, run: false, depth: depth + 1, nesting: 0 });
        if (node?.fragment) for (const entry of node.fragment) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          claim(entry.key);
          if (!entry.claimOnly) take(entry.node, entry.slot, entry.key);
        }
        else {
          if (alike !== void 0 && node !== null && !node.lifted) resolvedAlike.set(alike, node);
          take(node, at, key);
        }
      };
      const take = (node, at, key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (node === null) return;
        if (key === void 0) {
          placed.push(node);
          slots2.push(at);
        } else {
          placed.push(node.props.key === key ? node : { ...node, props: { ...node.props, key } });
          slots2.push(void 0);
        }
        if (node.lifted) for (const layer of liftedFrom(node, key === void 0 ? `position:${at}` : `key:${key}`)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          placed.push(layer);
          slots2.push(void 0);
        }
      };
      for (let position = 0; position < authored.length; position++) {if(__lx_load(__lx_abort,0))throw __lx_abort;place(authored[position], position);}
      result2.children = placed;
      if (style2.children && placed.some((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return child.fields?.display === "contents"}))
        throw Error(spacedContents);
      if ((tag === "button" || tag === "checkbox") && result2.children.length === 1 && interactiveTags.has(result2.children[0].tag))
        throw Error(`VIEW_BUTTON: <${tag}> holds only a <${result2.children[0].tag}>; put the action on that control`);
      for (let ordinal = 0; ordinal < placed.length; ordinal++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const at = slots2[ordinal];
        if (at !== void 0 && at !== String(ordinal)) placed[ordinal] = { ...placed[ordinal], slot: at };
      }
    }
    if (style2.descendants && result2.children.some(holdsDisabled)) result2.fields = { ...result2.fields, ...style2.descendants };
    return result2;
  }
  function plainBox(child) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!isNode(child)) return false;
    const record3 = readNode(child), props = record3[1];
    if (record3[0] !== "view" || record3[2].length !== 0 || Object.getOwnPropertySymbols(props).length) return false;
    for (const name2 in props) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (name2 !== "className" && name2 !== "key") return false;}
    const className = props.className;
    if (className === void 0) return true;
    return typeof className === "string" && (classInfo(className).reads & 3) === 0;
  }
  function liftedFrom(node, part) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return (node.lifted ?? []).map((layer) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ ...layer, props: { ...layer.props, key: `lx-lifted:${part}${layer.identity.slice(node.identity.length)}` } })});
  }
  var holdsDisabled = (node) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return node.props !== void 0 && disabledStyle(node.props) || (node.children ?? []).some(holdsDisabled)};
  function structure(sibling, flat) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = flat.length ? [] : ["empty"];
    if (!sibling) return out;
    const { index, count } = sibling;
    if (index === 0) out.push("first");
    if (index === count - 1) out.push("last");
    if (count === 1) out.push("only");
    out.push(index % 2 === 0 ? "odd" : "even");
    return out;
  }
  function progressValues(role, props, wire, tag) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { ariaValueNow: now3, ariaValueMin: min, ariaValueMax: max, ariaValueText: text } = props;
    if (now3 === void 0 && min === void 0 && max === void 0 && text === void 0) return;
    if (tag === "slider" && now3 === void 0 && min === void 0 && max === void 0) {
      if (typeof text !== "string") throw Error("VIEW_PROP: aria-valuetext must be a string");
      wire("ariaValueText", text);
      return;
    }
    if (role === "combobox") {
      if (typeof text !== "string") throw Error("VIEW_PROP: aria-valuetext must be a string");
      wire("ariaValueText", text);
      return;
    }
    const number3 = (value, name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (value !== void 0 && (typeof value !== "number" || !Number.isFinite(value))) throw Error(`VIEW_PROP: ${name2} must be a finite number`);
    };
    number3(now3, "aria-valuenow");
    number3(min, "aria-valuemin");
    number3(max, "aria-valuemax");
    if ((min ?? 0) >= (max ?? 100)) throw Error("VIEW_PROP: aria-valuemin must be below aria-valuemax");
    if (text !== void 0 && typeof text !== "string") throw Error("VIEW_PROP: aria-valuetext must be a string");
    if (now3 !== void 0) wire("ariaValueNow", now3);
    if (min !== void 0) wire("ariaValueMin", min);
    if (max !== void 0) wire("ariaValueMax", max);
    if (text !== void 0) wire("ariaValueText", text);
  }
  var present = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value !== void 0 && value !== false && !(typeof value === "string" && !value.trim())};
  var breaks = (rule, kind, role, props) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.tags && !rule.tags.includes(kind) || rule.role && !rule.role.includes(role) || rule.with?.some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !present(props[name2])}) || rule.not && Object.keys(rule.not).some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rule.not[name2].includes(props[name2])}) || rule.any?.every((alternative) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return breaks(alternative, kind, role, props)}) || rule.without?.some((name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return present(props[name2])})};
  var propRuleOrder = new Map(Object.keys(authoringRules.prop).map((name2, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [name2, index]}));
  function authoredRules(tag, props, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof tag !== "string" || !has(elements, tag)) return;
    const kind = tag;
    const run = has(authoringRules.run, kind) ? authoringRules.run[kind] : void 0;
    if (run) {
      for (const key in props)
        {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[key] !== void 0 && common2.has(key) && !run.includes(key)) throw Error(`VIEW_PROP: <${tag}> is a run of its <text>; put ${key} on the <text>`);}
    }
    const only = authoringRules.elementRole[kind];
    const role = props.role ?? only?.implied;
    if (props.role !== void 0) {
      for (const rule of has(authoringRules.role, role) ? authoringRules.role[role] : [])
        {if(__lx_load(__lx_abort,0))throw __lx_abort;if (breaks(rule, kind, role, props)) throw Error(`VIEW_PROP: ${rule.error}`);}
      if (only && !only.roles.includes(props.role)) throw Error(`VIEW_PROP: ${only.error}`);
    }
    let named6 = null;
    for (const name2 in props) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (props[name2] !== void 0 && propRuleOrder.has(name2)) (named6 ?? (named6 = [])).push(name2);}
    if (named6 === null) return;
    if (named6.length > 1) named6.sort((a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return propRuleOrder.get(a) - propRuleOrder.get(b)});
    for (const name2 of named6) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = props[name2];
      for (const rule of authoringRules.prop[name2])
        {if(__lx_load(__lx_abort,0))throw __lx_abort;if ((!rule.on || rule.on.includes(kind)) && (!("value" in rule) || rule.value === value) && breaks(rule, kind, role, props)) throw Error(`VIEW_PROP: ${rule.error}`);}
    }
  }
  var overText = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return text.length * 3 > limits.textBytes && utf8Bytes(text, Infinity) > limits.textBytes};
  var textTooLong = (tag) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Error(`VIEW_TEXT: <${tag}> holds more than ${limits.textBytes / 1024} KiB of text; split it across several <text> elements, or show a long transcript as a <List> of rows`)};
  function semantics(tag, props, wire, parent) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { role, ariaLevel, ariaHidden, ariaLive } = props;
    if (role !== void 0) {
      if (!fieldOptions.role.includes(role)) throw Error(`VIEW_PROP: role must be one of ${fieldOptions.role.join(", ")}`);
      if (tag !== "dialog") wire("role", role);
    }
    if (props.ariaModal !== void 0) {
      if (typeof props.ariaModal !== "boolean") throw Error("VIEW_PROP: aria-modal is a boolean");
      if (tag !== "dialog" && props.ariaModal) wire("modal", 1);
    }
    progressValues(role, props, wire, tag);
    const idOf = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const value = props[name2];
      if (typeof value !== "string" || !value.length || value.length > 256 || /\s/.test(value)) throw Error(`VIEW_ID: ${name2} names an element id`);
      return value;
    };
    if (props["aria-activedescendant"] !== void 0) {
      wire("ariaActiveDescendant", idOf("aria-activedescendant"));
    }
    if (props["aria-controls"] !== void 0 || props["aria-autocomplete"] !== void 0) {
      if (props["aria-controls"] !== void 0) {
        const ids2 = typeof props["aria-controls"] === "string" ? props["aria-controls"].trim().split(/\s+/) : [];
        if (!ids2.length || ids2.length > 8 || ids2.some((id) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !id || id.length > 256})) throw Error("VIEW_ID: aria-controls lists 1..8 element ids");
        wire("ariaControls", ids2.join(" "));
      }
      if (props["aria-autocomplete"] !== void 0) {
        if (!["list", "none"].includes(props["aria-autocomplete"])) throw Error('VIEW_PROP: aria-autocomplete is "list" or "none"');
        wire("ariaAutocomplete", props["aria-autocomplete"]);
      }
    }
    const current3 = props["aria-current"];
    if (current3 !== void 0 && current3 !== false) {
      if (current3 !== true && (current3 === "true" || !fieldOptions.ariaCurrent.includes(current3))) throw Error('VIEW_PROP: aria-current is "page", "step", "location", "date" or a boolean');
      wire("ariaCurrent", String(current3));
    }
    const sort = props["aria-sort"];
    if (sort !== void 0) {
      if (!fieldOptions.ariaSort.includes(sort)) throw Error('VIEW_PROP: aria-sort is "ascending" or "descending"; leave it out while unsorted');
      wire("ariaSort", sort);
    }
    if (props.ariaDisabled !== void 0) {
      if (typeof props.ariaDisabled !== "boolean") throw Error("VIEW_PROP: aria-disabled is a boolean");
      if (props.ariaDisabled) wire("ariaDisabled", 1);
    }
    if (ariaLevel !== void 0 && role === "heading") {
      if (!Number.isInteger(ariaLevel) || ariaLevel < 1 || ariaLevel > 6) throw Error("VIEW_PROP: a heading's aria-level is an integer 1..6");
      wire("headingLevel", ariaLevel);
    } else if (ariaLevel !== void 0) {
      if (role !== "treeitem" && role !== "row" || role === "row" && !parent.inGrid) throw Error(`VIEW_PROP: ${authoringRules.prop["aria-level"][0].error}`);
      if (!Number.isInteger(ariaLevel) || ariaLevel < 1 || ariaLevel > 32) throw Error("VIEW_PROP: a tree item's or row's aria-level is an integer 1..32");
      wire("ariaLevel", ariaLevel);
    }
    if (props.tabIndex !== void 0) {
      if (props.tabIndex !== -1) throw Error("VIEW_PROP: tabIndex must be -1");
      wire("tabIndex", -1);
    }
    if (ariaHidden !== void 0) {
      if (typeof ariaHidden !== "boolean") throw Error("VIEW_PROP: aria-hidden must be boolean");
      if (ariaHidden) wire("ariaHidden", 1);
    }
    if (ariaLive !== void 0) {
      if (!fieldOptions.ariaLive.includes(ariaLive)) throw Error("VIEW_PROP: aria-live must be off, polite or assertive");
      wire("ariaLive", ariaLive);
    }
    const { accessibilityState: state2 } = props;
    if (state2 !== void 0) {
      if (!state2 || typeof state2 !== "object" || Array.isArray(state2)) throw Error("VIEW_PROP: accessibilityState must be an object");
      for (const [name2, value] of Object.entries(state2)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!has(semanticStates, name2)) throw Error(`VIEW_PROP: accessibilityState.${name2}; known: ${Object.keys(semanticStates).join(", ")}`);
        if (value === void 0) continue;
        if (name2 === "checked" && value === "mixed") {
          wire(semanticStates[name2], 0);
          wire("mixed", 1);
          continue;
        }
        if (typeof value !== "boolean") throw Error(`VIEW_PROP: aria-${name2} must be boolean`);
        wire(semanticStates[name2], +value);
      }
    }
    if (["view", "page", "text", "dialog", "popover", "list"].includes(tag) && props.ariaLabel !== void 0) {
      label(props.ariaLabel, "VIEW_PROP");
      wire("ariaLabel", props.ariaLabel);
    }
  }
  var dragPoint = /^-?\d+(\.\d+)?%$/;
  function dragElement(tag, props, wire, on, release2, key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { drag: axis, dragSnapPoints: points = [0], snapBind: cell, snapIndex, onSnapIndexChange, onDragStart, onDragEnd } = props;
    if (axis !== "x" && axis !== "y") throw Error('VIEW_PROP: drag is "x" or "y"');
    if (!Array.isArray(points) || !points.length || points.length > limits.dragSnapPoints || points.some((point) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof point === "number" ? !Number.isFinite(point) || Math.abs(point) > limits.styleNumber : typeof point !== "string" || !dragPoint.test(point) || Math.abs(parseFloat(point)) > 1e3}))
      throw Error(`VIEW_PROP: dragSnapPoints are 1..${limits.dragSnapPoints} offsets in px or %`);
    if (tag !== "dialog" && tag !== "button" && !props.ariaLabel)
      throw Error("VIEW_A11Y: an element with drag needs aria-label, so assistive tech can move it");
    for (const [name2, value] of [["onDragStart", onDragStart], ["onDragEnd", onDragEnd], ["onSnapIndexChange", onSnapIndexChange]])
      {if(__lx_load(__lx_abort,0))throw __lx_abort;if (value !== void 0 && typeof value !== "function") throw Error(`VIEW_PROP: ${name2}`);}
    let index = 0;
    if (cell !== void 0) {
      const bound = cellOf(cell);
      if (!bound || render.candidate.locals.get(bound.key) !== bound.cell || typeof cell.value !== "number")
        throw Error("VIEW_PROP: bind on a drag element takes a mounted number useLocal cell");
      index = cell.value;
    } else if (snapIndex !== void 0) index = snapIndex;
    if (!Number.isInteger(index) || index < 0 || index >= points.length) throw Error("VIEW_PROP: the bound snap index is out of range");
    const sent3 = cell === void 0 && snapIndex !== void 0 ? controlledSnap(key, index) : index;
    wire("drag", { axis, points, index: sent3, ...release2 ? { release: release2 } : {} });
    const close2 = props[dragClose];
    on("onDragEvent", (payload2, timeStamp) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const event = JSON.parse(payload2);
      if (event.phase === "start") onDragStart?.(Object.freeze({ timeStamp }));
      else if (event.phase === "end") onDragEnd?.(Object.freeze({ index: event.index, velocity: event.velocity, timeStamp }));
      else if (event.phase === "settle" && Number.isInteger(event.index) && event.index >= 0 && event.index < points.length) {
        if (cell !== void 0 && cell.value !== event.index) cell.set(event.index);
        else if (snapIndex !== void 0) {
          snapSettled(key, event.index, index, onSnapIndexChange && event.index !== index ? () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return onSnapIndexChange(event.index)} : void 0);
        } else if (onSnapIndexChange && event.index !== index) onSnapIndexChange(event.index);
        if (event.hidden === true) close2?.("drag");
      }
    }, "text");
  }
  function selectOptions(props) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!Array.isArray(props.options) || !props.options.length || props.options.length > limits.selectOptions) throw Error(`VIEW_SELECT: expected 1..${limits.selectOptions} options`);
    const values = /* @__PURE__ */ new Set(), ended = /* @__PURE__ */ new Set();
    let current3;
    return props.options.map((option2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!option2 || typeof option2 !== "object" || Object.keys(option2).some((k) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !["value", "label", "disabled", "data-testid", "group"].includes(k)}) || typeof option2.value !== "string" || !option2.value.length || option2.value.length > 256 || values.has(option2.value) || typeof option2.label !== "string" || !validInputText(option2.label) || option2.disabled !== void 0 && typeof option2.disabled !== "boolean" || // The picker names the group by it, as an `aria-label`.
      option2.group !== void 0 && (typeof option2.group !== "string" || !option2.group.trim() || utf8Bytes(option2.group, 1025) > 1024 || option2.group.includes("\0")))
        throw Error("VIEW_SELECT: invalid or duplicate option");
      if (option2.group !== current3) {
        if (current3 !== void 0) ended.add(current3);
        if (ended.has(option2.group)) throw Error(`VIEW_SELECT: the options of group "${option2.group}" sit next to each other`);
        current3 = option2.group;
      }
      values.add(option2.value);
      const out = { value: option2.value, label: option2.label };
      if (option2.disabled) out.disabled = true;
      if (option2.group !== void 0) out.group = option2.group;
      return out;
    });
  }
  function reusableRows(old, props, rowEnv, direction) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const source3 = props.row?.__lxRows, before = old?.rowSource;
    if (!source3 || !before || before.site !== source3.site || before.height !== source3.height || old.rowEnv !== rowEnv || old.direction !== direction || !old.pure?.size) return null;
    const same6 = before.items === source3.items;
    const rows = /* @__PURE__ */ new Map();
    const recount = old.count !== props.count;
    for (const i of old.pure) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!old.cache.has(i) || i >= props.count || recount && (i === old.count - 1 || i === props.count - 1)) continue;
      const item = source3.items[i];
      if (same6 || item === before.items[i] && isFrozen(item)) rows.set(i, old.cache.get(i));
    }
    return rows.size ? { rows, typography: old.typography } : null;
  }
  function listState(props, identity2, direction, contexts2, refCell) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const old = page.committed?.lists.get(identity2);
    const rowSource = props.row?.__lxRows, rowEnv = rowSource ? JSON.stringify(envOf(render.view) ?? null) : void 0;
    if (rowSource) {
      noteViewportRead();
      noteEnv("*");
    }
    const prop = props.anchor === void 0 ? null : JSON.stringify(props.anchor);
    const request = scrollRequest(refCell, !old);
    let wire = old ? old.wire : props.anchor, scrollSeq2 = old?.scrollSeq ?? 0, requested = old?.requested ?? false;
    const fresh2 = request?.seq > scrollSeq2;
    if (fresh2) scrollSeq2 = request.seq;
    if (fresh2 && props.count > 0) {
      wire = {
        index: Math.min(request.index, props.count - 1),
        align: request.align,
        seq: request.seq,
        ...request.durationMs ? { durationMs: request.durationMs } : {}
      };
      requested = true;
    } else if (old && prop !== old.prop) [wire, requested] = [props.anchor, false];
    if (requested && wire.index >= props.count) [wire, requested] = [void 0, false];
    const anchor = wire === void 0 ? null : JSON.stringify(wire);
    const positions2 = props.itemKeys && old?.states?.size ? keyPositions(props.itemKeys) : null;
    const states3 = positions2 ? new Map([...old?.states ?? []].flatMap(([, state2]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return positions2.has(state2.key) ? [[positions2.get(state2.key), state2]] : []})) : new Map([...old?.states ?? []].filter(([i]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return i < props.count}));
    const anchorChanged = Boolean(old && old.count === props.count && anchor !== null && anchor !== old.anchor);
    if (anchorChanged && !wire.durationMs) render.candidate?.movedAnchors?.set(identity2, anchor);
    return {
      count: props.count,
      previousCount: old?.count ?? props.count,
      prop,
      wire,
      scrollSeq: scrollSeq2,
      requested,
      anchor,
      anchorChanged,
      // After a hot swap no row built by the old module stands in for one.
      anchorCache: page.swap === null ? old?.cache ?? null : null,
      states: states3,
      cache: /* @__PURE__ */ new Map(),
      pure: /* @__PURE__ */ new Set(),
      reusable: page.swap === null ? reusableRows(old, props, rowEnv, direction) : null,
      rowSource,
      rowEnv,
      direction,
      contexts: contexts2,
      window: old?.window ? { ...old.window, start: Math.min(old.window.start, props.count), end: Math.min(old.window.end, props.count) } : null
    };
  }

  // src/runtime/frames.js
  var pending2 = [];
  var waiting2 = /* @__PURE__ */ new Map();
  var nextToken2 = 1;
  var LONGEST_MS = 6e4;
  function measureFrames(ms) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof ms !== "number" || !Number.isFinite(ms) || ms <= 0 || ms > LONGEST_MS) {
      return Promise.reject(new RangeError(`VIEW_PROP: measureFrames takes 1\u2013${LONGEST_MS} ms`));
    }
    const token2 = nextToken2++;
    pending2.push([token2, Math.round(ms)]);
    mark(MEASURES);
    return new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return waiting2.set(token2, resolve)});
  }
  function takeFrameMeasures() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const result2 = pending2;
    pending2 = [];
    unmark(MEASURES);
    return JSON.stringify(result2);
  }
  function frameMeasured(token2, stats) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const resolve = waiting2.get(token2);
    if (!resolve) return false;
    waiting2.delete(token2);
    resolve(stats);
    return true;
  }
  function resetFrameMeasures() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    pending2 = [];
    waiting2 = /* @__PURE__ */ new Map();
  }

  // ../node_modules/@lingxia/logic/dist/time.js
  var DAY_MS = 864e5;
  var WEEKDAYS = { Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6, Sun: 7 };
  var formatters2 = /* @__PURE__ */ new Map();
  function formatter2(timeZone) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let found = formatters2.get(timeZone);
    if (found)
      return found;
    if (typeof Intl === "undefined" || typeof Intl.DateTimeFormat?.prototype?.formatToParts !== "function") {
      throw new LxError("Intl.DateTimeFormat with time zones is not available in this engine", { code: "E_NOT_SUPPORTED" });
    }
    try {
      found = new Intl.DateTimeFormat("en-US", {
        timeZone,
        hourCycle: "h23",
        weekday: "short",
        year: "numeric",
        month: "numeric",
        day: "numeric",
        hour: "numeric",
        minute: "numeric",
        second: "numeric"
      });
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return null;
    }
    formatters2.set(timeZone, found);
    return found;
  }
  function invalid5(argument, expected, got) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return new LxError(`${argument}: expected ${expected}, got ${JSON.stringify(got)}`, {
      code: "E_INVALID_ARG",
      data: { argument, expected, got }
    });
  }
  function zone2(options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const timeZone = options3?.timeZone;
    const found = typeof timeZone === "string" ? formatter2(timeZone) : null;
    if (!found)
      throw invalid5("timeZone", "an IANA time zone name", timeZone);
    return found;
  }
  function read(ms, format) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const field2 = {};
    for (const part of format.formatToParts(ms))
      {if(__lx_load(__lx_abort,0))throw __lx_abort;field2[part.type] = part.value;}
    const year = Number(field2.year), month = Number(field2.month), day = Number(field2.day);
    const hour = Number(field2.hour) % 24, minute = Number(field2.minute), second = Number(field2.second);
    return {
      year,
      month,
      day,
      hour,
      minute,
      second,
      dayOfWeek: WEEKDAYS[field2.weekday],
      minuteOfDay: hour * 60 + minute,
      dayNumber: Math.floor(Date.UTC(year, month - 1, day) / DAY_MS)
    };
  }
  function dateParts(at, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const format = zone2(options3);
    const ms = at instanceof Date ? at.getTime() : at;
    if (typeof ms !== "number" || !Number.isFinite(ms))
      throw invalid5("at", "a Date or epoch milliseconds", at);
    return read(ms, format);
  }

  // src/runtime/picker.js
  var type = Object.fromEntries(["xs", "sm", "base", "lg"].map((step2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return [step2, [scales.findIndex((scale) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return scale.name === `text.${step2}`}), 1, 0]]}));
  var picker = null;
  var results = [];
  var nextKey = 1;
  var fixedToday = null;
  var wallNow = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const view2 = render.active ? render.view : page.committed?.view;
    try {
      return dateParts(Date.now(), { timeZone: envOf(view2)?.timeZone || "UTC" });
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return dateParts(Date.now(), { timeZone: "UTC" });
    }
  };
  var today = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (fixedToday) return fixedToday;
    const { year, month, day } = wallNow();
    return { year, month, day };
  };
  var nearest2 = (values, target) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return values.reduce((best, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Math.abs(value - target) < Math.abs(best - target) ? value : best}, values[0])};
  var snappedNow = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const now3 = wallNow();
    const hour = now3.hour;
    const minute = nearest2(picker.minutes, now3.minute);
    return picker.seconds ? { hour, minute, second: nearest2(picker.seconds, now3.second) } : { hour, minute };
  };
  function openPicker({ identity: identity2, kind, value, min, max, step: step2, today: day, options: options3, selected, label: label2, anchorWidth, disabledDays } = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof identity2 !== "string" || !["date", "time", "select"].includes(kind)) return false;
    fixedToday = parseDate(day);
    const key = nextKey++;
    if (kind === "select") {
      const list2 = Array.isArray(options3) ? options3.slice(0, 1024).map((option2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({
        value: String(option2.value),
        label: String(option2.label),
        enabled: option2.enabled !== false,
        group: typeof option2.group === "string" ? option2.group : void 0
      })}) : [];
      if (!list2.length) return false;
      const chosen = Number.isInteger(selected) && list2[selected] ? selected : -1;
      const width = Number.isFinite(anchorWidth) ? Math.min(Math.max(anchorWidth, 0), 360) : 0;
      picker = {
        kind,
        key,
        identity: identity2,
        options: list2,
        selected: chosen,
        pick: chosen,
        focus: chosen >= 0 ? chosen : list2.findIndex((o) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return o.enabled}),
        label: typeof label2 === "string" ? label2 : "",
        typed: "",
        typedAt: 0,
        width
      };
      return true;
    }
    if (kind === "date") {
      const low = parseDate(min), high = parseDate(max);
      picker = {
        kind,
        key,
        identity: identity2,
        min: low,
        max: high,
        value: parseDate(value),
        pick: parseDate(value),
        keyed: false,
        typed: "",
        typedAt: 0,
        focus: clampDate(parseDate(value) ?? today(), low, high),
        weekdays: new Set(Array.isArray(disabledDays?.weekdays) ? disabledDays.weekdays : []),
        dates: new Set(Array.isArray(disabledDays?.dates) ? disabledDays.dates : [])
      };
    } else {
      const seconds = secondValues(Number(step2));
      const { hour, minute, second } = parseTime(value) ?? { hour: 9, minute: 0 };
      picker = {
        kind,
        key,
        identity: identity2,
        step: Number(step2),
        minutes: minuteValues(Number(step2)),
        seconds,
        value: seconds ? { hour, minute, second: second ?? 0 } : { hour, minute },
        min: parseTime(min),
        max: parseTime(max)
      };
      if (!timeAllowed(picker.value)) picker.value = firstAllowed(picker.value) ?? picker.value;
    }
    return true;
  }
  var daySeconds = ({ hour, minute, second = 0 }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hour * 3600 + minute * 60 + second};
  var dayAllowed = (date) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return within(date, picker.min, picker.max) && !picker.dates.has(iso2(date)) && !picker.weekdays.has(weekday(date.year, date.month, date.day) || 7)};
  function typedDate(digits, language) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let order;
    try {
      order = new Intl.DateTimeFormat(normalizeLocale(language), { year: "numeric", month: "2-digit", day: "2-digit", timeZone: "UTC", calendar: "gregory" }).formatToParts(new Date(Date.UTC(2e3, 0, 1))).map((part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return part.type}).filter((type2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return type2 === "year" || type2 === "month" || type2 === "day"});
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      order = ["year", "month", "day"];
    }
    if (order.length !== 3) order = ["year", "month", "day"];
    const parts2 = {};
    let at = 0;
    for (const type2 of order) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const width = type2 === "year" ? 4 : 2;
      parts2[type2] = Number(digits.slice(at, at + width));
      at += width;
    }
    const date = { year: parts2.year, month: parts2.month, day: parts2.day };
    return parseDate(iso2(date)) && date.year > 0 ? date : null;
  }
  function timeAllowed(time2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { min, max } = picker;
    if (!min && !max) return true;
    const at = daySeconds(time2), low = min ? daySeconds(min) : 0, high = max ? daySeconds(max) : 86399;
    return low <= high ? at >= low && at <= high : at >= low || at <= high;
  }
  var hourTimes = (hour) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return picker.minutes.flatMap((minute) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return picker.seconds ? picker.seconds.map((second) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ({ hour, minute, second })}) : [{ hour, minute }]})};
  function firstAllowed(from) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (let offset = 0; offset < 25; offset++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const hour = (from.hour + offset) % 24;
      const found = hourTimes(hour).find((time2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (offset > 0 || daySeconds(time2) >= daySeconds(from)) && timeAllowed(time2)});
      if (found) return found;
    }
    return null;
  }
  var hourAllowed = (hour) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hourTimes(hour).some(timeAllowed)};
  var hasPicker = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return picker !== null};
  var pickerIdentity = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return picker?.identity ?? null};
  function settle4(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!picker) return;
    results.push({ identity: picker.identity, value });
    mark(PICKER);
    picker = null;
  }
  function closePicker() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    picker = null;
  }
  function takePickerResults() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = results;
    results = [];
    unmark(PICKER);
    return JSON.stringify(out);
  }
  function settleSelect(index) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const option2 = picker.options[index];
    if (!option2?.enabled) return;
    results.push({ identity: picker.identity, value: option2.value, index });
    mark(PICKER);
    picker = null;
  }
  function selectKey(key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { options: options3 } = picker;
    const step2 = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[key];
    if (step2 !== void 0) {
      let next = picker.focus;
      for (let moved = 0; moved < Math.abs(step2); moved++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        let probe = next;
        do
          {if(__lx_load(__lx_abort,0))throw __lx_abort;probe += Math.sign(step2);}
        while (probe >= 0 && probe < options3.length && !options3[probe].enabled);
        if (probe < 0 || probe >= options3.length) break;
        next = probe;
      }
      picker.focus = next;
      return true;
    }
    if (key === "Enter") {
      settleSelect(picker.focus);
      return true;
    }
    if (key.length === 1) {
      const now3 = Date.now();
      picker.typed = (now3 - picker.typedAt < 1e3 ? picker.typed : "") + key.toLowerCase();
      picker.typedAt = now3;
      const found = options3.findIndex((o) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return o.enabled && o.label.toLowerCase().startsWith(picker.typed)});
      if (found >= 0) picker.focus = found;
      return true;
    }
    return false;
  }
  function pickerKey(key, rtl = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!picker) return false;
    if (key === "Escape") {
      settle4(null);
      return true;
    }
    if (picker.kind === "select") return selectKey(key);
    if (picker.kind === "date") {
      if (key === "Enter") {
        if (dayAllowed(picker.focus)) settle4(iso2(picker.focus));
        return true;
      }
      if (/^[0-9]$/.test(key)) {
        const now3 = Date.now();
        picker.typed = (now3 - picker.typedAt < 1e3 ? picker.typed : "") + key;
        picker.typedAt = now3;
        if (picker.typed.length < 8) return true;
        const date = typedDate(picker.typed, envOf(render.active ? render.view : page.committed?.view)?.language);
        picker.typed = "";
        if (date && within(date, picker.min, picker.max)) {
          picker.focus = date;
          picker.keyed = true;
        }
        return true;
      }
      picker.typed = "";
      const moved = moveDate(picker.focus, key, rtl);
      if (!moved) return false;
      picker.focus = clampDate(moved, picker.min, picker.max);
      picker.keyed = true;
      return true;
    }
    if (key === "Enter") {
      if (timeAllowed(picker.value)) settle4(timeIso(picker.value));
      return true;
    }
    if (/^[0-9]$/.test(key)) {
      const width = picker.seconds ? 6 : 4;
      picker.typed = ((picker.typed ?? "") + key).slice(-width);
      const digits = picker.typed.padStart(width, "0");
      const hour2 = Number(digits.slice(0, 2)), minute2 = Number(digits.slice(2, 4)), second = Number(digits.slice(4) || 0);
      if (hour2 < 24 && minute2 < 60 && second < 60) picker.value = picker.seconds ? { hour: hour2, minute: minute2, second } : { hour: hour2, minute: minute2 };
      return true;
    }
    const delta = { ArrowUp: -1, ArrowDown: 1 }[key];
    if (delta === void 0) return false;
    const { minutes } = picker;
    let { hour, minute } = picker.value;
    const index = Math.max(0, minutes.indexOf(minute)) + delta;
    if (index < 0) {
      hour = (hour + 23) % 24;
      minute = minutes.at(-1);
    } else if (index >= minutes.length) {
      hour = (hour + 1) % 24;
      minute = minutes[0];
    } else minute = minutes[index];
    picker.value = minuteTime(hour, minute) ?? picker.value;
    return true;
  }
  function minuteTime(hour, minute) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!picker.seconds) return timeAllowed({ hour, minute }) ? { hour, minute } : null;
    const kept2 = { hour, minute, second: picker.value.second };
    if (timeAllowed(kept2)) return kept2;
    const second = picker.seconds.find((value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return timeAllowed({ hour, minute, second: value })});
    return second === void 0 ? null : { hour, minute, second };
  }
  function dateBody(words3, env, titled) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { focus, value, min, max } = picker;
    const first = env?.firstWeekday ?? 7, now3 = today();
    const shift = (months) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      picker.focus = clampDate(addMonths(picker.focus, months), min, max);
    };
    const iconButton = (testId, label2, d, months) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h(
      "button",
      {
        "data-testid": testId,
        "aria-label": label2,
        onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return shift(months)},
        style: { width: 36, height: 36, borderRadius: 18, alignItems: "center", justifyContent: "center", color: "text" }
      },
      h("vector", {
        "aria-hidden": true,
        paths: [{ d, fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" }],
        style: { width: 20, height: 20 }
      })
    )};
    const title = words3.title(words3.months[focus.month - 1], focus.year);
    const cells2 = monthGrid(focus, first);
    const rows = Array.from({ length: 6 }, (_, week) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return cells2.slice(week * 7, week * 7 + 7)});
    const cell = ({ date, inMonth }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const id = iso2(date), enabled2 = dayAllowed(date);
      const selected = titled ? value && compare(date, value) === 0 : picker.pick !== null && compare(date, picker.pick) === 0;
      const focused = (titled || picker.keyed) && compare(date, focus) === 0, isToday = compare(date, now3) === 0;
      const name2 = words3.full(date.day, words3.months[date.month - 1], date.year, words3.longDays[weekday(date.year, date.month, date.day)]);
      return h(
        "button",
        {
          key: id,
          "data-testid": `lx-picker-day-${id}`,
          role: "gridcell",
          "aria-label": name2,
          "aria-selected": Boolean(selected),
          disabled: !enabled2,
          onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
            if (!enabled2) return;
            if (titled) settle4(id);
            else picker.pick = picker.focus = date;
          },
          style: {
            width: 36,
            height: 36,
            borderRadius: 18,
            alignItems: "center",
            justifyContent: "center",
            backgroundColor: selected ? "accent-solid" : focused ? "surface-sunken" : "transparent",
            borderWidth: isToday && !selected ? 1 : 0,
            borderColor: "accent",
            color: selected ? "on-accent-solid" : !inMonth || !enabled2 ? "text-faint" : "text",
            fontSize: type.base,
            fontWeight: selected || isToday ? 600 : 400
          }
        },
        String(date.day)
      );
    };
    return h(
      "view",
      { style: { gap: 8, alignSelf: "center" } },
      h(
        "view",
        { style: { flexDirection: "row", alignItems: "center", gap: 4, justifyContent: titled ? "start" : "space-between" } },
        titled && h("text", { "data-testid": "lx-picker-title", "aria-live": "polite", style: { flexGrow: 1, fontSize: type.lg, fontWeight: 600, color: "text", paddingLeft: 8 } }, title),
        iconButton("lx-picker-previous", words3.previous, "M12.5 4l-6 6 6 6", -1),
        iconButton("lx-picker-next", words3.next, "M7.5 4l6 6-6 6", 1)
      ),
      h(
        "view",
        { role: "grid", "aria-label": title, style: { gap: 2 } },
        h("view", { "aria-hidden": true, style: { flexDirection: "row", gap: 2 } }, ...weekdayOrder(first).map((day) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("text", {
          key: `w${day}`,
          style: { width: 36, textAlign: "center", fontSize: type.xs, color: "text-muted" }
        }, words3.days[day])})),
        ...rows.map((week, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("view", { key: `r${index}`, style: { flexDirection: "row", gap: 2 } }, ...week.map(cell))})
      )
    );
  }
  var ROW = 40;
  var VISIBLE = 5;
  function timeColumn(testId, label2, values, selected, format, choose, cyclic = false, enabled2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return true}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const copies = cyclic ? 3 : 1, middle = cyclic ? 1 : 0;
    const index = middle * values.length + Math.max(0, values.indexOf(selected));
    const pad2 = cyclic ? 0 : ROW * Math.floor(VISIBLE / 2);
    const offset = cyclic ? Math.floor(VISIBLE / 2) : 0;
    return h(
      "view",
      { "data-testid": testId, role: "listbox", "aria-label": label2, style: { width: 64 } },
      h(listTag, {
        count: values.length * copies,
        itemKeys: Array.from({ length: values.length * copies }, (_, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return `${Math.floor(i / values.length)}:${values[i % values.length]}`}),
        height: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return ROW},
        anchor: { index: Math.max(0, index - offset), align: "start", seq: index },
        style: { height: ROW * VISIBLE, paddingTop: pad2, paddingBottom: pad2, scrollSnapType: "y" },
        row: (i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const value = values[i % values.length], copy2 = Math.floor(i / values.length), on = value === selected, live3 = enabled2(value);
          const id = copy2 === middle ? `${testId}-${value}` : `${testId}-${value}-${copy2}`;
          return h("button", {
            key: `${copy2}:${value}`,
            "data-testid": id,
            role: "option",
            "aria-selected": on && copy2 === middle,
            "aria-hidden": copy2 !== middle,
            disabled: !live3,
            onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
              haptics();
              choose(value);
            },
            style: {
              height: ROW,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: 8,
              scrollSnapAlign: "center",
              backgroundColor: on ? "accent/12" : "transparent",
              color: on ? "accent" : live3 ? "text" : "text-faint",
              fontSize: type.lg,
              fontWeight: on ? 600 : 400,
              fontVariantNumeric: "tabular-nums"
            }
          }, format(value));
        }
      })
    );
  }
  function timeBody(words3, env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const cycle = env?.hourCycle === "h12" ? "h12" : "h23";
    const { hour, minute, second } = picker.value;
    const two = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return String(value).padStart(2, "0")};
    const set = (next) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const wanted = { ...picker.value, ...next };
      picker.value = timeAllowed(wanted) ? wanted : "second" in next ? picker.value : "minute" in next ? minuteTime(wanted.hour, wanted.minute) ?? picker.value : hourTimes(wanted.hour).find(timeAllowed) ?? picker.value;
      picker.typed = "";
    };
    const hour12 = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value % 12 + (hour >= 12 ? 12 : 0)};
    const columns = [
      timeColumn(
        "lx-picker-hour",
        words3.hour,
        hourValues(cycle),
        cycle === "h12" ? hour % 12 || 12 : hour,
        cycle === "h12" ? String : two,
        (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return set({ hour: cycle === "h12" ? hour12(value) : value })},
        true,
        (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return hourAllowed(cycle === "h12" ? hour12(value) : value)}
      ),
      timeColumn(
        "lx-picker-minute",
        words3.minute,
        picker.minutes,
        minute,
        two,
        (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return set({ minute: value })},
        true,
        (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return minuteTime(hour, value) !== null}
      )
    ];
    if (picker.seconds) columns.push(timeColumn(
      "lx-picker-second",
      words3.second,
      picker.seconds,
      second,
      two,
      (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return set({ second: value })},
      true,
      (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return timeAllowed({ hour, minute, second: value })}
    ));
    const halfHours = (period) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Array.from({ length: 12 }, (_, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return index + (period === "pm" ? 12 : 0)})};
    if (cycle === "h12") columns[words3.periodFirst ? "unshift" : "push"](timeColumn(
      "lx-picker-period",
      words3.period,
      ["am", "pm"],
      hour >= 12 ? "pm" : "am",
      (period) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return words3[period]},
      (period) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const moved = hour % 12 + (period === "pm" ? 12 : 0);
        set({ hour: hourAllowed(moved) ? moved : halfHours(period).find(hourAllowed) ?? moved });
      },
      false,
      (period) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return halfHours(period).some(hourAllowed)}
    ));
    return h("view", { style: { flexDirection: "row", gap: 8, justifyContent: "center" } }, ...columns);
  }
  function selectBody(touch2, words3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { options: options3, focus } = picker;
    const selected = touch2 ? picker.pick : picker.selected;
    const check2 = "M4 10.5l4 4 8-9";
    const row = (option2, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h(
      "button",
      {
        key: `o${index}`,
        "data-testid": `lx-picker-option-${index}`,
        role: "option",
        "aria-selected": index === selected,
        disabled: !option2.enabled,
        onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (touch2) picker.pick = picker.focus = index;
          else settleSelect(index);
        },
        style: {
          flexDirection: "row",
          alignItems: "center",
          gap: 8,
          minHeight: 36,
          paddingLeft: 12,
          paddingRight: 10,
          borderRadius: 8,
          backgroundColor: index === focus ? "surface-sunken" : "transparent",
          color: option2.enabled ? "text" : "text-faint",
          fontSize: type.base
        }
      },
      h("text", { style: { flexGrow: 1, textAlign: "start" } }, option2.label),
      index === selected ? h("vector", { "aria-hidden": true, paths: [{
        d: check2,
        fill: "none",
        stroke: "currentColor",
        strokeWidth: 2,
        strokeLinecap: "round",
        strokeLinejoin: "round"
      }], style: { width: 18, height: 18, color: "accent" } }) : h("view", { style: { width: 18, height: 18 } })
    )};
    const runs = [];
    options3.forEach((option2, index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const last2 = runs.at(-1);
      if (last2 && last2.group === option2.group) last2.rows.push(row(option2, index));
      else runs.push({ group: option2.group, rows: [row(option2, index)] });
    });
    return h(
      "view",
      { role: "listbox", "aria-label": picker.label || words3.options, style: { gap: 2, minWidth: Math.max(160, picker.width - 24) } },
      ...runs.flatMap(({ group, rows }, at) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return group === void 0 ? at ? [h("view", {
        key: `r${at}`,
        "aria-hidden": true,
        style: { height: 1, marginTop: 4, marginBottom: 4, marginLeft: 12, marginRight: 10, backgroundColor: "line" }
      }), ...rows] : rows : [
        h(
          "view",
          { key: `g${at}`, role: "group", "aria-label": group, style: { gap: 2 } },
          h("text", { "aria-hidden": true, style: {
            paddingLeft: 12,
            paddingRight: 10,
            paddingTop: at ? 8 : 4,
            paddingBottom: 2,
            color: "text-muted",
            fontSize: type.sm,
            fontWeight: 600
          } }, group),
          ...rows
        )
      ]})
    );
  }
  var pickerAnchor = (env) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return picker && (env?.pointer ?? "coarse") !== "coarse" ? picker.identity : null};
  var sheetStyle = ({ borderRadius, ...rest }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return rest};
  var clock4 = (time2, words3, env) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return clockText(time2, words3, env?.hourCycle)};
  function pickerNode(env) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!picker) return null;
    const words3 = wordsFor(env?.language);
    const touch2 = (env?.pointer ?? "coarse") === "coarse";
    const body = picker.kind === "date" ? dateBody(words3, env, !touch2) : picker.kind === "time" ? timeBody(words3, env) : selectBody(touch2, words3);
    const unpicked = picker.kind === "date" ? picker.pick === null || !dayAllowed(picker.pick) : picker.kind === "time" && !timeAllowed(picker.value);
    const commit2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return unpicked ? void 0 : picker.kind === "date" ? settle4(iso2(picker.pick)) : picker.kind === "time" ? settle4(timeIso(picker.value)) : picker.pick >= 0 ? settleSelect(picker.pick) : settle4(null)};
    const cancel = (style2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("button", { "data-testid": "lx-picker-cancel", onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return settle4(null)}, style: style2 }, words3.cancel)};
    const done = (style2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("button", {
      "data-testid": "lx-picker-done",
      onClick: commit2,
      disabled: unpicked,
      style: unpicked ? { ...style2, color: "text-faint" } : style2
    }, words3.done)};
    const monthTitle = picker.kind === "date" && words3.title(words3.months[picker.focus.month - 1], picker.focus.year);
    const text = { paddingTop: 8, paddingBottom: 8, paddingLeft: 4, paddingRight: 4, fontSize: type.lg, backgroundColor: "transparent" };
    const toolbar = touch2 && h(
      "view",
      { style: { flexDirection: "row", alignItems: "center", gap: 8 } },
      cancel({ ...text, color: "text-muted" }),
      h(
        "text",
        {
          "data-testid": "lx-picker-title",
          "aria-live": "polite",
          style: { flexGrow: 1, flexBasis: 0, minWidth: 0, textAlign: "center", fontSize: type.lg, fontWeight: 600, color: "text", lineClamp: 1 }
        },
        monthTitle || (picker.kind === "time" ? clock4(picker.value, words3, env) : picker.label || "")
      ),
      done({ ...text, color: "accent", fontWeight: 600 })
    );
    const button = { paddingTop: 8, paddingBottom: 8, paddingLeft: 14, paddingRight: 14, borderRadius: 8, fontSize: type.base };
    const clearButton = (style2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("button", { "data-testid": "lx-picker-clear", onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return settle4("")}, style: style2 }, words3.clear)};
    const currentDay = picker.kind === "date" ? today() : null;
    const todayAllowed = currentDay !== null && dayAllowed(currentDay);
    const todayButton = (style2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("button", {
      "data-testid": "lx-picker-today",
      disabled: !todayAllowed,
      onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!todayAllowed) return;
        if (touch2) picker.pick = picker.focus = currentDay;
        else settle4(iso2(currentDay));
      },
      style: todayAllowed ? style2 : { ...style2, color: "text-faint" }
    }, words3.today)};
    const currentTime = picker.kind === "time" ? snappedNow() : null;
    const nowAllowed = currentTime !== null && timeAllowed(currentTime);
    const nowButton = (style2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return h("button", {
      "data-testid": "lx-picker-now",
      disabled: !nowAllowed,
      onClick: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!nowAllowed) return;
        picker.value = currentTime;
        picker.typed = "";
      },
      style: nowAllowed ? style2 : { ...style2, color: "text-faint" }
    }, words3.now)};
    const touchFooter = touch2 && picker.kind !== "select" && h(
      "view",
      { style: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 } },
      clearButton({ ...text, color: "text-muted" }),
      picker.kind === "date" ? todayButton({ ...text, color: "accent", fontWeight: 600 }) : nowButton({ ...text, color: "accent", fontWeight: 600 })
    );
    const footer = !touch2 && (picker.kind === "time" ? h(
      "view",
      { style: { flexDirection: "row", alignItems: "center", gap: 8 } },
      clearButton({ ...button, paddingLeft: 8, paddingRight: 8, color: "text-muted" }),
      nowButton({ ...button, paddingLeft: 8, paddingRight: 8, color: "accent", fontWeight: 600, marginRight: "auto" }),
      cancel({ ...button, color: "text" }),
      done({ ...button, backgroundColor: "accent-solid", color: "on-accent-solid", fontWeight: 600 })
    ) : picker.kind === "date" && h(
      "view",
      { style: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 } },
      clearButton({ ...button, paddingLeft: 8, paddingRight: 8, color: "text-muted" }),
      todayButton({ ...button, paddingLeft: 8, paddingRight: 8, color: "accent", fontWeight: 600 })
    ));
    const name2 = picker.kind === "date" ? monthTitle : picker.kind === "time" ? words3.hour : picker.label || words3.options;
    const panel = {
      "data-testid": "lx-picker",
      key: `picker-${picker.key}`,
      "aria-label": name2,
      style: {
        padding: 12,
        gap: 12,
        borderRadius: 14,
        backgroundColor: "surface-overlay",
        borderWidth: touch2 ? 0 : 1,
        borderColor: "line",
        boxShadow: [{ offsetX: 0, offsetY: 8, blur: 24, spread: 0, color: "shadow/20" }]
      }
    };
    return touch2 ? h("dialog", {
      ...panel,
      open: true,
      closedBy: "any",
      onOpenChange: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return settle4(null)},
      // Edge to edge and flush with the bottom; the content clears the home indicator.
      style: {
        ...sheetStyle(panel.style),
        marginTop: "auto",
        marginBottom: 0,
        marginLeft: 0,
        marginRight: 0,
        width: "100%",
        borderTopLeftRadius: 14,
        borderTopRightRadius: 14,
        paddingBottom: 12 + (env?.safeArea?.bottom ?? 0),
        paddingLeft: 12 + (env?.safeArea?.left ?? 0),
        paddingRight: 12 + (env?.safeArea?.right ?? 0)
      }
    }, toolbar, body, touchFooter) : h("popover", {
      ...panel,
      id: "lx-picker",
      mode: "auto",
      open: true,
      onOpenChange: (open3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!open3) settle4(null);
      },
      style: { ...panel.style, position: "absolute", top: 0, left: 0 }
    }, body, footer);
  }
  function resetPicker() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    picker = null;
    results = [];
  }

  // src/runtime/webgpu/setlike.js
  var INTERNAL = Symbol("internal");
  function setlike(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    var _set, _a2;
    const Class = (_a2 = class {
      constructor(token2, values) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        __privateAdd(this, _set);
        if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
        __privateSet(this, _set, new Set(values));
      }
      has(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).has(String(value));
      }
      get size() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).size;
      }
      entries() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).entries();
      }
      keys() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).values();
      }
      values() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).values();
      }
      forEach(callback, thisArg) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof callback !== "function") throw TypeError(`${name2}.forEach: the callback is not a function`);
        for (const value of __privateGet(this, _set)) {if(__lx_load(__lx_abort,0))throw __lx_abort;callback.call(thisArg, value, value, this);}
      }
      [Symbol.iterator]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return __privateGet(this, _set).values();
      }
      get [Symbol.toStringTag]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return name2;
      }
    }, _set = new WeakMap(), _a2);
    Object.defineProperty(Class, "name", { value: name2 });
    return Class;
  }
  var GPUSupportedFeatures = setlike("GPUSupportedFeatures");
  var WGSLLanguageFeatures = setlike("WGSLLanguageFeatures");

  // src/runtime/webgpu/idl.js
  var MAX_SAFE = 2 ** 53 - 1;
  var typeError = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return TypeError(message)};
  var operationError = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new DOMExceptionClass(message, "OperationError")};
  var invalidState = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new DOMExceptionClass(message, "InvalidStateError")};
  function number2(value, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "bigint" || typeof value === "symbol") throw typeError(`${what}: ${typeof value} is not a number`);
    return Number(value);
  }
  function enforceRange(value, min, max, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let x = number2(value, what);
    if (!Number.isFinite(x)) throw typeError(`${what}: ${x} is not a finite number`);
    x = Math.trunc(x);
    if (x < min || x > max) throw typeError(`${what}: ${x} is outside ${min}\u2026${max}`);
    return x === 0 ? 0 : x;
  }
  var u64 = (value, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return typeof value === "number" && value >>> 0 === value ? value : enforceRange(value, 0, MAX_SAFE, what)};
  var bool = (value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !!value};
  function string(value, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof value === "string") return value;
    if (typeof value === "symbol") throw typeError(`${what}: a Symbol is not a string`);
    return String(value);
  }
  function enumValue(value, values, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const s = typeof value === "string" ? value : string(value, what);
    if (!values.has(s)) throw typeError(`${what}: '${s}' is not a valid value`);
    return s;
  }
  function dictionary(value, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === void 0 || value === null) return EMPTY;
    if (typeof value !== "object" && typeof value !== "function") throw typeError(`${what}: a dictionary must be an object`);
    return value;
  }
  var EMPTY = Object.freeze({});
  function sequence2(value, convert2, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (value === null || typeof value !== "object" && typeof value !== "function" || typeof value[Symbol.iterator] !== "function")
      throw typeError(`${what}: a sequence must be iterable`);
    const out = [];
    let i = 0;
    for (const item of value) {if(__lx_load(__lx_abort,0))throw __lx_abort;out.push(convert2(item, `${what}[${i++}]`));}
    return out;
  }
  function record2(value, convert2, what) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const dict = dictionary(value, what);
    const out = [];
    for (const key of Object.keys(dict)) {if(__lx_load(__lx_abort,0))throw __lx_abort;out.push([key, convert2(dict[key], `${what}.${key}`)]);}
    return out;
  }
  function promising(run) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      return Promise.resolve(run());
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return Promise.reject(error);
    }
  }
  var GPU_FEATURE_NAMES = /* @__PURE__ */ new Set([
    "core-features-and-limits",
    "depth-clip-control",
    "depth32float-stencil8",
    "texture-compression-bc",
    "texture-compression-bc-sliced-3d",
    "texture-compression-etc2",
    "texture-compression-astc",
    "texture-compression-astc-sliced-3d",
    "timestamp-query",
    "indirect-first-instance",
    "shader-f16",
    "rg11b10ufloat-renderable",
    "bgra8unorm-storage",
    "float32-filterable",
    "float32-blendable",
    "clip-distances",
    "dual-source-blending",
    "subgroups",
    "texture-formats-tier1",
    "texture-formats-tier2",
    "primitive-index",
    "texture-component-swizzle",
    "subgroup-size-control",
    "texture-compression-unaligned",
    "atomic-vec2u-min-max"
  ]);
  var POWER_PREFERENCES = /* @__PURE__ */ new Set(["low-power", "high-performance"]);

  // src/runtime/webgpu/gpu.js
  var native2 = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis[`__lingxiaGpu${name2}`]};
  var warn3 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`)};
  var nextTask2 = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return scheduler.yield()};
  var ADAPTER_WAIT_MS = 3e3;
  var ADAPTER_POLL_MS = 16;
  var LIMIT_NAMES = Object.freeze([
    "maxTextureDimension1D",
    "maxTextureDimension2D",
    "maxTextureDimension3D",
    "maxTextureArrayLayers",
    "maxBindGroups",
    "maxBindGroupsPlusVertexBuffers",
    "maxImmediateSize",
    "maxBindingsPerBindGroup",
    "maxDynamicUniformBuffersPerPipelineLayout",
    "maxDynamicStorageBuffersPerPipelineLayout",
    "maxSampledTexturesPerShaderStage",
    "maxSamplersPerShaderStage",
    "maxStorageBuffersPerShaderStage",
    "maxStorageBuffersInVertexStage",
    "maxStorageBuffersInFragmentStage",
    "maxStorageTexturesPerShaderStage",
    "maxStorageTexturesInVertexStage",
    "maxStorageTexturesInFragmentStage",
    "maxUniformBuffersPerShaderStage",
    "maxUniformBufferBindingSize",
    "maxStorageBufferBindingSize",
    "minUniformBufferOffsetAlignment",
    "minStorageBufferOffsetAlignment",
    "maxVertexBuffers",
    "maxBufferSize",
    "maxVertexAttributes",
    "maxVertexBufferArrayStride",
    "maxInterStageShaderVariables",
    "maxColorAttachments",
    "maxColorAttachmentBytesPerSample",
    "maxComputeWorkgroupStorageSize",
    "maxComputeInvocationsPerWorkgroup",
    "maxComputeWorkgroupSizeX",
    "maxComputeWorkgroupSizeY",
    "maxComputeWorkgroupSizeZ",
    "maxComputeWorkgroupsPerDimension"
  ]);
  var limitValues = /* @__PURE__ */ new WeakMap();
  var GPUSupportedLimits = class {
    constructor(token2, values) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      limitValues.set(this, Object.freeze({ ...values }));
    }
  };
  for (const name2 of LIMIT_NAMES) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.defineProperty(GPUSupportedLimits.prototype, name2, {
      enumerable: true,
      configurable: true,
      get() {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return limitValues.get(this)?.[name2] ?? 0;
      }
    });
  }
  var infoValues = /* @__PURE__ */ new WeakMap();
  var GPUAdapterInfo = class {
    constructor(token2, info) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      infoValues.set(this, Object.freeze({ vendor: "", architecture: "", device: "", description: "", subgroupMinSize: 0, subgroupMaxSize: 0, isFallbackAdapter: false, ...info }));
    }
  };
  for (const name2 of ["vendor", "architecture", "device", "description", "subgroupMinSize", "subgroupMaxSize", "isFallbackAdapter"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    Object.defineProperty(GPUAdapterInfo.prototype, name2, { enumerable: true, configurable: true, get() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return infoValues.get(this)?.[name2];
    } });
  }
  var _features, _limits, _info, _consumed, _featureLevel;
  var GPUAdapter = class {
    constructor(token2, described, featureLevel) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _features);
      __privateAdd(this, _limits);
      __privateAdd(this, _info);
      __privateAdd(this, _consumed, false);
      __privateAdd(this, _featureLevel);
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      __privateSet(this, _features, new GPUSupportedFeatures(INTERNAL, described.features));
      __privateSet(this, _limits, new GPUSupportedLimits(INTERNAL, described.limits));
      __privateSet(this, _info, new GPUAdapterInfo(INTERNAL, described.info));
      __privateSet(this, _featureLevel, featureLevel);
    }
    get features() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _features);
    }
    get limits() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _limits);
    }
    get info() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _info);
    }
    requestDevice(descriptor) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return promising(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const desc = dictionary(descriptor, "GPUAdapter.requestDevice");
        const label2 = desc.label === void 0 ? "" : string(desc.label, "GPUDeviceDescriptor.label");
        const features = desc.requiredFeatures === void 0 ? [] : sequence2(desc.requiredFeatures, (value, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return enumValue(value, GPU_FEATURE_NAMES, what)}, "GPUDeviceDescriptor.requiredFeatures");
        const limits2 = desc.requiredLimits === void 0 ? [] : record2(desc.requiredLimits, (value, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value === void 0 ? void 0 : u64(value, what)}, "GPUDeviceDescriptor.requiredLimits");
        const queue3 = dictionary(desc.defaultQueue, "GPUDeviceDescriptor.defaultQueue");
        const queueLabel = queue3.label === void 0 ? "" : string(queue3.label, "GPUQueueDescriptor.label");
        if (__privateGet(this, _consumed)) throw operationError("this GPUAdapter already opened a device: request a new adapter");
        if (__privateGet(this, _featureLevel) === "core" && __privateGet(this, _features).has("core-features-and-limits") && !features.includes("core-features-and-limits"))
          features.push("core-features-and-limits");
        const opened2 = openDevice({ features, limits: limits2.filter(([, value]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return value !== void 0}), label: label2, queueLabel });
        __privateSet(this, _consumed, true);
        return opened2;
      });
    }
  };
  _features = new WeakMap();
  _limits = new WeakMap();
  _info = new WeakMap();
  _consumed = new WeakMap();
  _featureLevel = new WeakMap();
  var _wgsl;
  var GPU = class {
    constructor(token2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _wgsl, null);
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
    }
    requestAdapter(options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return promising(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const opts = dictionary(options3, "GPU.requestAdapter");
        const featureLevel = opts.featureLevel === void 0 ? "core" : string(opts.featureLevel, "GPURequestAdapterOptions.featureLevel");
        if (opts.powerPreference !== void 0) enumValue(opts.powerPreference, POWER_PREFERENCES, "GPURequestAdapterOptions.powerPreference");
        const fallback = bool(opts.forceFallbackAdapter);
        bool(opts.xrCompatible);
        return adapterFor(featureLevel, fallback);
      });
    }
    getPreferredCanvasFormat() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return native2("PreferredFormat")?.() || "bgra8unorm";
    }
    get wgslLanguageFeatures() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateGet(this, _wgsl) ?? __privateSet(this, _wgsl, new WGSLLanguageFeatures(INTERNAL, JSON.parse(native2("WgslFeatures")?.() || "[]")));
      return __privateGet(this, _wgsl);
    }
  };
  _wgsl = new WeakMap();
  async function adapterFor(featureLevel, fallback) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    await nextTask2();
    if (featureLevel !== "core" && featureLevel !== "compatibility") return null;
    if (fallback) return null;
    const started = Date.now();
    for (; ; ) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const answer = native2("Adapter")?.();
      if (answer === void 0 || answer === "null") {
        if (answer === "null") warn3(native2("AdapterWhy")?.() || "this device has no WebGPU adapter: the View renders on the CPU");
        return null;
      }
      if (answer) return new GPUAdapter(INTERNAL, JSON.parse(answer), featureLevel);
      if (Date.now() - started > ADAPTER_WAIT_MS) {
        warn3("the GPU renderer did not open within 3 s, so requestAdapter() resolved null");
        return null;
      }
      await new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return setTimeout(resolve, ADAPTER_POLL_MS)});
    }
  }
  var gpu = new GPU(INTERNAL);

  // src/runtime/webgpu/ids.js
  var _free, _next;
  var Ids = class {
    constructor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _free, []);
      __privateAdd(this, _next, 1);
    }
    alloc() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _free).length ? __privateGet(this, _free).pop() : __privateWrapper(this, _next)._++;
    }
    release(id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateGet(this, _free).push(id);
    }
    /** Ids handed out and not released. */
    get live() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _next) - 1 - __privateGet(this, _free).length;
    }
  };
  _free = new WeakMap();
  _next = new WeakMap();
  var registry = typeof FinalizationRegistry === "function" ? new FinalizationRegistry((held3) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return held3.owner.collected(held3.id)}) : null;
  function track(wrapper, owner, id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    registry?.register(wrapper, { owner, id });
  }

  // src/runtime/webgpu/device.js
  var native3 = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis[`__lingxiaGpu${name2}`]};
  var warn4 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`)};
  var live2 = /* @__PURE__ */ new Map();
  var generations = 0;
  var DeviceState = class {
    constructor(id, features, limits2, info) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this.id = id;
      this.generation = ++generations;
      this.dead = false;
      this.features = features;
      this.limits = limits2;
      this.info = info;
      this.ids = new Ids();
      this.lost = new Promise((resolve) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        this.resolveLost = resolve;
      });
      this.onCollect = null;
    }
    collected(id) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (this.dead) return;
      this.onCollect?.(id);
    }
  };
  var _reason, _message;
  var GPUDeviceLostInfo = class {
    constructor(token2, reason, message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _reason);
      __privateAdd(this, _message);
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      __privateSet(this, _reason, reason);
      __privateSet(this, _message, message);
    }
    get reason() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _reason);
    }
    get message() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _message);
    }
  };
  _reason = new WeakMap();
  _message = new WeakMap();
  var _state;
  var GPUQueue = class {
    constructor(token2, state2, label2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _state);
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      __privateSet(this, _state, state2);
      this.label = label2;
    }
  };
  _state = new WeakMap();
  var states2 = /* @__PURE__ */ new WeakMap();
  var _state2, _features2, _limits2, _info2, _queue;
  var GPUDevice = class extends TargetClass {
    constructor(token2, state2, label2, queueLabel) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (token2 !== INTERNAL) throw TypeError("Illegal constructor");
      super();
      __privateAdd(this, _state2);
      __privateAdd(this, _features2);
      __privateAdd(this, _limits2);
      __privateAdd(this, _info2);
      __privateAdd(this, _queue);
      __privateSet(this, _state2, state2);
      states2.set(this, state2);
      __privateSet(this, _features2, new GPUSupportedFeatures(INTERNAL, state2.features));
      __privateSet(this, _limits2, new GPUSupportedLimits(INTERNAL, state2.limits));
      __privateSet(this, _info2, new GPUAdapterInfo(INTERNAL, state2.info));
      __privateSet(this, _queue, new GPUQueue(INTERNAL, state2, queueLabel));
      this.label = label2;
    }
    get features() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _features2);
    }
    get limits() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _limits2);
    }
    get adapterInfo() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _info2);
    }
    get queue() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _queue);
    }
    get lost() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _state2).lost;
    }
    /** Valid any number of times; resolves `lost` with `'destroyed'`. */
    destroy() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      end2(__privateGet(this, _state2), "destroyed", "the device was destroyed");
    }
  };
  _state2 = new WeakMap();
  _features2 = new WeakMap();
  _limits2 = new WeakMap();
  _info2 = new WeakMap();
  _queue = new WeakMap();
  handlerProperty(GPUDevice, "uncapturederror");
  function end2(state2, reason, message, collected2 = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (state2.dead) return false;
    state2.dead = true;
    live2.delete(state2.id);
    native3("Destroy")?.(state2.id);
    state2.resolveLost(new GPUDeviceLostInfo(INTERNAL, reason, message));
    if (reason !== "destroyed" && !collected2) endPendingGpuContexts(`its device was lost: ${message}`);
    return true;
  }
  function pollLost() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const answer = native3("TakeLost")?.();
    if (!answer) return;
    for (const [id, message] of JSON.parse(answer)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const state2 = live2.get(id);
      if (state2) end2(state2, "unknown", message);
    }
  }
  function openDevice({ features, limits: limits2, label: label2, queueLabel }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!inPageTask()) {
      warn4("requestDevice() ran with no current page (module top level, or a callback no page owns): request the device in onContext or a handler");
      throw invalidState("requestDevice() needs a current page: request the device in onContext or a handler");
    }
    pollLost();
    const answer = JSON.parse(native3("RequestDevice")(JSON.stringify({ features, limits: Object.fromEntries(limits2) })));
    if (answer.error) {
      if (answer.warn) warn4(answer.message);
      throw answer.error === "TypeError" ? TypeError(answer.message) : operationError(answer.message);
    }
    const state2 = new DeviceState(answer.device, answer.features, answer.limits, answer.info);
    live2.set(state2.id, state2);
    const device = new GPUDevice(INTERNAL, state2, string(label2, "label"), queueLabel);
    track(device, { collected: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return end2(state2, "unknown", "the GPUDevice was collected", true)} }, state2.id);
    return scheduler.yield().then(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return device});
  }
  function loseGpuDevices(message) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let count = 0;
    for (const state2 of [...live2.values()]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (end2(state2, "unknown", message)) count++;}
    return count;
  }
  function resetGpuDevices() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const state2 of [...live2.values()]) {if(__lx_load(__lx_abort,0))throw __lx_abort;end2(state2, "destroyed", "the page was reset", true);}
  }
  var liveDevices = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return live2.size};

  // src/runtime/tree.js
  function List({ items, getKey, renderItem, getItemHeight, ...props }) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { anchor } = props;
    if (anchor !== void 0 && anchor !== "end" && (!anchor || typeof anchor !== "object" || Object.keys(anchor).some((key) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key !== "index" && key !== "align"})))
      throw Error('VIEW_LIST: anchor is "end" or { index, align }; scroll from a handler with useList().scrollToIndex');
    if (!isFrozen(items) && items.length && !isFrozen(items[0]) && typeof globalThis.__lingxiaWarn === "function") warnUnfrozen(props, renderItem);
    const itemKeys2 = keysOf(items, getKey);
    const row = (index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return renderItem(items[index], index)};
    if (typeof renderItem === "function") row.__lxRows = { items: isFrozen(items) ? items : items.slice(), site: renderItem, height: getItemHeight };
    return h(listTag, {
      ...props,
      count: items.length,
      itemKeys: itemKeys2,
      row,
      ...getItemHeight ? { height: (index) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return getItemHeight(items[index], index)} } : {}
    });
  }
  List.__lxid = "@lingxia/view#List";
  var warnedLists = /* @__PURE__ */ new Set();
  function warnUnfrozen(props, renderItem) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const site = props["data-testid"] ?? String(renderItem).slice(0, 120);
    if (warnedLists.has(site)) return;
    warnedLists.add(site);
    const name2 = props["data-testid"] ? ` "${props["data-testid"]}"` : "";
    globalThis.__lingxiaWarn(`VIEW_LIST: <List>${name2} got items that are not frozen, so every row renders again on every render; pass the Logic data rows through (filtering or slicing them keeps reuse), or Object.freeze each item the View builds`);
  }
  function runCandidate(view2, lookup3, build2, recall2 = null) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (render.active) throw Error("VIEW_RENDER: recursive render");
    view2 = ensureNormalizedView(view2);
    render.thrown = "";
    resetArena();
    Object.assign(render, { active: true, view: view2, lookupLocals: lookup3, recall: recall2?.memo, recallClosures: recall2?.closures });
    if (render.candidate) page.pending = render.candidate.locals;
    render.candidate = {
      locals: /* @__PURE__ */ new Map(),
      callbacks: /* @__PURE__ */ new Map(),
      lists: /* @__PURE__ */ new Map(),
      resources: /* @__PURE__ */ new Map(),
      hookSites: /* @__PURE__ */ new Set(),
      refs: /* @__PURE__ */ new Map(),
      view: view2,
      memo: recall2 && /* @__PURE__ */ new Map(),
      closures: recall2 && /* @__PURE__ */ new Map(),
      closureCounts: /* @__PURE__ */ new Map(),
      canvases: /* @__PURE__ */ new Map(),
      components: 0
    };
    try {
      render.scope = "root";
      render.hookPath = [];
      return build2(render.candidate);
    } catch (error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.thrown = error instanceof Error ? error.message : "JavaScript threw a value";
      discard();
      throw error;
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      clearArena();
      Object.assign(render, { active: false, scope: null, view: null, lookupLocals: null, collectors: [], recall: null, recallClosures: null, frames: [], site: null, sig: void 0 });
    }
  }
  var movedAnchors = "";
  function takeThrown() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const thrown2 = render.thrown;
    render.thrown = "";
    return thrown2;
  }
  function takeMovedAnchors() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const moved = movedAnchors;
    movedAnchors = "";
    return moved;
  }
  function prepare(renderPage, view2, windows = {}, deferAnchors = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return runCandidate(view2, null, (candidate) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (deferAnchors) candidate.movedAnchors = /* @__PURE__ */ new Map();
      render.clockStep = 0;
      let since = now();
      render.sig = enterScope("root", renderPage);
      const root = renderPage(authorView(view2));
      spent("render", since);
      since = now();
      candidate.tree = resolveNode(root, "root");
      spent("resolve", since);
      render.site = null;
      if (!candidate.tree || candidate.tree.fragment) throw Error("VIEW_ROOT: page must return one layout node");
      if (candidate.tree.lifted) throw Error("VIEW_ROOT: a <text> page root has no place for a popover it holds; wrap it in <view>");
      candidate.tree = { ...candidate.tree, children: [...candidate.tree.children] };
      const env = envOf(view2);
      const fallback = fullscreenFallback();
      const bare = fallback && resolveBare(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return resolveNode(
        fallback,
        `root/${candidate.tree.element}/key:"lx-fullscreen"`,
        1,
        { tag: candidate.tree.element, typography: candidate.tree.typography }
      )});
      if (bare) candidate.tree.children.push(bare);
      const webFallback = webFullscreenFallback();
      const bareWeb = webFallback && resolveBareWeb(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;return resolveNode(
        webFallback,
        `root/${candidate.tree.element}/key:"lx-web-fullscreen"`,
        1,
        { tag: candidate.tree.element, typography: candidate.tree.typography }
      )});
      if (bareWeb) candidate.tree.children.push(bareWeb);
      const picker2 = pickerNode(env);
      if (picker2) {
        const layer = resolveNode(
          picker2,
          `root/${candidate.tree.element}/key:"lx-picker-layer"`,
          1,
          { tag: candidate.tree.element, typography: candidate.tree.typography }
        );
        const anchor = pickerAnchor(env);
        const panel = layer.children.find((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return child.props?.testId === "lx-picker"});
        if (anchor && panel) panel.wire.push(["anchorTo", anchor]);
        candidate.tree.children.push(layer);
      }
      finishTopLayer(candidate.tree);
      candidate.baseLocals = new Map(candidate.locals);
      if (candidate.movedAnchors?.size) {
        movedAnchors = JSON.stringify(Object.fromEntries(candidate.movedAnchors));
        return [];
      }
      const encoding = now();
      try {
        const wire = encodeTree(candidate.tree, windows);
        const retireVideo = bare && fullscreenDrawn();
        const retireWeb = bareWeb && webFullscreenDrawn();
        if (!retireVideo && !retireWeb) return wire;
        candidate.tree.children = candidate.tree.children.filter((child) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return (!retireVideo || child !== bare) && (!retireWeb || child !== bareWeb)});
        return encodeTree(candidate.tree, windows);
      } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
        spent("encode", encoding);
      }
    }, page.swap === null && page.committed || { memo: /* @__PURE__ */ new Map(), closures: /* @__PURE__ */ new Map() });
  }
  function prepareWindows(windows) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const base = render.candidate ?? page.committed;
    if (!base) throw Error("VIEW_LIST: no retained description");
    return runCandidate(base.view, base.locals, (candidate) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      candidate.resources = new Map(base.resources);
      candidate.topLayer = base.topLayer;
      candidate.fullscreenHandlers = base.fullscreenHandlers;
      candidate.webFullscreenHandlers = base.webFullscreenHandlers;
      candidate.webSources = base.webSources && new Map(base.webSources);
      candidate.tree = copyTree(base.tree);
      candidate.memo = new Map(base.memo);
      candidate.closures = new Map(base.closures);
      candidate.canvases = new Map(base.canvases);
      candidate.refs = new Map(base.refs);
      candidate.baseLocals = new Map(base.baseLocals);
      retainCells(candidate.baseLocals);
      const encoding = now();
      try {
        return encodeTree(candidate.tree, windows);
      } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
        spent("windows", encoding);
      }
    }, base);
  }
  function commit() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const since = now();
    try {
      commitCandidate();
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      spent("commit", since);
    }
  }
  function commitCandidate() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { candidate } = render;
    if (!candidate) throw Error("VIEW_COMMIT: no candidate");
    const previous = page.committed;
    for (const cell of candidate.locals.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (page.updates.has(cell)) cell.value = page.updates.get(cell);}
    commitClock();
    page.locals = candidate.locals;
    page.callbacks = candidate.callbacks;
    page.pending = /* @__PURE__ */ new Map();
    page.committed = candidate;
    render.candidate = null;
    page.updates.clear();
    page.invalidated = candidate.invalidateAfterCommit === true;
    page.swap = null;
    for (const { key, cell, index } of candidate.dragResets ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (page.locals.get(key) !== cell || cell.value === index) continue;
      page.updates.set(cell, index);
      page.invalidated = true;
    }
    const retained = new Set(page.locals.values()), next = /* @__PURE__ */ new Map(), definitions = /* @__PURE__ */ new Map();
    commitCanvases(candidate.canvases, retained);
    commitRefs(candidate.refs);
    for (const [cell, resource] of page.resources) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (!retained.has(cell)) resource.dispose();}
    for (const cell of retained) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const entry = candidate.resources.get(cell) ?? previous?.resources.get(cell);
      if (!entry) continue;
      definitions.set(cell, entry);
      next.set(cell, entry.resource);
      entry.resource.commit(entry.definition);
    }
    candidate.resources = definitions;
    page.resources = next;
    const pressable = /* @__PURE__ */ new Map();
    for (const entry of candidate.callbacks.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (entry.press) pressable.set(entry.press.identity, entry.press.callback);}
    refreshPresses(pressable);
    syncPageTitle(pageTitleOf(candidate));
  }
  var pageTitleOf = (candidate) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return candidate.tree?.wire?.find(([key]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return key === "pageTitle"})?.[1]};
  var probeRows = 2e3;
  var probeSliceMs = 40;
  var probes2 = /* @__PURE__ */ new Map();
  function probeListRow(testId) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const base = page.committed;
    if (!base || render.active || typeof testId !== "string") return "null";
    const lists = [];
    const walk = (node, depth) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!node || depth > 256) return;
      if (node.list && typeof node.props?.row === "function") lists.push([node, depth]);
      for (const child of node.children ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;walk(child, depth + 1);}
    };
    walk(base.tree, 0);
    const items = lists.map(([node]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return node.props.row.__lxRows?.items ?? node.props.row});
    let cursor = probes2.get(testId);
    const same6 = (a, b) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a === b || Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((item, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return item === b[i]})};
    if (!cursor || cursor.items.length !== items.length || cursor.items.some((it, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return !same6(it, items[i])})) cursor = { items, list: 0, row: 0 };
    probes2.delete(testId);
    const holds = (node) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return node?.props?.testId === testId || (node?.children ?? []).some(holds)};
    const saved2 = render.candidate;
    const until = Date.now() + probeSliceMs;
    try {
      return JSON.stringify(runCandidate(base.view, base.locals, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        for (; cursor.list < lists.length; cursor.list++, cursor.row = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const [node, depth] = lists[cursor.list];
          const { window } = node.list;
          for (; cursor.row < Math.min(node.props.count, probeRows); cursor.row++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
            const i = cursor.row;
            if (window && i >= window.start && i < window.end) continue;
            if (Date.now() >= until) {
              if (probes2.size >= 64) probes2.delete(probes2.keys().next().value);
              probes2.set(testId, cursor);
              return { more: true };
            }
            const cells2 = /* @__PURE__ */ new Map();
            render.collectors.push(cells2);
            try {
              if (holds(renderRow(node, i, cells2, depth).row)) return { list: node.identity, index: i };
            } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
            } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
              render.collectors.pop();
            }
          }
        }
        return null;
      }));
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "null";
    } finally {if(__lx_load(__lx_abort,0))throw __lx_abort;
      render.candidate = saved2;
    }
  }
  function discard(keepUpdates = false) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (keepUpdates && render.candidate) {
      syncPageTitle(pageTitleOf(render.candidate));
      page.pending = render.candidate.locals;
    }
    render.candidate = null;
    if (!keepUpdates) {
      page.updates.clear();
      page.pending = /* @__PURE__ */ new Map();
    }
  }
  function reset() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("reset");
    discard();
    page.updates.clear();
    page.committed = null;
    page.locals.clear();
    page.callbacks.clear();
    resetPresses();
    page.swap = null;
    for (const resource of page.resources.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;resource.dispose();}
    page.resources.clear();
    resetActions();
    resetOverlays();
    resetPicker();
    resetTopLayer();
    resetFrameMeasures();
    resetReveals();
    resetHaptic();
    resetEnvReads();
    resetVideos();
    resetWebViews();
    resetSnaps();
    resetStyleWarnings();
    resetClock();
    resetCanvas();
    resetGpuDevices();
    resetRefs();
    resetTimers();
    resetScrollEdges();
    resetKeyCommands();
    probes2.clear();
    wireReset();
  }
  var accepts = (kind, value) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return kind === "number" ? typeof value === "number" && Number.isFinite(value) && Math.abs(value) <= 1e9 : kind === "text" ? validInputText(value) : kind === "paste" || kind === "key" ? typeof value === "string" : kind === "check" || kind === "focus" ? value === void 0 || typeof value === "boolean" : value === void 0};
  var focusEvent = (focusVisible, timeStamp, relatedId) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.freeze({
    focusVisible: focusVisible === true,
    timeStamp: typeof timeStamp === "number" ? timeStamp : Date.now(),
    ...typeof relatedId === "string" ? { relatedId } : {}
  })};
  function pasteEvent(payload2, timeStamp) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { text, html, selection, plain: plain4, files = [], omitted = [] } = JSON.parse(payload2);
    return cancelable({
      text,
      ...typeof html === "string" ? { html } : {},
      files: hostFiles(files),
      omitted: Object.freeze([...omitted]),
      selection: Object.freeze({ start: selection[0], end: selection[1] }),
      plain: plain4 === true,
      timeStamp: typeof timeStamp === "number" ? timeStamp : Date.now()
    }, "onPaste");
  }
  function keyEvent(payload2, timeStamp) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { key, selection } = JSON.parse(payload2);
    return cancelable({
      key,
      selection: Object.freeze({ start: selection[0], end: selection[1] }),
      timeStamp: typeof timeStamp === "number" ? timeStamp : Date.now()
    }, `keys.${key}`);
  }
  var where = ({ site }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return site ? `${site[0]} of <${site[1]}${typeof site[2] === "string" ? ` data-testid="${site[2]}"` : ""}>` : "A handler"};
  var messageOf5 = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return error instanceof Error ? `${error.name === "Error" ? "" : `${error.name}: `}${error.message}` : String(error)};
  function dispatch2(handle2, value, timeStamp, detail) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    outsideRender("dispatch");
    const entry = page.callbacks.get(handle2);
    if (!entry || !accepts(entry.kind, value)) return false;
    const previous = entry.isolated ? new Map(page.updates) : void 0;
    try {
      const epoch3 = actionEpochNow();
      hapticTurn(true);
      const cancel = entry.kind === "paste" ? pasteEvent(value, timeStamp) : entry.kind === "key" ? keyEvent(value, timeStamp) : null;
      const result2 = entry.kind === "press" ? entry.callback(pressEvent(timeStamp, detail)) : entry.kind === "void" ? entry.callback(timeEvent(timeStamp)) : entry.kind === "focus" ? entry.callback(focusEvent(value, timeStamp, detail)) : cancel ? entry.callback(cancel.event) : entry.callback(value, typeof timeStamp === "number" ? timeStamp : Date.now());
      if (cancel) {
        cancel.state.open = false;
        refuseBoolean(result2, where(entry), entry.kind === "key" ? "keep the key from the editor" : "take the paste");
      }
      hapticTurn(false);
      if (result2 && typeof result2.then === "function") Promise.resolve(result2).catch((thrown2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (!hasActionEpoch(epoch3) || thrown2?.code === "E_ABORT") return;
        reportHandlerFailure(entry.site, sited(thrown2));
        const message = `VIEW_HANDLER: ${where(entry)} rejected: ${messageOf5(sited(thrown2))}`;
        if (entry.isolated) report(message);
        else failHandler(message);
      });
      return cancel?.state.prevented ? "prevented" : true;
    } catch (thrown2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const error = sited(thrown2);
      reportHandlerFailure(entry.site, error);
      if (error instanceof Error && entry.site) error.message = `VIEW_HANDLER: ${where(entry)} threw: ${error.message}`;
      page.updates.clear();
      resetHaptic();
      if (!entry.isolated && loudFailures()) throw error;
      if (!entry.isolated) {
        report(error instanceof Error ? error.message : String(error));
        return true;
      }
      for (const [cell, kept2] of previous) {if(__lx_load(__lx_abort,0))throw __lx_abort;page.updates.set(cell, kept2);}
      report(error);
      return true;
    }
  }
  function describe(renderPage, view2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const output = prepare(renderPage, view2);
    commit();
    return output;
  }

  // src/runtime/web.js
  var origin = Date.now();
  var last = 0;
  var host = null;
  function read2() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const clock5 = globalThis.__lingxiaNow;
    if (typeof clock5 !== "function") return Date.now() - origin;
    host ?? (host = { clock: clock5, base: clock5() - (Date.now() - origin) });
    return host.clock() - host.base;
  }
  var performance = Object.freeze({
    timeOrigin: origin,
    now() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = read2();
      if (now3 > last) last = now3;
      return last;
    }
  });

  // src/runtime/fetch.js
  var FETCH_BYTES = 64 << 20;
  var bytesOf = (part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (part instanceof ArrayBuffer) return new Uint8Array(part.slice(0));
    if (ArrayBuffer.isView(part)) return new Uint8Array(part.buffer.slice(part.byteOffset, part.byteOffset + part.byteLength));
    return new TextEncoder().encode(String(part));
  };
  var _map, _Headers_instances, name_fn;
  var _Headers = class _Headers {
    constructor(init) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _Headers_instances);
      __privateAdd(this, _map, /* @__PURE__ */ new Map());
      if (init == null) return;
      const pairs = init instanceof _Headers ? [...init] : typeof init[Symbol.iterator] === "function" ? init : Object.entries(init);
      for (const pair of pairs) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const [name2, value, extra] = [...pair];
        if (extra !== void 0 || value === void 0) throw TypeError("Headers: each header is a [name, value] pair");
        this.append(name2, value);
      }
    }
    append(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const key = __privateMethod(this, _Headers_instances, name_fn).call(this, name2), text = String(value).trim();
      __privateGet(this, _map).set(key, __privateGet(this, _map).has(key) ? `${__privateGet(this, _map).get(key)}, ${text}` : text);
    }
    set(name2, value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateGet(this, _map).set(__privateMethod(this, _Headers_instances, name_fn).call(this, name2), String(value).trim());
    }
    get(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _map).get(__privateMethod(this, _Headers_instances, name_fn).call(this, name2)) ?? null;
    }
    has(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _map).has(__privateMethod(this, _Headers_instances, name_fn).call(this, name2));
    }
    delete(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateGet(this, _map).delete(__privateMethod(this, _Headers_instances, name_fn).call(this, name2));
    }
    forEach(callback, thisArg) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (const [name2, value] of this) {if(__lx_load(__lx_abort,0))throw __lx_abort;callback.call(thisArg, value, name2, this);}
    }
    *entries() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      yield* [...__privateGet(this, _map)].sort(([a], [b]) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return a < b ? -1 : a > b ? 1 : 0});
    }
    *keys() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (const [name2] of this.entries()) {if(__lx_load(__lx_abort,0))throw __lx_abort;yield name2;}
    }
    *values() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (const [, value] of this.entries()) {if(__lx_load(__lx_abort,0))throw __lx_abort;yield value;}
    }
    [Symbol.iterator]() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this.entries();
    }
  };
  _map = new WeakMap();
  _Headers_instances = new WeakSet();
  name_fn = function(name2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    name2 = String(name2).toLowerCase();
    if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(name2)) throw TypeError(`Headers: invalid header name ${JSON.stringify(name2)}`);
    return name2;
  };
  var Headers = _Headers;
  Object.defineProperty(Headers.prototype, Symbol.toStringTag, { value: "Headers" });
  var SCHEME = /^[a-z][a-z0-9+.-]*:/i;
  var packageBase = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const base = globalThis.__lingxiaPackageBase;
    return typeof base === "string" && base ? base : "lx://lxapp/";
  };
  function packageFile(input) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const text = String(input);
    const base = packageBase();
    let rest;
    if (text.startsWith(base)) rest = text.slice(base.length);
    else if (SCHEME.test(text) || text.startsWith("//")) return null;
    else rest = text.replace(/^\/+/, "");
    rest = rest.replace(/[?#].*$/s, "");
    const segments = [];
    for (const segment of rest.split("/")) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (segment === "" || segment === ".") continue;
      if (segment === "..") {
        if (!segments.length) return null;
        segments.pop();
        continue;
      }
      let name2;
      try {
        name2 = decodeURIComponent(segment);
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return null;
      }
      if (!name2 || name2.includes("/") || name2.includes("\\") || name2.includes("\0")) return null;
      segments.push(name2);
    }
    if (!segments.length) return null;
    return { url: base + segments.map(encodeURIComponent).join("/"), path: segments.join("/") };
  }
  var resolveUrl = (input) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return packageFile(input)?.url ?? String(input)};
  var location = Object.freeze({
    get href() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return packageBase();
    },
    get protocol() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return /^[^:]*:/.exec(packageBase())[0];
    },
    get host() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return /^[^:]*:\/\/([^/]*)/.exec(packageBase())?.[1] ?? "";
    },
    get hostname() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this.host;
    },
    get port() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "";
    },
    get pathname() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return packageBase().replace(/^[^:]*:\/\/[^/]*/, "");
    },
    get search() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "";
    },
    get hash() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "";
    },
    // Not a special scheme, so an opaque origin, as browsers give one.
    get origin() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return "null";
    },
    toString() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return packageBase();
    }
  });
  var objectUrls = /* @__PURE__ */ new Map();
  var nextObjectUrl = 0;
  function createObjectURL(blob) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!(blob instanceof Blob)) throw TypeError("URL.createObjectURL takes a Blob");
    const salt = Math.floor(Math.random() * 4294967296).toString(16).padStart(8, "0");
    const url = `blob:null/${salt}-${(++nextObjectUrl).toString(16).padStart(8, "0")}`;
    objectUrls.set(url, blob);
    return url;
  }
  function revokeObjectURL(url) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    objectUrls.delete(String(url));
  }
  var _url, _method, _headers, _signal, _credentials, _mode, _cache;
  var _Request = class _Request {
    constructor(input, init = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _url);
      __privateAdd(this, _method);
      __privateAdd(this, _headers);
      __privateAdd(this, _signal);
      __privateAdd(this, _credentials);
      __privateAdd(this, _mode);
      __privateAdd(this, _cache);
      const from = input instanceof _Request ? input : null;
      __privateSet(this, _url, from ? from.url : resolveUrl(input));
      __privateSet(this, _method, String(init.method ?? from?.method ?? "GET").toUpperCase());
      if (init.body != null && (__privateGet(this, _method) === "GET" || __privateGet(this, _method) === "HEAD")) throw TypeError("Request: a GET or HEAD request has no body");
      __privateSet(this, _headers, new Headers(init.headers ?? from?.headers));
      __privateSet(this, _signal, init.signal ?? from?.signal ?? new AbortController2().signal);
      __privateSet(this, _credentials, init.credentials ?? from?.credentials ?? "same-origin");
      __privateSet(this, _mode, init.mode ?? from?.mode ?? "cors");
      __privateSet(this, _cache, init.cache ?? from?.cache ?? "default");
    }
    get url() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _url);
    }
    get method() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _method);
    }
    get headers() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _headers);
    }
    get signal() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _signal);
    }
    get credentials() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _credentials);
    }
    get mode() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _mode);
    }
    get cache() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _cache);
    }
    clone() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return new _Request(this);
    }
  };
  _url = new WeakMap();
  _method = new WeakMap();
  _headers = new WeakMap();
  _signal = new WeakMap();
  _credentials = new WeakMap();
  _mode = new WeakMap();
  _cache = new WeakMap();
  var Request = _Request;
  Object.defineProperty(Request.prototype, Symbol.toStringTag, { value: "Request" });
  var TYPES = {
    png: "image/png",
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    webp: "image/webp",
    gif: "image/gif",
    svg: "image/svg+xml",
    json: "application/json",
    glb: "model/gltf-binary",
    gltf: "model/gltf+json",
    txt: "text/plain",
    xml: "application/xml",
    bin: "application/octet-stream",
    ttf: "font/ttf",
    otf: "font/otf",
    woff: "font/woff",
    woff2: "font/woff2",
    mp3: "audio/mpeg",
    wav: "audio/wav",
    ogg: "audio/ogg",
    fnt: "text/plain",
    atlas: "text/plain"
  };
  var typeOf = (path) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return TYPES[/\.([a-z0-9]+)(?:[?#].*)?$/is.exec(path)?.[1].toLowerCase()] ?? ""};
  var ARRIVED = Symbol("arrived");
  var _body, _status, _statusText, _headers2, _url2, _used, _Response_instances, take_fn;
  var _Response = class _Response {
    constructor(body = null, init = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _Response_instances);
      // Bytes, or a Blob read when the body is.
      __privateAdd(this, _body);
      __privateAdd(this, _status);
      __privateAdd(this, _statusText);
      __privateAdd(this, _headers2);
      __privateAdd(this, _url2, "");
      __privateAdd(this, _used, false);
      __privateSet(this, _status, init.status ?? 200);
      if (!Number.isInteger(__privateGet(this, _status)) || __privateGet(this, _status) < 200 || __privateGet(this, _status) > 599) throw RangeError(`Response: status ${init.status} is out of range`);
      __privateSet(this, _statusText, String(init.statusText ?? ""));
      __privateSet(this, _headers2, new Headers(init.headers));
      const from = init[ARRIVED];
      __privateSet(this, _body, from ? from.body : body == null || body instanceof Blob ? body : bytesOf(body));
      if (body instanceof Blob && body.type && !__privateGet(this, _headers2).has("content-type")) __privateGet(this, _headers2).set("content-type", body.type);
      else if (typeof body === "string" && !__privateGet(this, _headers2).has("content-type")) __privateGet(this, _headers2).set("content-type", "text/plain;charset=UTF-8");
      if (from) __privateSet(this, _url2, from.url);
    }
    get ok() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _status) >= 200 && __privateGet(this, _status) < 300;
    }
    get status() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _status);
    }
    get statusText() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _statusText);
    }
    get headers() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _headers2);
    }
    get url() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _url2);
    }
    get type() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _url2) ? "basic" : "default";
    }
    get redirected() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return false;
    }
    /** No stream: the body arrived whole. */
    get body() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return null;
    }
    get bodyUsed() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateGet(this, _used);
    }
    arrayBuffer() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _Response_instances, take_fn).call(this).then((bytes) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return bytes.slice().buffer});
    }
    bytes() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _Response_instances, take_fn).call(this).then((bytes) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return bytes.slice()});
    }
    text() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _Response_instances, take_fn).call(this).then((bytes) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new TextDecoder().decode(bytes)});
    }
    json() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this.text().then(JSON.parse);
    }
    blob() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _Response_instances, take_fn).call(this).then((bytes) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new Blob([bytes], { type: __privateGet(this, _headers2).get("content-type") ?? "" })});
    }
    clone() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (__privateGet(this, _used)) throw TypeError("Response: the body was already read");
      return new _Response(null, { status: __privateGet(this, _status), statusText: __privateGet(this, _statusText), headers: __privateGet(this, _headers2), [ARRIVED]: { body: __privateGet(this, _body), url: __privateGet(this, _url2) } });
    }
  };
  _body = new WeakMap();
  _status = new WeakMap();
  _statusText = new WeakMap();
  _headers2 = new WeakMap();
  _url2 = new WeakMap();
  _used = new WeakMap();
  _Response_instances = new WeakSet();
  take_fn = async function() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (__privateGet(this, _used)) throw TypeError("Response: the body was already read");
    __privateSet(this, _used, true);
    const body = __privateGet(this, _body);
    if (body instanceof Blob) return new Uint8Array(await body.arrayBuffer());
    return body ?? new Uint8Array(0);
  };
  var Response = _Response;
  Object.defineProperty(Response.prototype, Symbol.toStringTag, { value: "Response" });
  function arrived(body, status, statusText, url, type2, size = body?.length) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const headers = new Headers();
    if (type2) headers.set("content-type", type2);
    if (size != null) headers.set("content-length", String(size));
    return new Response(null, { status, statusText, headers, [ARRIVED]: { body, url } });
  }
  function percentBytes(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const out = [];
    const encoder = new TextEncoder();
    for (let i = 0; i < text.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const hex = text[i] === "%" && /^[0-9a-f]{2}$/i.test(text.slice(i + 1, i + 3)) ? text.slice(i + 1, i + 3) : null;
      if (hex) {
        out.push(parseInt(hex, 16));
        i += 2;
      } else out.push(...encoder.encode(text[i]));
    }
    return new Uint8Array(out);
  }
  function base64Bytes(text) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    let binary;
    try {
      binary = atob(text);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return null;
    }
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {if(__lx_load(__lx_abort,0))throw __lx_abort;out[i] = binary.charCodeAt(i);}
    return out;
  }
  function dataResponse(url) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const comma = url.indexOf(",");
    if (comma < 0) return null;
    const meta = url.slice(5, comma).split(";").map((part) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return part.trim()});
    const encoded = meta[meta.length - 1].toLowerCase() === "base64";
    if (encoded) meta.pop();
    const body = url.slice(comma + 1).replace(/#.*$/s, "");
    const bytes = encoded ? base64Bytes(decodeURIComponentSafe(body)) : percentBytes(body);
    if (!bytes) return null;
    const type2 = meta[0] ? meta.join(";").toLowerCase() : "text/plain;charset=us-ascii";
    return arrived(bytes, 200, "OK", url, type2);
  }
  var decodeURIComponentSafe = (text) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      return decodeURIComponent(text);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return text;
    }
  };
  var fetching = /* @__PURE__ */ new Map();
  var networkError = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return TypeError(`fetch: ${message}`)};
  function hostSource(url) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const file = packageFile(url);
    if (file) return { source: file.path, url: file.url };
    if (/^(https?|lx):\/\//i.test(url)) return { source: url, url };
    return null;
  }
  function fetch(input, init) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    return new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const request = new Request(input, init);
      if (request.method !== "GET" && request.method !== "HEAD") throw networkError(`${request.method} is not supported; fetch reads with GET or HEAD`);
      const { signal } = request;
      signal.throwIfAborted();
      const url = request.url, head = request.method === "HEAD";
      if (/^data:/i.test(url)) {
        const response = dataResponse(url);
        if (!response) throw networkError("the data: URL is malformed");
        return resolve(response);
      }
      if (/^blob:/i.test(url)) {
        const blob = objectUrls.get(url.replace(/#.*$/s, ""));
        if (!blob) throw networkError(`${url} is not a live object URL of this page`);
        return resolve(arrived(head ? null : blob, 200, "OK", url, blob.type, blob.size));
      }
      const target = hostSource(url);
      if (!target) throw networkError(`${url} cannot be fetched; View pages fetch package files, http(s) and lx:// URLs, and data: and blob: URLs`);
      const ask = globalThis.__lingxiaFetch;
      if (typeof ask !== "function") throw networkError("fetching needs the native renderer");
      const id = ask(target.source);
      const abort = () => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        fetching.delete(id);
        reject(signal.reason);
      };
      signal.addEventListener("abort", abort, { once: true });
      fetching.set(id, { resolve, reject, target, head, done: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return signal.removeEventListener("abort", abort)} });
    });
  }
  function fetchDone(id, error) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const wait = fetching.get(id);
    fetching.delete(id);
    if (!wait) return;
    wait.done();
    const { url, source: source3 } = wait.target;
    if (error != null) {
      if (error.code === "not-found") return wait.resolve(arrived(null, 404, "Not Found", url, ""));
      if (error.code === "too-large") return wait.reject(networkError(`${url} is larger than ${FETCH_BYTES >> 20} MiB, the most one fetch reads`));
      globalThis.__lingxiaWarn?.(`fetch: ${url} failed: ${error.message}`);
      return wait.reject(networkError(`${url}: ${error.code === "network" ? "network error" : "refused"}: ${error.message}`));
    }
    const buffer = globalThis.__lingxiaTakeBytes?.(id);
    if (!(buffer instanceof ArrayBuffer)) return wait.reject(networkError(`${url} arrived but could not be read`));
    wait.resolve(arrived(wait.head ? null : new Uint8Array(buffer), 200, "OK", url, typeOf(source3), buffer.byteLength));
  }

  // src/runtime/audio-nodes.js
  var AUDIO_NODES = [
    { factory: "createGain", constructor: "GainNode", name: "gain", mixed: true },
    { factory: "createStereoPanner", constructor: "StereoPannerNode", name: "stereo panner", mixed: true },
    { factory: "createPanner", constructor: "PannerNode", name: "panner", mixed: true },
    { factory: "createBiquadFilter", constructor: "BiquadFilterNode", name: "biquad filter", mixed: true },
    { factory: "createBufferSource", constructor: "AudioBufferSourceNode", name: "buffer source", mixed: true },
    { factory: "createOscillator", constructor: "OscillatorNode", name: "oscillator", mixed: true },
    { factory: "createDynamicsCompressor", constructor: "DynamicsCompressorNode", name: "dynamics compressor", mixed: true },
    { factory: "createAnalyser", constructor: "AnalyserNode", name: "analyser", mixed: false },
    { factory: "createDelay", constructor: "DelayNode", name: "delay", mixed: false },
    { factory: "createConvolver", constructor: "ConvolverNode", name: "convolver", mixed: false },
    { factory: "createWaveShaper", constructor: "WaveShaperNode", name: "wave shaper", mixed: false },
    { factory: "createChannelSplitter", constructor: "ChannelSplitterNode", name: "channel splitter", mixed: false },
    { factory: "createChannelMerger", constructor: "ChannelMergerNode", name: "channel merger", mixed: false },
    { factory: "createConstantSource", constructor: "ConstantSourceNode", name: "constant source", mixed: false },
    { factory: "createIIRFilter", constructor: "IIRFilterNode", name: "IIR filter", mixed: false },
    { factory: "createPeriodicWave", constructor: "PeriodicWave", name: "periodic wave", mixed: false },
    { factory: "createScriptProcessor", constructor: "ScriptProcessorNode", name: "script processor", mixed: false },
    { factory: "createMediaElementSource", constructor: "MediaElementAudioSourceNode", name: "media element source", mixed: false },
    { factory: "createMediaStreamSource", constructor: "MediaStreamAudioSourceNode", name: "media stream source", mixed: false },
    { factory: "createMediaStreamDestination", constructor: "MediaStreamAudioDestinationNode", name: "media stream destination", mixed: false }
  ];

  // src/runtime/audio.js
  var named5 = (name2, message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof globalThis.DOMException === "function") return new globalThis.DOMException(message, name2);
    const error = Error(message);
    error.name = name2;
    return error;
  };
  var host2 = (name2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const fn = globalThis[`__lingxiaAudio${name2}`];
    if (typeof fn !== "function") throw named5("NotSupportedError", "Web Audio is not available in this build");
    return fn;
  };
  var warn5 = (message) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return globalThis.__lingxiaWarn?.(`VIEW_AUDIO: ${message}`)};
  var fire = (target, type2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return target.dispatchEvent(new EventClass(type2))};
  var NODE = Object.freeze({ gain: 1, stereoPanner: 2, panner: 3, biquad: 4, source: 5, oscillator: 6, compressor: 7 });
  var REDUCTION = 255;
  var DESTINATION = 0;
  var LISTENER = 1;
  var FLT_MAX = 34028234663852886e22;
  var KEY = Symbol("audio");
  var finite3 = (value, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const number3 = Number(value);
    if (!Number.isFinite(number3)) throw TypeError(`${what}: the value is not a finite number`);
    return number3;
  };
  var time = (value, what) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const number3 = finite3(value, what);
    if (number3 < 0) throw RangeError(`${what}: the time is negative`);
    return number3;
  };
  var _AudioParam_instances, op_fn;
  var AudioParam = class {
    constructor(key, context, node, index, defaultValue, minValue, maxValue, automationRate) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateAdd(this, _AudioParam_instances);
      if (key !== KEY) throw TypeError("Illegal constructor");
      Object.defineProperties(this, {
        [KEY]: { value: { context, node, index } },
        defaultValue: { value: defaultValue, enumerable: true },
        minValue: { value: minValue, enumerable: true },
        maxValue: { value: maxValue, enumerable: true }
      });
      this.automationRate = automationRate;
    }
    get value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { context, node, index } = this[KEY];
      const value = host2("Value")(context[KEY].id, node, index);
      return Number.isNaN(value) ? this.defaultValue : value;
    }
    set value(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _AudioParam_instances, op_fn).call(this, 7, 0, finite3(value, "AudioParam.value"), 0);
    }
    setValueAtTime(value, startTime) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 0, time(startTime, "setValueAtTime"), finite3(value, "setValueAtTime"), 0);
    }
    linearRampToValueAtTime(value, endTime) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 1, time(endTime, "linearRampToValueAtTime"), finite3(value, "linearRampToValueAtTime"), 0);
    }
    exponentialRampToValueAtTime(value, endTime) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const number3 = finite3(value, "exponentialRampToValueAtTime");
      if (number3 === 0) throw RangeError("exponentialRampToValueAtTime: the value is 0");
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 2, time(endTime, "exponentialRampToValueAtTime"), number3, 0);
    }
    setTargetAtTime(target, startTime, timeConstant) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const constant = finite3(timeConstant, "setTargetAtTime");
      if (constant < 0) throw RangeError("setTargetAtTime: the time constant is negative");
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 3, time(startTime, "setTargetAtTime"), finite3(target, "setTargetAtTime"), constant);
    }
    setValueCurveAtTime(values, startTime, duration2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const length4 = values?.length ?? 0;
      if (length4 < 2) throw named5("InvalidStateError", "setValueCurveAtTime: the curve needs at least two values");
      const span = finite3(duration2, "setValueCurveAtTime");
      if (span <= 0) throw RangeError("setValueCurveAtTime: the duration is not positive");
      const curve = Float32Array.from(values, (v, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return finite3(v, `setValueCurveAtTime: values[${i}]`)});
      const { context, node, index } = this[KEY];
      const own2 = context[KEY];
      if (own2.closed) return this;
      const error = host2("Curve")(own2.id, node, index, time(startTime, "setValueCurveAtTime"), span, new Uint8Array(curve.buffer));
      if (error) throw named5(error.slice(0, error.indexOf(":")), error.slice(error.indexOf(":") + 2));
      return this;
    }
    cancelScheduledValues(cancelTime) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 5, time(cancelTime, "cancelScheduledValues"), 0, 0);
    }
    cancelAndHoldAtTime(cancelTime) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return __privateMethod(this, _AudioParam_instances, op_fn).call(this, 6, time(cancelTime, "cancelAndHoldAtTime"), 0, 0);
    }
  };
  _AudioParam_instances = new WeakSet();
  op_fn = function(op, when, value, extra) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { context, node, index } = this[KEY];
    const own2 = context[KEY];
    if (own2.closed) return this;
    const error = host2("Param")(own2.id, node, index, op, when, value, extra);
    if (error) throw named5(error.slice(0, error.indexOf(":")), error.slice(error.indexOf(":") + 2));
    return this;
  };
  var param = (context, node, index, value, min = -FLT_MAX, max = FLT_MAX, rate = "a-rate") => {if(__lx_load(__lx_abort,0))throw __lx_abort;return new AudioParam(KEY, context, node, index, value, min, max, rate)};
  var buffers = typeof FinalizationRegistry === "function" ? new FinalizationRegistry((id) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    try {
      host2("BufferFree")(id);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
    }
  }) : null;
  var AudioBuffer = class {
    constructor(options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { length: length4, numberOfChannels = 1, sampleRate } = options3 ?? {};
      const channels3 = Number(numberOfChannels) >>> 0, frames = Number(length4) >>> 0, rate = Number(sampleRate);
      if (channels3 < 1 || channels3 > 2) throw named5("NotSupportedError", `AudioBuffer: ${numberOfChannels} channels; View audio buffers hold 1 or 2`);
      if (frames < 1) throw named5("NotSupportedError", "AudioBuffer: the length is 0");
      if (!(rate >= 3e3 && rate <= 768e3)) throw named5("NotSupportedError", `AudioBuffer: sampleRate ${sampleRate} is outside 3000\u2013768000`);
      const id = options3?.[KEY] ?? host2("Buffer")(channels3, frames, rate);
      if (!id) throw named5("QuotaExceededError", "AudioBuffer: the page's audio would pass 128 MiB; long or cross-page music plays through lx.audio in Logic");
      Object.defineProperty(this, KEY, { value: { id, channels: channels3, frames, rate, arrays: [], dirty: false } });
      buffers?.register(this, id);
    }
    get sampleRate() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].rate;
    }
    get length() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].frames;
    }
    get duration() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].frames / this[KEY].rate;
    }
    get numberOfChannels() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].channels;
    }
    getChannelData(channel) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      var _a2;
      const own2 = this[KEY];
      const at = Number(channel) >>> 0;
      if (at >= own2.channels) throw named5("IndexSizeError", `getChannelData: channel ${channel} of ${own2.channels}`);
      own2.dirty = true;
      return (_a2 = own2.arrays)[at] ?? (_a2[at] = new Float32Array(host2("BufferRead")(own2.id, at)));
    }
    copyFromChannel(destination, channel, start = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = this.getChannelData(channel);
      const from = Number(start) >>> 0;
      if (from < data.length) destination.set(data.subarray(from, from + destination.length));
    }
    copyToChannel(source3, channel, start = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const data = this.getChannelData(channel);
      const from = Number(start) >>> 0;
      if (from < data.length) data.set(source3.subarray(0, data.length - from), from);
    }
  };
  function acquire(buffer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = buffer[KEY];
    if (!own2.dirty) return own2.id;
    own2.arrays.forEach((array, channel) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (array) host2("BufferWrite")(own2.id, channel, new Uint8Array(array.buffer, array.byteOffset, array.byteLength));
    });
    own2.dirty = false;
    return own2.id;
  }
  var nodes = typeof FinalizationRegistry === "function" ? new FinalizationRegistry(({ own: own2, node }) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!own2.closed) try {
      host2("Release")(own2.id, node);
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
    }
  }) : null;
  var contexts = /* @__PURE__ */ new Map();
  var AudioNode = class _AudioNode extends TargetClass {
    constructor(key, context, kind, inputs, outputs) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (key !== KEY) throw TypeError("Illegal constructor");
      super();
      const own2 = context[KEY];
      const node = kind === DESTINATION ? DESTINATION : own2.closed ? 0 : host2("Node")(own2.id, kind);
      if (kind !== DESTINATION && !own2.closed && !node) throw named5("NotSupportedError", "the context holds too many nodes");
      Object.defineProperties(this, {
        [KEY]: { value: { node, own: own2 } },
        context: { value: context, enumerable: true },
        numberOfInputs: { value: inputs, enumerable: true },
        numberOfOutputs: { value: outputs, enumerable: true }
      });
      this.channelCount = 2;
      this.channelCountMode = "max";
      this.channelInterpretation = "speakers";
      if (node) {
        own2.nodes.set(node, typeof WeakRef === "function" ? new WeakRef(this) : { deref: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return this} });
        nodes?.register(this, { own: own2, node });
      }
    }
    connect(destination, output = 0, input = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (destination instanceof AudioParam) {
        const target = destination[KEY];
        if (target.context !== this.context) throw named5("InvalidAccessError", "connect: the AudioParam belongs to another AudioContext");
        if (target.node === LISTENER) throw named5("NotSupportedError", "connect: the AudioListener's params take no input in View audio; automate them");
        if (Number(output) !== 0) throw named5("IndexSizeError", "connect: View audio nodes have one output");
        if (this.numberOfOutputs === 0) throw named5("IndexSizeError", "connect: this node has no output");
        const { own: own3, node: node2 } = this[KEY];
        if (!own3.closed) host2("Connect")(own3.id, node2, target.node, target.index);
        return void 0;
      }
      if (!(destination instanceof _AudioNode)) throw TypeError("connect: the destination is not an AudioNode");
      if (destination.context !== this.context) throw named5("InvalidAccessError", "connect: the destination belongs to another AudioContext");
      if (Number(output) !== 0 || Number(input) !== 0) throw named5("IndexSizeError", "connect: View audio nodes have one input and one output");
      if (this.numberOfOutputs === 0) throw named5("IndexSizeError", "connect: this node has no output");
      const { own: own2, node } = this[KEY];
      if (!own2.closed) host2("Connect")(own2.id, node, destination[KEY].node, -1);
      return destination;
    }
    disconnect(destination) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { own: own2, node } = this[KEY];
      if (own2.closed) return;
      if (destination === void 0 || typeof destination === "number") host2("Disconnect")(own2.id, node, -1, -1);
      else if (destination instanceof _AudioNode) host2("Disconnect")(own2.id, node, destination[KEY].node, -1);
      else if (destination instanceof AudioParam) host2("Disconnect")(own2.id, node, destination[KEY].node, destination[KEY].index);
      else throw TypeError("disconnect: the destination is not an AudioNode or AudioParam");
    }
  };
  var AudioDestinationNode = class extends AudioNode {
    constructor(key, context) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(key, context, DESTINATION, 1, 0);
    }
    get maxChannelCount() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return 2;
    }
  };
  var GainNode = class extends AudioNode {
    constructor(context, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.gain, 1, 1);
      this.gain = param(context, this[KEY].node, 0, 1);
      if (options3?.gain !== void 0) this.gain.value = options3.gain;
    }
  };
  var StereoPannerNode = class extends AudioNode {
    constructor(context, options3) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.stereoPanner, 1, 1);
      this.pan = param(context, this[KEY].node, 0, 0, -1, 1);
      if (options3?.pan !== void 0) this.pan.value = options3.pan;
    }
  };
  var DISTANCE = { linear: 0, inverse: 1, exponential: 2 };
  var _PannerNode_instances, send_fn, number_fn;
  var PannerNode = class extends AudioNode {
    constructor(context, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.panner, 1, 1);
      __privateAdd(this, _PannerNode_instances);
      const node = this[KEY].node;
      Object.assign(this[KEY], {
        panningModel: "equalpower",
        distanceModel: "inverse",
        refDistance: 1,
        maxDistance: 1e4,
        rolloffFactor: 1,
        coneInnerAngle: 360,
        coneOuterAngle: 360,
        coneOuterGain: 0
      });
      ["positionX", "positionY", "positionZ", "orientationX", "orientationY", "orientationZ"].forEach((name2, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        this[name2] = param(context, node, i, i === 3 ? 1 : 0);
        if (options3[name2] !== void 0) this[name2].value = options3[name2];
      });
      for (const name2 of ["panningModel", "distanceModel", "refDistance", "maxDistance", "rolloffFactor", "coneInnerAngle", "coneOuterAngle", "coneOuterGain"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (options3[name2] !== void 0) this[name2] = options3[name2];
      }
      __privateMethod(this, _PannerNode_instances, send_fn).call(this);
    }
    // HRTF is accepted and mixed equal-power: games ask for it, and it is not worth a log.
    get panningModel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].panningModel;
    }
    set panningModel(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (value === "equalpower" || value === "HRTF") this[KEY].panningModel = value;
    }
    get distanceModel() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].distanceModel;
    }
    set distanceModel(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (value in DISTANCE) {
        this[KEY].distanceModel = value;
        __privateMethod(this, _PannerNode_instances, send_fn).call(this);
      }
    }
    get refDistance() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].refDistance;
    }
    set refDistance(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "refDistance", value, (v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v >= 0});
    }
    get maxDistance() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].maxDistance;
    }
    set maxDistance(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "maxDistance", value, (v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v > 0});
    }
    get rolloffFactor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].rolloffFactor;
    }
    set rolloffFactor(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "rolloffFactor", value, (v) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return v >= 0});
    }
    get coneInnerAngle() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].coneInnerAngle;
    }
    set coneInnerAngle(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "coneInnerAngle", value, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return true});
    }
    get coneOuterAngle() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].coneOuterAngle;
    }
    set coneOuterAngle(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "coneOuterAngle", value, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return true});
    }
    get coneOuterGain() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].coneOuterGain;
    }
    set coneOuterGain(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const number3 = finite3(value, "coneOuterGain");
      if (number3 < 0 || number3 > 1) throw named5("InvalidStateError", "coneOuterGain is outside [0, 1]");
      __privateMethod(this, _PannerNode_instances, number_fn).call(this, "coneOuterGain", number3, () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return true});
    }
    setPosition(x, y, z) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = this.context.currentTime;
      this.positionX.setValueAtTime(x, now3);
      this.positionY.setValueAtTime(y, now3);
      this.positionZ.setValueAtTime(z, now3);
    }
    setOrientation(x, y, z) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = this.context.currentTime;
      this.orientationX.setValueAtTime(x, now3);
      this.orientationY.setValueAtTime(y, now3);
      this.orientationZ.setValueAtTime(z, now3);
    }
  };
  _PannerNode_instances = new WeakSet();
  send_fn = function() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const own2 = this[KEY];
    if (own2.own.closed) return;
    host2("Panner")(own2.own.id, own2.node, JSON.stringify([
      DISTANCE[own2.distanceModel],
      own2.refDistance,
      own2.maxDistance,
      own2.rolloffFactor,
      own2.coneInnerAngle,
      own2.coneOuterAngle,
      own2.coneOuterGain
    ]));
  };
  number_fn = function(name2, value, valid) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const number3 = finite3(value, name2);
    if (!valid(number3)) throw RangeError(`${name2}: ${value} is out of range`);
    this[KEY][name2] = number3;
    __privateMethod(this, _PannerNode_instances, send_fn).call(this);
  };
  var FILTER2 = { lowpass: 0, highpass: 1, bandpass: 2, lowshelf: 3, highshelf: 4, peaking: 5, notch: 6, allpass: 7 };
  var BiquadFilterNode = class extends AudioNode {
    constructor(context, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.biquad, 1, 1);
      const node = this[KEY].node, nyquist = context.sampleRate / 2;
      this.frequency = param(context, node, 0, 350, 0, nyquist);
      this.detune = param(context, node, 1, 0, -153600, 153600);
      this.Q = param(context, node, 2, 1);
      this.gain = param(context, node, 3, 0, -FLT_MAX, 1541);
      this[KEY].type = "lowpass";
      for (const name2 of ["frequency", "detune", "Q", "gain"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (options3[name2] !== void 0) this[name2].value = options3[name2];}
      if (options3.type !== void 0) this.type = options3.type;
    }
    get type() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].type;
    }
    set type(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!(value in FILTER2)) return;
      this[KEY].type = value;
      const { own: own2, node } = this[KEY];
      if (!own2.closed) host2("Set")(own2.id, node, 4, FILTER2[value], 0, 0);
    }
  };
  var pendingSources = /* @__PURE__ */ new WeakSet();
  var DynamicsCompressorNode = class extends AudioNode {
    constructor(context, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.compressor, 1, 1);
      const node = this[KEY].node;
      this.threshold = param(context, node, 0, -24, -100, 0, "k-rate");
      this.knee = param(context, node, 1, 30, 0, 40, "k-rate");
      this.ratio = param(context, node, 2, 12, 1, 20, "k-rate");
      this.attack = param(context, node, 3, 3e-3, 0, 1, "k-rate");
      this.release = param(context, node, 4, 0.25, 0, 1, "k-rate");
      for (const name2 of ["threshold", "knee", "ratio", "attack", "release"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (options3[name2] !== void 0) this[name2].value = options3[name2];}
    }
    /** The gain reduction now, in dB. */
    get reduction() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { own: own2, node } = this[KEY];
      return own2.closed ? 0 : host2("Value")(own2.id, node, REDUCTION);
    }
  };
  var AudioScheduledSourceNode = class extends AudioNode {
    constructor(key, context, kind) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(key, context, kind, 0, 1);
      this[KEY].started = false;
    }
    start(when = 0, offset, duration2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      if (own2.started) throw named5("InvalidStateError", "start: a source starts once; make a new one for each play");
      const at = time(when, "start");
      const from = offset === void 0 ? 0 : time(offset, "start: offset");
      const span = duration2 === void 0 ? -1 : time(duration2, "start: duration");
      own2.started = true;
      this.beforeStart?.();
      if (!own2.own.closed) host2("Start")(own2.own.id, own2.node, at, from, span);
      pendingSources.add(this);
      own2.own.playing.add(this);
    }
    stop(when = 0) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      if (!own2.started) throw named5("InvalidStateError", "stop: the source has not started");
      if (!own2.own.closed) host2("Stop")(own2.own.id, own2.node, time(when, "stop"));
    }
  };
  handlerProperty(AudioScheduledSourceNode, "ended");
  var _AudioBufferSourceNode_instances, loop_fn;
  var AudioBufferSourceNode = class extends AudioScheduledSourceNode {
    constructor(context, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.source);
      __privateAdd(this, _AudioBufferSourceNode_instances);
      const node = this[KEY].node;
      this.playbackRate = param(context, node, 0, 1, -FLT_MAX, FLT_MAX, "k-rate");
      this.detune = param(context, node, 1, 0, -FLT_MAX, FLT_MAX, "k-rate");
      Object.assign(this[KEY], { buffer: null, loop: false, loopStart: 0, loopEnd: 0 });
      if (options3.buffer !== void 0) this.buffer = options3.buffer;
      for (const name2 of ["loop", "loopStart", "loopEnd"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (options3[name2] !== void 0) this[name2] = options3[name2];}
      for (const name2 of ["playbackRate", "detune"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (options3[name2] !== void 0) this[name2].value = options3[name2];}
    }
    get buffer() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].buffer;
    }
    set buffer(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (value !== null && !(value instanceof AudioBuffer)) throw TypeError("buffer: not an AudioBuffer");
      const own2 = this[KEY];
      if (own2.buffer && value) throw named5("InvalidStateError", "buffer: a source takes one buffer");
      own2.buffer = value;
      if (!own2.own.closed) host2("Set")(own2.own.id, own2.node, 1, value ? acquire(value) : 0, 0, 0);
    }
    beforeStart() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const { buffer, own: own2, node } = this[KEY];
      if (buffer?.[KEY].dirty && !own2.closed) host2("Set")(own2.id, node, 1, acquire(buffer), 0, 0);
    }
    get loop() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].loop;
    }
    set loop(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this[KEY].loop = !!value;
      __privateMethod(this, _AudioBufferSourceNode_instances, loop_fn).call(this);
    }
    get loopStart() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].loopStart;
    }
    set loopStart(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this[KEY].loopStart = finite3(value, "loopStart");
      __privateMethod(this, _AudioBufferSourceNode_instances, loop_fn).call(this);
    }
    get loopEnd() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].loopEnd;
    }
    set loopEnd(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      this[KEY].loopEnd = finite3(value, "loopEnd");
      __privateMethod(this, _AudioBufferSourceNode_instances, loop_fn).call(this);
    }
  };
  _AudioBufferSourceNode_instances = new WeakSet();
  loop_fn = function() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const { own: own2, node, loop, loopStart, loopEnd } = this[KEY];
    if (!own2.closed) host2("Set")(own2.id, node, 2, loop ? 1 : 0, loopStart, loopEnd);
  };
  var WAVE = { sine: 0, square: 1, sawtooth: 2, triangle: 3 };
  var OscillatorNode = class extends AudioScheduledSourceNode {
    constructor(context, options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      super(KEY, contextOf(context), NODE.oscillator);
      const node = this[KEY].node, nyquist = context.sampleRate / 2;
      this.frequency = param(context, node, 0, 440, -nyquist, nyquist);
      this.detune = param(context, node, 1, 0, -153600, 153600);
      this[KEY].type = "sine";
      for (const name2 of ["frequency", "detune"]) {if(__lx_load(__lx_abort,0))throw __lx_abort;if (options3[name2] !== void 0) this[name2].value = options3[name2];}
      if (options3.type !== void 0) this.type = options3.type;
    }
    get type() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].type;
    }
    set type(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (value === "custom") throw named5("InvalidStateError", "type: 'custom' needs setPeriodicWave, which View audio lacks");
      if (!(value in WAVE)) return;
      this[KEY].type = value;
      const { own: own2, node } = this[KEY];
      if (!own2.closed) host2("Set")(own2.id, node, 3, WAVE[value], 0, 0);
    }
  };
  var AudioListener = class {
    constructor(key, context) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (key !== KEY) throw TypeError("Illegal constructor");
      ["positionX", "positionY", "positionZ", "forwardX", "forwardY", "forwardZ", "upX", "upY", "upZ"].forEach((name2, i) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return Object.defineProperty(this, name2, { value: param(context, LISTENER, i, i === 5 ? -1 : i === 7 ? 1 : 0), enumerable: true })});
      Object.defineProperty(this, KEY, { value: context });
    }
    setPosition(x, y, z) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = this[KEY].currentTime;
      this.positionX.setValueAtTime(x, now3);
      this.positionY.setValueAtTime(y, now3);
      this.positionZ.setValueAtTime(z, now3);
    }
    setOrientation(x, y, z, ux, uy, uz) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const now3 = this[KEY].currentTime;
      this.forwardX.setValueAtTime(x, now3);
      this.forwardY.setValueAtTime(y, now3);
      this.forwardZ.setValueAtTime(z, now3);
      this.upX.setValueAtTime(ux, now3);
      this.upY.setValueAtTime(uy, now3);
      this.upZ.setValueAtTime(uz, now3);
    }
  };
  function contextOf(context) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!(context instanceof AudioContext)) throw TypeError("the first argument is not an AudioContext");
    return context;
  }
  var PENDING_WARN_MS = 2e3;
  var AudioContext = class extends TargetClass {
    constructor(options3 = {}) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (!inPageTask()) {
        warn5("an AudioContext was made at module scope, where no page owns it; make it in a handler or effect");
        throw named5("InvalidStateError", "AudioContext: no page task is running; make it in a handler or effect");
      }
      super();
      const hint = options3.latencyHint ?? "interactive";
      const seconds = typeof hint === "number" ? hint : hint === "playback" ? 0.1 : hint === "balanced" ? 0.05 : 0;
      const opened2 = JSON.parse(host2("Open")(seconds));
      if (options3.sampleRate !== void 0 && Number(options3.sampleRate) !== opened2.sampleRate) {
        host2("State")(opened2.id, 3);
        throw named5("NotSupportedError", `AudioContext: sampleRate is the device's (${opened2.sampleRate}); View audio does not resample the output`);
      }
      const own2 = { id: opened2.id, state: opened2.state, closed: false, nodes: /* @__PURE__ */ new Map(), playing: /* @__PURE__ */ new Set(), resumes: [], decodes: /* @__PURE__ */ new Map(), context: this };
      Object.defineProperties(this, {
        [KEY]: { value: own2 },
        sampleRate: { value: opened2.sampleRate, enumerable: true },
        baseLatency: { value: opened2.baseLatency, enumerable: true }
      });
      this.outputLatency = opened2.outputLatency;
      Object.defineProperties(this, {
        destination: { value: new AudioDestinationNode(KEY, this), enumerable: true },
        listener: { value: new AudioListener(KEY, this), enumerable: true }
      });
      contexts.set(own2.id, own2);
    }
    get currentTime() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      return own2.closed ? own2.closedAt ?? 0 : host2("Time")(own2.id);
    }
    get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return this[KEY].state;
    }
    resume() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      if (own2.closed) return Promise.reject(named5("InvalidStateError", "resume: the AudioContext is closed"));
      const state2 = host2("State")(own2.id, 1);
      setState(own2, state2);
      if (state2 === "running") return Promise.resolve();
      return new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const entry = { resolve, reject, timer: null };
        entry.timer = globalThis.setTimeout?.(() => {if(__lx_load(__lx_abort,0))throw __lx_abort;
          if (own2.resumes.includes(entry)) warn5(`resume() has waited ${PENDING_WARN_MS / 1e3} s while the context is ${own2.state}; it settles when the page shows again or the interruption ends. Don't await it before drawing or input`);
        }, PENDING_WARN_MS);
        own2.resumes.push(entry);
      });
    }
    suspend() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      if (own2.closed) return Promise.reject(named5("InvalidStateError", "suspend: the AudioContext is closed"));
      setState(own2, host2("State")(own2.id, 2));
      return Promise.resolve();
    }
    close() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      if (own2.closed) return Promise.reject(named5("InvalidStateError", "close: the AudioContext is already closed"));
      own2.closedAt = this.currentTime;
      host2("State")(own2.id, 3);
      closed(own2);
      return Promise.resolve();
    }
    createBuffer(numberOfChannels, length4, sampleRate) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return new AudioBuffer({ numberOfChannels, length: length4, sampleRate });
    }
    decodeAudioData(audioData, successCallback, errorCallback) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      const fail4 = (error) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof errorCallback === "function") errorCallback(error);
        return Promise.reject(error);
      };
      if (!(audioData instanceof ArrayBuffer)) return fail4(TypeError("decodeAudioData: the data is not an ArrayBuffer"));
      if (own2.closed) return fail4(named5("InvalidStateError", "decodeAudioData: the AudioContext is closed"));
      const job = host2("Decode")(own2.id, new Uint8Array(audioData));
      if (!job) return fail4(named5("EncodingError", "decodeAudioData: the data could not be read"));
      return new Promise((resolve, reject) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return own2.decodes.set(job, { resolve, reject, successCallback, errorCallback })});
    }
  };
  handlerProperty(AudioContext, "statechange");
  function setState(own2, state2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (own2.state === state2) return;
    own2.state = state2;
    if (state2 === "running") {
      const resumes = own2.resumes.splice(0);
      for (const entry of resumes) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        globalThis.clearTimeout?.(entry.timer);
        entry.resolve();
      }
    }
    fire(own2.context, "statechange");
    session.recheck();
  }
  function closed(own2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    own2.closed = true;
    contexts.delete(own2.id);
    for (const entry of own2.resumes.splice(0)) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      globalThis.clearTimeout?.(entry.timer);
      entry.reject(named5("InvalidStateError", "resume: the AudioContext closed"));
    }
    for (const [, entry] of own2.decodes) {if(__lx_load(__lx_abort,0))throw __lx_abort;entry.reject(named5("InvalidStateError", "decodeAudioData: the AudioContext closed"));}
    own2.decodes.clear();
    own2.playing.clear();
    setState(own2, "closed");
  }
  var NODE_CLASSES = { GainNode, StereoPannerNode, PannerNode, BiquadFilterNode, DynamicsCompressorNode, AudioBufferSourceNode, OscillatorNode };
  for (const { factory, constructor, mixed } of AUDIO_NODES) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (!mixed) continue;
    const Node = NODE_CLASSES[constructor];
    Object.defineProperty(AudioContext.prototype, factory, { value() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return new Node(this);
    }, writable: true, configurable: true });
  }
  function audioEvents(list2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    for (const event of Array.isArray(list2) ? list2 : []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (event.decoded !== void 0) {
        for (const own3 of contexts.values()) {if(__lx_load(__lx_abort,0))throw __lx_abort;
          const entry = own3.decodes.get(event.decoded);
          if (!entry) continue;
          own3.decodes.delete(event.decoded);
          if (event.error) {
            const colon = event.error.indexOf(":");
            const error = named5(event.error.slice(0, colon), event.error.slice(colon + 2));
            if (typeof entry.errorCallback === "function") entry.errorCallback(error);
            entry.reject(error);
          } else {
            const buffer = new AudioBuffer({ numberOfChannels: event.channels, length: event.length, sampleRate: event.sampleRate, [KEY]: event.buffer });
            if (typeof entry.successCallback === "function") entry.successCallback(buffer);
            entry.resolve(buffer);
          }
        }
        continue;
      }
      const own2 = contexts.get(event.context);
      if (!own2) continue;
      if (event.state) setState(own2, event.state);
      for (const id of event.ended ?? []) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        const node = own2.nodes.get(id)?.deref();
        own2.nodes.delete(id);
        if (!node) continue;
        own2.playing.delete(node);
        try {
          host2("Release")(own2.id, id);
        } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
        }
        fire(node, "ended");
      }
    }
    session.recheck();
  }
  var SESSION_TYPES = ["auto", "ambient", "playback"];
  var AudioSession = class extends TargetClass {
    constructor(key) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (key !== KEY) throw TypeError("Illegal constructor");
      super();
      Object.defineProperty(this, KEY, { value: { state: null } });
    }
    get type() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      try {
        return host2("Session")(0, "");
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return "auto";
      }
    }
    set type(value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (SESSION_TYPES.includes(value)) host2("Session")(1, value);
    }
    get state() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      try {
        return host2("Session")(2, "");
      } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
        return "inactive";
      }
    }
    recheck() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const own2 = this[KEY];
      const state2 = this.state;
      if (own2.state !== null && own2.state !== state2) {
        own2.state = state2;
        fire(this, "statechange");
      }
      own2.state = state2;
    }
  };
  handlerProperty(AudioSession, "statechange");
  var session = new AudioSession(KEY);

  // src/runtime/webgpu/index.js
  var interfaces = { GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits, GPUSupportedFeatures, WGSLLanguageFeatures, GPUDevice, GPUQueue, GPUDeviceLostInfo };
  function loseGpu(why = "lxdev page lose-device") {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const ended = loseGpuCanvases("the device was lost");
    const devices = loseGpuDevices(why);
    return JSON.stringify({ ended, devices });
  }
  function installTestHook() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (globalThis.__lingxiaGpuTest !== true || globalThis.__lingxiaWebGPUTest) return;
    Object.defineProperty(globalThis, "__lingxiaWebGPUTest", { value: Object.freeze({ gpu, interfaces, liveDevices }), configurable: true });
  }

  // src/host.js
  globalThis.__lingxiaRegisterCatalogue = registerLanguageCatalogue;
  function unboundFieldText(kind, iso3, opts) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    if (typeof iso3 !== "string") return "";
    try {
      if (kind !== "date" && kind !== "time") return iso3;
      const env = envOf(page.committed?.view);
      return fieldText(kind, iso3, {
        seconds: opts?.seconds === true,
        language: opts?.language || env?.language,
        hourCycle: opts?.hourCycle || env?.hourCycle
      }).displayValue;
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return iso3;
    }
  }
  function pageLeft() {if(__lx_load(__lx_abort,0))throw __lx_abort;
    const picker2 = hasPicker();
    if (picker2) closePicker();
    const popovers = closePassing();
    return picker2 || popovers;
  }
  function reading(buffer) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    setEnvReads(envReads());
    return buffer;
  }
  var navigator = Object.freeze({
    get userAgent() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      const host3 = globalThis.__lingxiaViewHost;
      return `LingXia/${host3?.version ?? "0"} (${host3?.platform ?? "unknown"})`;
    },
    get language() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return envOf(page.committed?.view)?.language || "en";
    },
    get languages() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return Object.freeze([this.language]);
    },
    audioSession: session
  });
  var WorkerGlobalScope = class {
    constructor() {if(__lx_load(__lx_abort,0))throw __lx_abort;
      throw TypeError("Illegal constructor");
    }
    static [Symbol.hasInstance](value) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      return value === globalThis;
    }
  };
  var scopeListeners = /* @__PURE__ */ new Map();
  var scopeEvents = {
    addEventListener(type2, listener) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      if (typeof listener !== "function" && typeof listener?.handleEvent !== "function") return;
      if (!scopeListeners.has(type2)) scopeListeners.set(type2, /* @__PURE__ */ new Set());
      scopeListeners.get(type2).add(listener);
    },
    removeEventListener(type2, listener) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      scopeListeners.get(type2)?.delete(listener);
    },
    dispatchEvent(event) {if(__lx_load(__lx_abort,0))throw __lx_abort;
      for (const listener of [...scopeListeners.get(event.type) ?? []]) {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (typeof listener === "function") listener.call(globalThis, event);
        else listener.handleEvent(event);
      }
      return !event.defaultPrevented;
    }
  };
  function publishHost(render2, catalog2, page2) {if(__lx_load(__lx_abort,0))throw __lx_abort;
    setActionPage(page2);
    installTestHook();
    Object.assign(globalThis, {
      __lingxiaRender: render2,
      __lingxiaDescribe: describe,
      __lingxiaPrepare: (...args) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reading(prepare(...args))},
      __lingxiaPrepareWindows: (windows) => {if(__lx_load(__lx_abort,0))throw __lx_abort;return reading(prepareWindows(windows))},
      __lingxiaTakeMovedAnchors: takeMovedAnchors,
      __lingxiaCommit: commit,
      __lingxiaDiscard: discard,
      __lingxiaReset: reset,
      __lingxiaDispatch: dispatch2,
      __lingxiaAudioEvents: audioEvents,
      __lingxiaCreateView: createView,
      __lingxiaSyncData: syncData,
      __lingxiaConfigureActions: configureActions,
      __lingxiaTakeViewEvents: takeViewEvents,
      __lingxiaReceiveActionResponse: receiveActionResponse,
      __lingxiaTakeActionErrors: takeActionErrors,
      __lingxiaTakeHandlerFailure: takeHandlerFailure,
      __lingxiaSetLoudFailures: setLoudFailures,
      __lingxiaReleasePress: releasePress,
      __lingxiaRepeatPress: repeatPress,
      __lingxiaEndRepeat: endRepeat,
      __lingxiaRequestLeave: requestLeave,
      __lingxiaEnvReads: envReads,
      __lingxiaSetNow: setNow,
      __lingxiaPageTasks: setPageTasks,
      __lingxiaRunYields: runYields,
      __lingxiaLongTask: longTask,
      __lingxiaGpuCanvasVisible: gpuCanvasVisible,
      __lingxiaGpuCanvasLose: loseGpu,
      __lingxiaTakeKeyCommands: takeKeyCommands,
      __lingxiaKeyCommand: keyCommand,
      __lingxiaRunTimers: runTimers,
      __lingxiaTimerDue: timerDue,
      __lingxiaTimersChanged: timersChanged,
      __lingxiaAutomationAction: automationAction,
      __lingxiaTakeAutomationResults: takeAutomationResults,
      __lingxiaOverlayTimer: overlayTimer,
      __lingxiaTakeOverlayTimers: takeOverlayTimers,
      __lingxiaEscape: escapeOverlay,
      __lingxiaPageLeft: pageLeft,
      __lingxiaInterest: interest,
      __lingxiaDismissHints: dismissHints,
      __lingxiaCloseAfter: closeAfterExpired,
      __lingxiaFonts: takeFonts,
      __lingxiaProbeListRow: probeListRow,
      __lingxiaOpenPicker: openPicker,
      __lingxiaPickerKey: pickerKey,
      __lingxiaClosePicker: closePicker,
      __lingxiaTakePickerResults: takePickerResults,
      __lingxiaPickerIdentity: pickerIdentity,
      __lingxiaOwnedOverlays: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return JSON.stringify({ picker: pickerIdentity(), popovers: ownedPopovers() })},
      __lingxiaCloseOrphans: (picker2, ids2) => {if(__lx_load(__lx_abort,0))throw __lx_abort;
        if (picker2) closePicker();
        closeOrphans(ids2);
      },
      __lingxiaTakeFrameMeasures: takeFrameMeasures,
      __lingxiaFrameMeasured: frameMeasured,
      __lingxiaWireAck: wireAck,
      __lingxiaTakeReveals: takeReveals,
      __lingxiaTakeHaptic: takeHaptic,
      __lingxiaEvalSpans: takeSpans,
      __lingxiaTakeCanvas: takeCanvas,
      __lingxiaCanvasFrame: canvasFrame,
      __lingxiaCanvasRepaint: canvasRepaint,
      __lingxiaCanvasPicture: canvasPicture,
      __lingxiaFetchDone: fetchDone,
      __lingxiaTakeLowered: takeLowered,
      __lingxiaSeedLowered: seedLowered,
      __lingxiaFieldText: unboundFieldText,
      // Read as `__lingxiaRendering.site`, a property: after an abort every guest function throws at
      // its checkpoint. Cleared when a render completes, so it names only a render that never returned.
      __lingxiaRendering: render,
      __lingxiaThrown: takeThrown,
      // Testing only: the component functions the committed render called.
      __lingxiaLastRenderComponents: () => {if(__lx_load(__lx_abort,0))throw __lx_abort;return page.committed?.components ?? 0}
    });
    globalThis.Path2D ?? (globalThis.Path2D = Path2D);
    globalThis.ImageData ?? (globalThis.ImageData = ImageData);
    if (catalog2 !== void 0) globalThis.__lingxiaActionCatalog = catalog2;
  }
  if (!globalThis.performance) globalThis.performance = performance;
  else if (globalThis.performance.now !== performance.now) {
    try {
      Object.defineProperty(globalThis.performance, "now", { value: performance.now, configurable: true, writable: true });
    } catch {if(__lx_load(__lx_abort,0))throw __lx_abort;
      globalThis.performance = performance;
    }
  }
  var scope = {
    self: globalThis,
    WorkerGlobalScope,
    ...scopeEvents,
    navigator,
    location,
    fetch,
    Headers,
    Request,
    Response,
    Event: EventClass,
    EventTarget: TargetClass,
    DOMException: DOMExceptionClass,
    scheduler,
    OffscreenCanvas,
    AudioContext,
    AudioNode,
    AudioParam,
    AudioBuffer,
    AudioScheduledSourceNode,
    AudioBufferSourceNode,
    OscillatorNode,
    GainNode,
    StereoPannerNode,
    PannerNode,
    BiquadFilterNode,
    DynamicsCompressorNode,
    AudioDestinationNode,
    AudioListener,
    AudioSession
  };
  for (const [name2, value] of Object.entries(scope)) {if(__lx_load(__lx_abort,0))throw __lx_abort;globalThis[name2] ?? (globalThis[name2] = value);}
  var _a, _b;
  if (typeof globalThis.URL === "function") {
    (_a = globalThis.URL).createObjectURL ?? (_a.createObjectURL = createObjectURL);
    (_b = globalThis.URL).revokeObjectURL ?? (_b.revokeObjectURL = revokeObjectURL);
  }

  // <stdin>
  Object.assign(globalThis, internal_exports, { __lingxiaPublish: publishHost });
})();
