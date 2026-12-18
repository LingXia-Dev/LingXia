// For `lingxia dev` and `lxdev test` only: plugin mocks and the playground's grants.
(function () {
  const mocks = Object.create(null);    // alias -> mocked API (set by @lingxia/test)
  const grants = Object.create(null);   // pluginId -> host-granted `lx` members (dev playground)
  const shadowed = Object.create(null); // pluginId -> { key: own descriptor before the grant }
  const scopes = globalThis.__LX_PLUGIN_SCOPES__;

  globalThis.__LX_SET_PLUGIN_MOCK__ = function (alias, api) {
    if (typeof alias !== "string" || !alias.trim()) {
      throw new TypeError("__LX_SET_PLUGIN_MOCK__: plugin alias must be a non-empty string");
    }
    const key = alias.trim();
    if (api === undefined || api === null) {
      delete mocks[key];
    } else {
      mocks[key] = api;
    }
  };

  const loadPlugin = globalThis.requirePlugin;
  globalThis.requirePlugin = async function requirePlugin(name) {
    const key = typeof name === "string" ? name.trim() : "";
    if (key && Object.prototype.hasOwnProperty.call(mocks, key)) return mocks[key];
    return loadPlugin(name);
  };

  function isPlainObject(value) {
    if (value === null || typeof value !== "object") return false;
    const proto = Object.getPrototypeOf(value);
    return proto === Object.prototype || proto === null;
  }

  function define(target, key, value) {
    Object.defineProperty(target, key, { value, writable: true, enumerable: true, configurable: true });
  }

  // `grant`'s members over `inherited`, which keeps answering everything not granted.
  function layer(inherited, grant) {
    const merged = Object.create(inherited);
    for (const key of Object.keys(grant)) {
      define(merged, key, merge(inherited[key], grant[key]));
    }
    forward(merged, inherited);
    return merged;
  }

  // Inherited methods and accessors run against `inherited`, not the layer: a class-backed
  // member checks `this`.
  function forward(merged, inherited) {
    const own = Object.prototype.hasOwnProperty;
    let proto = inherited;
    while (proto && proto !== Object.prototype && proto !== Function.prototype) {
      for (const key of Object.getOwnPropertyNames(proto)) {
        if (key === "constructor" || own.call(merged, key)) continue;
        const desc = Object.getOwnPropertyDescriptor(proto, key);
        if (desc.get || desc.set) {
          Object.defineProperty(merged, key, {
            get: desc.get && (() => desc.get.call(inherited)),
            set: desc.set && ((value) => desc.set.call(inherited, value)),
            enumerable: desc.enumerable,
            configurable: true,
          });
        } else if (typeof desc.value === "function") {
          Object.defineProperty(merged, key, {
            value: desc.value.bind(inherited),
            writable: true,
            enumerable: desc.enumerable,
            configurable: true,
          });
        }
      }
      proto = Object.getPrototypeOf(proto);
    }
  }

  function merge(inherited, grant) {
    const extendable = inherited !== null && (typeof inherited === "object" || typeof inherited === "function");
    return extendable && isPlainObject(grant) ? layer(inherited, grant) : grant;
  }

  function restoreShadowed(pluginId, pluginLx) {
    const saved = shadowed[pluginId];
    if (!saved) return;
    for (const key of Object.keys(saved)) {
      if (saved[key]) {
        Object.defineProperty(pluginLx, key, saved[key]);
      } else {
        delete pluginLx[key];
      }
    }
    delete shadowed[pluginId];
  }

  // Re-applying first restores what the previous grant replaced, so a changed grant leaves nothing behind.
  globalThis.__LX_APPLY_PLUGIN_GRANTS__ = function (pluginId, pluginLx) {
    restoreShadowed(pluginId, pluginLx);
    const grant = grants[pluginId];
    if (!grant) return;
    const saved = Object.create(null);
    for (const key of Object.keys(grant)) {
      saved[key] = Object.getOwnPropertyDescriptor(pluginLx, key);
      define(pluginLx, key, merge(pluginLx[key], grant[key]));
    }
    shadowed[pluginId] = saved;
  };

  // Dev only: `lx` members a host grants only to its plugin, which the plugin playground stands in for.
  globalThis.__LX_SET_PLUGIN_GRANTS__ = function (pluginId, grant) {
    if (typeof pluginId !== "string" || !pluginId.trim()) {
      const err = new TypeError("__LX_SET_PLUGIN_GRANTS__: plugin id must be a non-empty string");
      err.code = "E_INVALID_ARG";
      throw err;
    }
    const id = pluginId.trim();
    if (grant === undefined || grant === null) {
      delete grants[id];
    } else if (isPlainObject(grant)) {
      grants[id] = grant;
    } else {
      const err = new TypeError("__LX_SET_PLUGIN_GRANTS__: grants must be a plain object");
      err.code = "E_INVALID_ARG";
      throw err;
    }
    if (scopes[id]) globalThis.__LX_APPLY_PLUGIN_GRANTS__(id, scopes[id]);
  };
})();
