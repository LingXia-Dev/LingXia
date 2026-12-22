import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const require = createRequire(new URL('../../../packages/lingxia-view/package.json', import.meta.url));
const { buildSync } = require('esbuild');

/** Bundle a page's Logic module; its `definePage` default lands on `__page`. */
export function bundlePage(entry) {
  return buildSync({
    entryPoints: [fileURLToPath(new URL(entry, import.meta.url))],
    bundle: true, write: false, platform: 'neutral', format: 'iife', globalName: '__page', logLevel: 'silent',
  }).outputFiles[0].text;
}

/**
 * Instantiate a bundled page as the Logic runtime does: `setup(page)` with
 * `data` / `update` / `set` / `signal` and its `follow` keys, returning its hooks
 * and actions flattened onto one object. `onWrite` sees every `update`.
 */
export function mountPage(source, globals, { onWrite } = {}) {
  const sandbox = { AbortController, crypto, ...globals };
  vm.runInNewContext(source, sandbox);
  // A store holds plain objects of its own realm; values from the test's realm are copied in.
  const parse = vm.runInContext('JSON.parse', sandbox);
  const definition = sandbox.__page.default;
  const lifetime = new AbortController();
  let data = structuredClone(definition.data ?? {});
  let params = {};
  const api = {
    get data() { return data; },
    update(recipe) {
      onWrite?.();
      if (lifetime.signal.aborted) return;
      const draft = structuredClone(data);
      recipe(draft);
      data = draft;
    },
    set(patch) { api.update(d => { Object.assign(d, patch); }); },
    async flush() {},
    get params() { return params; },
    name: 'page',
    signal: lifetime.signal,
    close() {},
    setResult() {},
    opener: undefined,
    surface: undefined,
  };
  for (const [key, source] of Object.entries(definition.follow ?? {})) {
    source.watch(value => { data = { ...data, [key]: structuredClone(value) }; }, { signal: lifetime.signal });
  }
  const { actions = {}, onLoad, onUnload, ...hooks } = definition.setup
    ? definition.setup(api)
    : { actions: typeof definition.actions === 'function' ? definition.actions(api) : definition.actions };
  return {
    ...hooks,
    ...actions,
    get data() { return data; },
    inRealm(value) { return value === undefined ? undefined : parse(JSON.stringify(value)); },
    onLoad(options = {}) { params = options; return onLoad?.(options); },
    onUnload() {
      try { return onUnload?.(); } finally { lifetime.abort(); }
    },
  };
}
