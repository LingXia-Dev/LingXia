// Plugin registry, mock hooks, and requirePlugin helper.
(function () {
  const registry = Object.create(null); // pluginId -> exported API
  const scopes = Object.create(null);   // pluginId -> scoped plugin `lx`
  const loaders = Object.create(null);  // alias -> pending Promise<string>
  const mocks = Object.create(null);    // alias -> mocked API (set by @lingxia/test)
  const grants = Object.create(null);   // pluginId -> host-granted `lx` members (dev playground)
  const shadowed = Object.create(null); // pluginId -> { key: own descriptor before the grant }

  function normalizeAlias(name) {
    if (typeof name !== "string") {
      const err = new TypeError("requirePlugin: plugin alias must be a string");
      err.code = "E_INVALID_ARG";
      throw err;
    }
    const trimmed = name.trim();
    if (!trimmed) {
      const err = new TypeError("requirePlugin: plugin alias must not be empty");
      err.code = "E_INVALID_ARG";
      throw err;
    }
    return trimmed;
  }

  globalThis.__LX_PLUGIN_REGISTRY__ = registry;
  globalThis.__LX_PLUGIN_SCOPES__ = scopes;
  globalThis.__LX_PLUGIN_MOCKS__ = mocks;

  // The per-plugin `registerPlugin(api)`, bound to `pluginId`.
  globalThis.__LX_MAKE_PLUGIN_REGISTER__ = function (pluginId) {
    return function registerPlugin(api) {
      if (api === null || (typeof api !== "object" && typeof api !== "function")) {
        throw new TypeError("registerPlugin: expected an exported API object");
      }
      registry[pluginId] = api;
      return api;
    };
  };

  globalThis.__LX_SET_PLUGIN_MOCK__ = function (alias, api) {
    const key = normalizeAlias(alias);
    if (api === undefined || api === null) {
      delete mocks[key];
    } else {
      mocks[key] = api;
    }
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

  globalThis.__LX_CLEAR_PLUGIN_MOCKS__ = function () {
    for (const key of Object.keys(mocks)) {
      delete mocks[key];
    }
  };

  globalThis.requirePlugin = async function requirePlugin(name) {
    const alias = normalizeAlias(name);
    if (Object.prototype.hasOwnProperty.call(mocks, alias)) {
      return mocks[alias];
    }
    if (loaders[alias]) {
      const pluginId = await loaders[alias];
      if (!Object.prototype.hasOwnProperty.call(registry, pluginId)) {
        throw new Error(`requirePlugin: plugin '${alias}' (${pluginId}) did not register an API`);
      }
      return registry[pluginId];
    }
    const loader = globalThis.__LX_REQUIRE_PLUGIN__;
    if (typeof loader !== "function") {
      throw new Error("requirePlugin: native loader missing");
    }
    const pending = Promise.resolve()
      .then(() => loader(alias))
      .finally(() => {
        delete loaders[alias];
      });
    loaders[alias] = pending;
    const pluginId = await pending;
    if (!Object.prototype.hasOwnProperty.call(registry, pluginId)) {
      throw new Error(`requirePlugin: plugin '${alias}' (${pluginId}) did not register an API`);
    }
    return registry[pluginId];
  };
})();
