// Node (unit tests): `lx` is a live binding, so `setLx` from `@lingxia/logic/testing` reaches
// modules that imported it before the test ran.
import { LxError } from "@lingxia/logic/error";

export let lx = globalThis.lx;
const pluginMocks = new Map();

function setLx(value) {
  lx = value;
  // A persisted store reaches lx.storage through the global, as in the Logic runtime.
  globalThis.lx = value;
}
export { format } from "./format.js";
export { packageText } from "./package-text.js";

function setPluginMock(alias, handlers) {
  if (typeof alias !== "string" || !alias.trim()) {
    throw new TypeError("setPluginMock(alias, handlers) requires a non-empty plugin alias");
  }
  if (handlers === null || handlers === undefined) {
    pluginMocks.delete(alias);
    return;
  }
  if (typeof handlers !== "object") {
    throw new TypeError("setPluginMock(alias, handlers) expects an object of handler functions");
  }
  const wrapped = Object.create(null);
  for (const [key, fn] of Object.entries(handlers)) {
    if (typeof fn === "function") {
      wrapped[key] = (...args) => Promise.resolve().then(() => fn(...args));
    }
  }
  const proxy = new Proxy(Object.freeze(wrapped), {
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
  pluginMocks.set(alias, proxy);
}

function clearPluginMocks() {
  pluginMocks.clear();
}

// `@lingxia/logic/testing` takes these from the registry, so the root exports only what Logic imports.
globalThis[Symbol.for("lingxia.logic.testHooks")] = Object.freeze({ setLx, setPluginMock, clearPluginMocks });

export async function requirePlugin(alias) {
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
