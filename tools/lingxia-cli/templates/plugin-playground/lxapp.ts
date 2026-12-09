import { defineApp } from '@lingxia/logic';
import grants from './playground/grants';
import { playground } from './playground/manifest';
import { install } from './playground/run';

type Grants = Record<string, unknown>;
type Fresh = (known: number) => { generation: number; value: Grants } | null | undefined;

const plain = (value: unknown): value is Grants =>
  typeof value === 'object' && value !== null && Object.getPrototypeOf(value) === Object.prototype;

/**
 * The `lx` members a host would grant the plugin (mocks/grants.ts), merged over its own `lx` for
 * this session only. They are a mock: whenever the handlers start over (each test, `lxdev mock
 * reset`, a save under mocks/), the next grant call runs on a fresh evaluation of the file, so
 * what it keeps never outlives the handlers' state.
 */
function installGrants(pluginId: string, initial: Grants) {
  const fresh = (globalThis as unknown as { __lxDevGrants?: Fresh }).__lxDevGrants;
  let generation = 0;
  let current = initial;
  const latest = () => {
    const next = fresh?.(generation);
    if (next) {
      generation = next.generation;
      current = next.value;
    }
    return current;
  };
  const facade = (value: unknown, path: readonly string[]): unknown => {
    if (plain(value)) {
      return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, facade(inner, [...path, key])]));
    }
    if (typeof value !== 'function') return value;
    return function (this: unknown, ...args: unknown[]) {
      let parent: unknown = latest();
      for (const key of path.slice(0, -1)) parent = plain(parent) ? parent[key] : undefined;
      const call = plain(parent) ? parent[path[path.length - 1]] : undefined;
      if (typeof call !== 'function') throw new TypeError(`mocks/grants.ts no longer grants ${path.join('.')}`);
      return call.apply(parent, args);
    };
  };
  latest();
  (globalThis as unknown as { __LX_SET_PLUGIN_GRANTS__(id: string, grants: unknown): void })
    .__LX_SET_PLUGIN_GRANTS__(pluginId, facade(current, []));
}

// Before anything requires the plugin.
if (grants !== undefined) installGrants(playground.plugin.id, grants as unknown as Grants);
install();

export default defineApp({});
