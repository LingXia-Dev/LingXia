// Plugin registry, mock hooks, and requirePlugin helper.
(function () {
  const registry = Object.create(null); // pluginId -> exported API
  const scopes = Object.create(null);   // pluginId -> scoped plugin `lx`
  const loaders = Object.create(null);  // alias -> pending Promise<string>
  const mocks = Object.create(null);    // alias -> mocked API (set by @lingxia/test)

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

  // Creates the per-plugin `registerPlugin(api)` bound to `pluginId` (and tolerates legacy
  // 2-argument `registerPlugin(_name, api)` by taking the second argument when two are passed).
  globalThis.__LX_MAKE_PLUGIN_REGISTER__ = function (pluginId) {
    return function registerPlugin(first, second) {
      const api = arguments.length >= 2 && typeof first === "string" ? second : first;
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
