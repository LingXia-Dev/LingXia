// Node (unit tests): `lx` is a live binding, so `setLx` and `mount()` from `@lingxia/logic/testing`
// reach modules that imported `lx` before the test ran, including concurrent `mount()` calls.
import { AsyncLocalStorage } from "node:async_hooks";
import { LxError } from "@lingxia/logic/error";

const mountScope = new AsyncLocalStorage();
const activeMounts = new Set();
const pluginMocks = new Map();

let baseLx = globalThis.lx;
export let lx = baseLx;

function resolveActiveLx() {
  const scoped = mountScope.getStore();
  if (scoped && "lx" in scoped) return scoped.lx;
  if (activeMounts.size === 1) return activeMounts.values().next().value.lx;
  return baseLx;
}

const scopedLxProxy = new Proxy(Object.create(null), {
  get(_target, prop) {
    const current = resolveActiveLx();
    if (current == null) {
      throw new TypeError(
        `Cannot read lx.${String(prop)}: multiple pages with different lx mocks are mounted and no active page context or base setLx() is bound`,
      );
    }
    const value = Reflect.get(current, prop, current);
    return typeof value === "function" ? value.bind(current) : value;
  },
  has(_target, prop) {
    const current = resolveActiveLx();
    return current != null && prop in current;
  },
  ownKeys() {
    const current = resolveActiveLx();
    return current != null ? Reflect.ownKeys(current) : [];
  },
  getOwnPropertyDescriptor(_target, prop) {
    const current = resolveActiveLx();
    if (current == null) return undefined;
    const desc = Reflect.getOwnPropertyDescriptor(current, prop);
    if (desc) desc.configurable = true;
    return desc;
  },
});

function syncLxBinding() {
  const distinct = new Set();
  for (const token of activeMounts) distinct.add(token.lx);
  if (distinct.size === 0) {
    lx = baseLx;
  } else if (distinct.size === 1) {
    lx = distinct.values().next().value;
  } else {
    lx = scopedLxProxy;
  }
}

// Keep `globalThis.lx` context-aware for `format`, `packageText`, and `defineStore` persistence.
Object.defineProperty(globalThis, "lx", {
  configurable: true,
  enumerable: true,
  get() {
    return resolveActiveLx();
  },
  set(value) {
    baseLx = value;
    syncLxBinding();
  },
});

function setLx(value) {
  baseLx = value;
  syncLxBinding();
}

function enterMount(token) {
  activeMounts.add(token);
  syncLxBinding();
}

function leaveMount(token) {
  activeMounts.delete(token);
  syncLxBinding();
}

export { format } from "./format.js";
export { packageText } from "./package-text.js";

function buildPluginProxy(alias, handlers) {
  if (typeof alias !== "string" || !alias.trim()) {
    throw new TypeError("setPluginMock(alias, handlers) requires a non-empty plugin alias");
  }
  if (typeof handlers !== "object" || handlers === null) {
    throw new TypeError("setPluginMock(alias, handlers) expects an object of handler functions");
  }
  const wrapped = Object.create(null);
  for (const [key, fn] of Object.entries(handlers)) {
    if (typeof fn === "function") {
      wrapped[key] = (...args) => Promise.resolve().then(() => fn(...args));
    }
  }
  return new Proxy(Object.freeze(wrapped), {
    get(target, prop, receiver) {
      if (prop in target) return Reflect.get(target, prop, receiver);
      if (prop === "then" || typeof prop === "symbol") return undefined;
      return () =>
        Promise.reject(
          new LxError(`Plugin '${alias}.${prop}' is not mocked in Node`, {
            code: "E_NOT_SUPPORTED",
          }),
        );
    },
  });
}

function setPluginMock(alias, handlers) {
  if (typeof alias !== "string" || !alias.trim()) {
    throw new TypeError("setPluginMock(alias, handlers) requires a non-empty plugin alias");
  }
  if (handlers === null || handlers === undefined) {
    pluginMocks.delete(alias);
    return;
  }
  pluginMocks.set(alias, buildPluginProxy(alias, handlers));
}

function clearPluginMocks() {
  pluginMocks.clear();
}

// `@lingxia/logic/testing` takes these from the registry, so the root exports only what Logic imports.
globalThis[Symbol.for("lingxia.logic.testHooks")] = Object.freeze({
  setLx,
  setPluginMock,
  clearPluginMocks,
  buildPluginProxy,
  mountScope,
  enterMount,
  leaveMount,
});

export async function requirePlugin(alias) {
  const scoped = mountScope.getStore()?.plugins;
  if (scoped?.has(alias)) {
    return scoped.get(alias);
  }
  if (!scoped && activeMounts.size === 1) {
    const single = activeMounts.values().next().value.plugins;
    if (single?.has(alias)) return single.get(alias);
  }
  if (pluginMocks.has(alias)) {
    return pluginMocks.get(alias);
  }
  if (typeof globalThis.requirePlugin === "function") {
    return globalThis.requirePlugin(alias);
  }
  throw new LxError(
    `Plugin '${alias}' is not mocked in Node; pass { plugins: { ${alias}: { ... } } } to mount() or call setPluginMock()`,
    { code: "E_NOT_SUPPORTED" },
  );
}
export * from "@lingxia/logic/page";
export * from "@lingxia/logic/error";
