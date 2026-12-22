// Plugin registry and requirePlugin helper.
(function () {
  const registry = Object.create(null); // pluginId -> exported API
  const scopes = Object.create(null);   // pluginId -> scoped plugin `lx`
  const loaders = Object.create(null);  // alias -> pending Promise<string>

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

  globalThis.requirePlugin = async function requirePlugin(name) {
    const alias = normalizeAlias(name);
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
