import type { DeepReadonly, JsonData, Live, SignalOptions } from './generated/logic.js';

/** Shared Logic state: one value for every page of this lxapp. */
export interface Store<T> extends Live<DeepReadonly<T>> {
  /** Replace the value; any `T`, including `null`. Throws inside a `page.update` or `store.update` recipe. */
  set(value: DeepReadonly<T> & JsonData<DeepReadonly<T>>): void;
  /**
   * Change the value in place: `store.update(d => { d.items.push(x); })`. Only for an object or
   * array value; a nullable store uses `set`. Same reentry rule as `set`.
   */
  update<R>(recipe: [T] extends [object] ? StoreRecipe<T, R> : { 'LingXia type error': 'store.update needs an object or array store; replace a primitive or nullable value with store.set' }): void;
  /** A read-only part of it; changes only when the picked value does (deep equal), so pick small values. */
  pick<U>(select: (value: DeepReadonly<T>) => U): Live<U>;
}

type StoreRecipe<T, R> = (draft: T) => R & StoreRecipeReturn<T, R>;

type StoreRecipeReturn<T, R> = R extends PromiseLike<unknown>
  ? { 'LingXia type error': 'a recipe is synchronous; await first, then update' }
  : R extends readonly unknown[] ? unknown
  : R extends object
    ? R extends DeepReadonly<T> ? { 'LingXia type error': 'change the draft in place, or replace the value with store.set' } : unknown
    : unknown;

/** `defineStore`'s options, or a missing-argument error when the value is not JSON data. */
// `initial: T` alone keeps `defineStore(false)` a `Store<boolean>`.
type JsonGuard<T> = [T] extends [JsonData<T>] ? [options?: StoreOptions] : [store_value_must_be_JSON_data: never];

/** How a store is made. */
export interface StoreOptions {
  /** Names the store in errors and dev logs. Unset: `persist.key`, else the place it was defined. */
  name?: string;
}

/** A persisted store's last load or save. Never a rejection. */
export type PersistResult =
  | {
      /** It worked, or there was nothing stored. */
      ok: true;
    }
  | {
      /** It failed; the value in memory is unchanged by it. */
      ok: false;
      /** What `load` or `save` threw. */
      error: unknown;
    };

/**
 * Where a store keeps its value: one `lx.storage` key, or the app's own `load` and `save`
 * (layout, migration and old keys live in `load`). `load` resolving `undefined` means empty.
 */
export type StorePersist<T> =
  | {
      /** The `lx.storage` key holding the value. */
      key: string;
    }
  | { load(): Promise<T | undefined>; save(value: DeepReadonly<T>): Promise<void> };

/** How a persisted store is made. */
export interface PersistedStoreOptions<T> extends StoreOptions {
  /** Load once at definition, save after each change. */
  persist: StorePersist<T>;
}

/** A store that loads its value at definition and saves each change. */
export interface PersistedStore<T> extends Store<T> {
  /**
   * Settles when the first load does. Empty or failed keeps `initial`; a change made before it
   * settles wins over the loaded value.
   */
  readonly ready: Promise<PersistResult>;
  /**
   * Load again, after the saves already queued. Of overlapping loads only the newest changes the
   * value; one finding a change its save did not store keeps it and settles `{ ok: false }`.
   */
  reload(): Promise<PersistResult>;
  /**
   * The last finished load, `null` while one runs: a page follows it for its loading and
   * load-failed states, `derive([store.loaded], l => l === null)`, and every page sees a `reload`.
   */
  readonly loaded: Live<PersistResult | null>;
  /** The last finished save. Saves run one at a time, each with the newest value. */
  readonly saved: Live<PersistResult>;
}

/** `defineStore`'s persisted options, or a missing-argument error when the value is not JSON data. */
// NoInfer: `T` comes from `initial` alone, so `defineStore(0, { persist })` stays a number store.
type PersistGuard<T> = [T] extends [JsonData<T>] ? [options: PersistedStoreOptions<NoInfer<T>>] : [store_value_must_be_JSON_data: never];

type Persistence<T> = {
  load(): Promise<T | undefined>;
  save(value: DeepReadonly<T>): Promise<void>;
};

type StorageLx = { storage: { get(key: string): Promise<unknown>; set(key: string, value: unknown): Promise<void> } };
declare const __lx_scope__: StorageLx | undefined;

function persistence<T>(persist: StorePersist<T>, label: string): Persistence<T> {
  if (persist === null || typeof persist !== 'object') {
    throw new TypeError(`${label}: persist is { key } or { load, save }`);
  }
  if ('key' in persist) {
    if (typeof persist.key !== 'string' || persist.key === '') throw new TypeError(`${label}: persist.key is a storage key`);
    const key = persist.key;
    // Read at each call: a module store is defined before a test swaps `lx`, and inside an
    // lxplugin bundle `__lx_scope__` binds the plugin's isolated `lx`.
    const storage = () => {
      const store = (typeof __lx_scope__ !== 'undefined' ? __lx_scope__ : (globalThis as { lx?: StorageLx }).lx)?.storage;
      if (!store) {
        throw new Error(`${label}: persist.key requires globalThis.lx.storage; install a mock with setLx(...) or pass { load, save }`);
      }
      return store;
    };
    return {
      load: () => storage().get(key) as Promise<T | undefined>,
      save: (value) => storage().set(key, value),
    };
  }
  if (typeof persist.load !== 'function' || typeof persist.save !== 'function') {
    throw new TypeError(`${label}: persist is { key } or { load, save }`);
  }
  return persist;
}

// Shared with the page runtime: a store write inside any recipe would run behind the recipe's back.
const RECIPE = Symbol.for('lingxia.recipeDepth');
type RecipeDepth = { [RECIPE]?: number };

function inRecipe(): boolean {
  return ((globalThis as RecipeDepth)[RECIPE] ?? 0) > 0;
}

function withinRecipe<R>(run: () => R): R {
  const scope = globalThis as RecipeDepth;
  scope[RECIPE] = (scope[RECIPE] ?? 0) + 1;
  try {
    return run();
  } finally {
    scope[RECIPE] = (scope[RECIPE] ?? 1) - 1;
  }
}

const validatedFrozen = new WeakSet<object>();
function markFrozen<T extends object>(obj: T): T {
  Object.freeze(obj);
  validatedFrozen.add(obj);
  return obj;
}

/** A deep, frozen copy of JSON data; throws naming the first part that is not JSON. */
function frozenJson(value: unknown, where: string, seen: Set<object> = new Set()): unknown {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return value;
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) throw new TypeError(`${where} is ${value}; a store holds JSON data`);
    return value;
  }
  if (typeof value !== 'object') throw new TypeError(`${where} is a ${typeof value}; a store holds JSON data`);
  if (validatedFrozen.has(value)) return value;
  if (seen.has(value)) throw new TypeError(`${where} refers back to itself; a store holds JSON data`);
  seen.add(value);
  let copy: object;
  if (Array.isArray(value)) {
    const arr = new Array<unknown>(value.length);
    for (let i = 0; i < value.length; i++) {
      const item = value[i];
      if (item === undefined && !Object.prototype.hasOwnProperty.call(value, i)) {
        throw new TypeError(`${where}[${i}] is undefined; a store holds JSON data`);
      }
      arr[i] = frozenJson(item, `${where}[${i}]`, seen);
    }
    copy = arr;
  } else {
    const prototype = Object.getPrototypeOf(value);
    if (prototype !== Object.prototype && prototype !== null) {
      throw new TypeError(`${where} is a ${prototype?.constructor?.name ?? 'class instance'}; a store holds JSON data`);
    }
    if (Object.getOwnPropertySymbols(value).length > 0) {
      throw new TypeError(`${where} has symbol keys; a store holds JSON data`);
    }
    const out: Record<string, unknown> = {};
    for (const [key, item] of Object.entries(value)) {
      if (item === undefined) continue;
      const next = frozenJson(item, `${where}.${key}`, seen);
      if (key === '__proto__') {
        Object.defineProperty(out, key, { value: next, writable: true, enumerable: true, configurable: true });
      } else {
        out[key] = next;
      }
    }
    copy = out;
  }
  seen.delete(value);
  return markFrozen(copy);
}

type DraftState = {
  base: object;
  copy: unknown[] | Record<string, unknown> | null;
  children: Map<PropertyKey, { state: DraftState; proxy: object }>;
  modified: boolean;
  parent: DraftState | null;
  proxy: object;
};

/** Structural copy-on-write draft for `store.update`: untouched subtrees keep their frozen identity. */
function createStoreDraft<T extends object>(base: T, label: string) {
  const states = new WeakMap<object, DraftState>();
  let closed = false;

  function make(target: object, parent: DraftState | null): { state: DraftState; proxy: object } {
    const state: DraftState = { base: target, copy: null, children: new Map(), modified: false, parent, proxy: target };
    const current = (): Record<PropertyKey, unknown> => (state.copy ?? state.base) as Record<PropertyKey, unknown>;
    const write = (): Record<PropertyKey, unknown> => {
      if (closed) throw new TypeError(`${label}: store.update: the draft is only usable inside the recipe`);
      if (!state.copy) state.copy = Array.isArray(target) ? target.slice() : Object.assign({}, target as Record<string, unknown>);
      for (let cur: DraftState | null = state; cur && !cur.modified; cur = cur.parent) cur.modified = true;
      return state.copy as Record<PropertyKey, unknown>;
    };
    const isArr = Array.isArray(target);
    const proxy = new Proxy(isArr ? [] : {}, {
      get(_, key) {
        const cur = current();
        if (isArr && state.children.size === 0 && (key === 'push' || key === 'pop' || key === 'shift' || key === 'unshift' || key === 'splice' || key === 'reverse' || key === 'sort')) {
          const fn = Array.prototype[key as keyof unknown[]] as (...args: unknown[]) => unknown;
          return (...args: unknown[]) => fn.apply(write(), args);
        }
        const child = cur[key];
        if (typeof key === 'symbol' || child === null || typeof child !== 'object' || states.has(child)) return child;
        if (!Object.prototype.hasOwnProperty.call(cur, key)) return child;
        const cached = state.children.get(key);
        if (cached && cached.state.base === child) return cached.proxy;
        const made = make(child, state);
        state.children.set(key, made);
        return made.proxy;
      },
      set(_, key, next) {
        write()[key] = next;
        state.children.delete(key);
        return true;
      },
      deleteProperty(_, key) {
        delete write()[key];
        state.children.delete(key);
        return true;
      },
      defineProperty(_, key, descriptor) {
        if (!('value' in descriptor)) throw new TypeError(`${label}: store data cannot contain accessors`);
        write()[key] = descriptor.value;
        state.children.delete(key);
        return true;
      },
      has: (_, key) => key in current(),
      ownKeys: () => Reflect.ownKeys(current()),
      getOwnPropertyDescriptor(_, key) {
        const descriptor = Reflect.getOwnPropertyDescriptor(current(), key);
        if (descriptor && key !== 'length') descriptor.configurable = true;
        return descriptor;
      },
    });
    state.proxy = proxy;
    states.set(proxy, state);
    return { state, proxy };
  }

  function unwrapPlain(value: unknown, seen: Set<object>): unknown {
    if (value === null || typeof value !== 'object') return value;
    const draftState = states.get(value);
    const source = draftState ? (draftState.copy ?? draftState.base) : value;
    if (seen.has(source)) throw new TypeError(`${label}: store.update refers back to itself; a store holds JSON data`);
    seen.add(source);
    let out: unknown;
    if (Array.isArray(source)) {
      const arr = new Array<unknown>(source.length);
      for (let i = 0; i < source.length; i++) {
        if (!Object.prototype.hasOwnProperty.call(source, i)) {
          throw new TypeError(`${label}: store.update[${i}] is undefined; a store holds JSON data`);
        }
        arr[i] = unwrapPlain(source[i], seen);
      }
      out = arr;
    } else {
      const prototype = Object.getPrototypeOf(source);
      if (prototype !== Object.prototype && prototype !== null) return source;
      const obj: Record<string, unknown> = {};
      for (const key of Object.keys(source)) {
        const item = (source as Record<string, unknown>)[key];
        if (item === undefined) continue;
        const next = unwrapPlain(item, seen);
        if (key === '__proto__') {
          Object.defineProperty(obj, key, { value: next, writable: true, enumerable: true, configurable: true });
        } else {
          obj[key] = next;
        }
      }
      out = obj;
    }
    seen.delete(source);
    return out;
  }

  function finalize(state: DraftState, where: string, seen: Set<object>): object {
    if (!state.modified) return state.base;
    const source = state.copy ?? state.base;
    if (seen.has(source)) throw new TypeError(`${where} refers back to itself; a store holds JSON data`);
    seen.add(source);
    try {
      if (Array.isArray(source)) {
        const baseArr = state.base as unknown[];
        let same = source.length === baseArr.length;
        const out = new Array<unknown>(source.length);
        for (let i = 0; i < source.length; i++) {
          const raw = source[i];
          if (raw === undefined && !Object.prototype.hasOwnProperty.call(source, i)) {
            throw new TypeError(`${where}[${i}] is undefined; a store holds JSON data`);
          }
          const child = state.children.get(String(i));
          const rawState = raw !== null && typeof raw === 'object' ? states.get(raw) : undefined;
          let next: unknown;
          if (child && raw === child.state.base) {
            next = finalize(child.state, `${where}[${i}]`, seen);
          } else if (rawState) {
            next = rawState.modified ? frozenJson(unwrapPlain(raw, new Set()), `${where}[${i}]`, seen) : rawState.base;
          } else if (i < baseArr.length && raw === baseArr[i]) {
            next = raw;
          } else {
            next = frozenJson(raw, `${where}[${i}]`, seen);
          }
          out[i] = next;
          same &&= deepEqual(next, baseArr[i]);
        }
        return same ? state.base : markFrozen(out);
      }
      if (Object.getOwnPropertySymbols(source).length > 0) {
        throw new TypeError(`${where} has symbol keys; a store holds JSON data`);
      }
      const baseObj = state.base as Record<string, unknown>;
      const out: Record<string, unknown> = {};
      let count = 0;
      let same = true;
      for (const key of Object.keys(source)) {
        const raw = (source as Record<string, unknown>)[key];
        if (raw === undefined) continue;
        count += 1;
        const had = Object.prototype.hasOwnProperty.call(baseObj, key);
        const child = state.children.get(key);
        const rawState = raw !== null && typeof raw === 'object' ? states.get(raw) : undefined;
        let next: unknown;
        if (child && had && raw === child.state.base) {
          next = finalize(child.state, `${where}.${key}`, seen);
        } else if (rawState) {
          next = rawState.modified ? frozenJson(unwrapPlain(raw, new Set()), `${where}.${key}`, seen) : rawState.base;
        } else if (had && raw === baseObj[key]) {
          next = raw;
        } else {
          next = frozenJson(raw, `${where}.${key}`, seen);
        }
        if (key === '__proto__') {
          Object.defineProperty(out, key, { value: next, writable: true, enumerable: true, configurable: true });
        } else {
          out[key] = next;
        }
        same &&= had && deepEqual(next, baseObj[key]);
      }
      if (same && count === Object.keys(baseObj).length) return state.base;
      return markFrozen(out);
    } finally {
      seen.delete(source);
    }
  }

  const root = make(base, null);
  return {
    root: root.proxy as T,
    owns: (candidate: object) => states.has(candidate),
    close() {
      closed = true;
    },
    finish(where: string): T {
      return finalize(root.state, where, new Set()) as T;
    },
  };
}

function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!deepEqual(a[i], b[i])) return false;
    return true;
  }
  if (Array.isArray(b)) return false;
  const keys = Object.keys(a);
  if (keys.length !== Object.keys(b).length) return false;
  return keys.every((key) => Object.prototype.hasOwnProperty.call(b, key)
    && deepEqual((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]));
}

/**
 * Watchers of one value: the first `watch` call runs at once, a signal ends one. Every call,
 * the first included, reports a throw or a rejection as `{ kind: 'callback', api }`.
 */
class Watchers<V> {
  private readonly callbacks = new Set<(value: V) => unknown>();

  constructor(
    private readonly api: string,
    private readonly onFirst?: () => void,
    private readonly onLast?: () => void,
  ) {}

  get size(): number {
    return this.callbacks.size;
  }

  add(current: () => V, callback: (value: V) => unknown, options?: SignalOptions): () => void {
    if (typeof callback !== 'function') throw new TypeError('watch takes a callback: watch(value => { … })');
    const signal = options?.signal;
    if (signal?.aborted) return () => {};
    // Each watch is its own entry, so the same function may follow twice.
    const entry = (value: V) => callback(value);
    if (this.callbacks.size === 0) this.onFirst?.();
    this.callbacks.add(entry);
    const stop = () => {
      if (!this.callbacks.delete(entry)) return;
      signal?.removeEventListener('abort', stop);
      if (this.callbacks.size === 0) this.onLast?.();
    };
    signal?.addEventListener('abort', stop, { once: true });
    this.call(callback, current());
    return stop;
  }

  notify(value: V): void {
    for (const callback of [...this.callbacks]) this.call(callback, value);
  }

  private call(callback: (value: V) => unknown, value: V): void {
    const failed = (error: unknown) => reportFailure(`${this.api}: a watcher failed`, error, { kind: 'callback', api: this.api });
    try {
      const result = callback(value);
      if (isThenable(result)) Promise.resolve(result).catch(failed);
    } catch (error) {
      failed(error);
    }
  }
}

function isThenable(value: unknown): value is PromiseLike<unknown> {
  return typeof (value as PromiseLike<unknown> | null)?.then === 'function';
}

type FailureSource = { kind: 'callback'; api: string } | { kind: 'app'; hook: 'store' };
type FailureReporter = (failure: { error: unknown; source: FailureSource }, page: null) => void;

// Through `App.onError` when the runtime has one; logged otherwise.
function reportFailure(message: string, error: unknown, source: FailureSource): void {
  const report = (globalThis as { __LX_REPORT_FAILURE__?: FailureReporter }).__LX_REPORT_FAILURE__;
  if (typeof report === 'function') report({ error, source }, null);
  else console.error(message, error);
}

function definedAt(): string {
  const line = new Error().stack?.split('\n').find((frame, index) => index > 2 && !frame.includes('defineStore'));
  const place = line?.trim().replace(/^at\s+/, '').replace(/^.*\((.*)\)$/, '$1');
  return place ? `store at ${place}` : 'store';
}

/**
 * Shared Logic state: one value for every page of this lxapp, defined once at module scope.
 * Its value is JSON data, as page data is.
 *
 * ```ts
 * export const cart = defineStore({ items: [] as Item[] });
 * cart.update(d => { d.items.push(item); });
 * const count = cart.pick(c => c.items.length);
 * ```
 */
export function defineStore<T>(initial: T, ...rest: PersistGuard<T>): PersistedStore<T>;
export function defineStore<T>(initial: T, ...rest: JsonGuard<T>): Store<T>;
export function defineStore<T>(initial: T, ...rest: unknown[]): Store<T> | PersistedStore<T> {
  const options = rest[0] as (StoreOptions & { persist?: StorePersist<T> }) | undefined;
  if (options !== undefined && (options === null || typeof options !== 'object')) {
    throw new TypeError('defineStore takes (initial, { name?, persist? })');
  }
  const persistKey = options?.persist && 'key' in options.persist ? options.persist.key : undefined;
  const label = options?.name ?? persistKey ?? definedAt();
  const adapter = options?.persist !== undefined ? persistence(options.persist, label) : undefined;
  let value = frozenJson(initial, `${label}: the initial value`) as DeepReadonly<T>;
  const watchers = new Watchers<DeepReadonly<T>>('defineStore().watch');
  // Counts changes made here, so a load that finishes after one is dropped.
  let changes = 0;
  let loaded = adapter === undefined;
  let warnedEarlyRead = false;

  const replace = (next: DeepReadonly<T>, fromLoad = false) => {
    if (deepEqual(next, value)) return;
    value = next;
    if (!fromLoad) {
      changes += 1;
      scheduleSave();
    }
    watchers.notify(value);
  };

  // One save in flight at most; a change meanwhile marks it dirty and the next save takes the
  // newest value, so an old save never lands after a newer one.
  let saving = false;
  let dirty = false;
  let savedValue: PersistResult = { ok: true };
  // A local change no save has stored yet: a load never overwrites it.
  let unsaved = false;
  let idle: (() => void)[] = [];
  const saved = () => (saving ? new Promise<void>((resolve) => idle.push(resolve)) : Promise.resolve());
  const savedWatchers = new Watchers<PersistResult>('defineStore().saved.watch');
  function scheduleSave() {
    if (!adapter) return;
    dirty = true;
    unsaved = true;
    if (!saving) {
      saving = true;
      void Promise.resolve().then(runSave);
    }
  }
  function runSave() {
    dirty = false;
    const snapshot = value;
    Promise.resolve()
      .then(() => adapter!.save(snapshot))
      .then(
        (): PersistResult => ({ ok: true }),
        (error: unknown): PersistResult => {
          console.warn(`${label}: saving failed`, error);
          return { ok: false, error };
        },
      )
      .then((result) => {
        savedValue = result;
        savedWatchers.notify(result);
        if (dirty) return runSave();
        if (result.ok) unsaved = false;
        saving = false;
        const waiting = idle;
        idle = [];
        for (const resolve of waiting) resolve();
      });
  }
  let loadedValue: PersistResult | null = null;
  let loads = 0;
  const loadedWatchers = new Watchers<PersistResult | null>('defineStore().loaded.watch');
  // A load reads after the saves queued before it, so it reads what they stored. Only the newest
  // load publishes, and only when nothing changed here while it read; an older one settles alone.
  function load(): Promise<PersistResult> {
    const attempt = ++loads;
    if (loadedValue !== null) {
      loadedValue = null;
      loadedWatchers.notify(null);
    }
    const before = changes;
    const pending = unsaved;
    return saved()
      .then(() => {
        if (pending && unsaved && !savedValue.ok) {
          throw Object.assign(new Error(`${label}: kept the change its save did not store`), { cause: savedValue.error });
        }
        return adapter!.load();
      })
      .then((stored): PersistResult => {
        if (stored !== undefined && changes === before && attempt === loads) {
          replace(frozenJson(stored, `${label}: the loaded value`) as DeepReadonly<T>, true);
        }
        return { ok: true };
      })
      .then((result) => result, (error: unknown): PersistResult => {
        console.warn(`${label}: loading failed; it keeps its value`, error);
        return { ok: false, error };
      })
      .then((result) => {
        // Overlapping loads: only the newest reports, so `null` holds until it finishes.
        if (attempt === loads) {
          loadedValue = result;
          loadedWatchers.notify(result);
        }
        return result;
      });
  }
  const refuseInRecipe = (method: string) => {
    if (inRecipe()) throw new Error(`${label}: store.${method} cannot be called inside a page.update or store.update recipe`);
  };

  const store: Store<T> = {
    get: () => {
      if (!loaded && !warnedEarlyRead) {
        warnedEarlyRead = true;
        console.warn(`${label}: read before its first load settled; await ready, or follow it from a page`);
      }
      return value;
    },
    watch: (callback, watchOptions) => watchers.add(() => value, callback, watchOptions),
    set(next) {
      refuseInRecipe('set');
      replace(frozenJson(next, `${label}: store.set`) as DeepReadonly<T>);
    },
    update(recipe: unknown) {
      if (typeof recipe !== 'function') {
        throw new TypeError(`${label}: store.update takes a recipe: store.update(d => { d.n += 1; })`);
      }
      refuseInRecipe('update');
      if (value === null || typeof value !== 'object') {
        throw new TypeError(`${label}: store.update needs an object or array value; replace a ${value === null ? 'null' : typeof value} with store.set`);
      }
      const draft = createStoreDraft(value as unknown as T & object, label);
      let returned: unknown;
      try {
        returned = withinRecipe(() => (recipe as (draft: T) => unknown)(draft.root));
      } finally {
        draft.close();
      }
      if (returned !== null && typeof returned === 'object') {
        if (typeof (returned as PromiseLike<unknown>).then === 'function') {
          throw new TypeError(`${label}: store.update: the recipe must be synchronous; await first, then update`);
        }
        if (!Array.isArray(returned) && !draft.owns(returned)) {
          throw new TypeError(`${label}: store.update: change the draft in place, or replace the value with store.set`);
        }
      }
      const next = draft.finish(`${label}: store.update`) as unknown as DeepReadonly<T>;
      if (next === value) return;
      value = next;
      changes += 1;
      scheduleSave();
      watchers.notify(value);
    },
    pick<U>(select: (current: DeepReadonly<T>) => U): Live<U> {
      if (typeof select !== 'function') throw new TypeError(`${label}: store.pick takes a function: store.pick(s => s.count)`);
      let picked: U;
      let stopSource: (() => void) | undefined;
      // Unwatched, a pick holds no subscription; `get` reads the store afresh.
      const pickedWatchers: Watchers<U> = new Watchers<U>(
        'defineStore().pick().watch',
        () => {
          picked = select(value);
          let first = true;
          stopSource = watchers.add(() => value, (current) => {
            if (first) { first = false; return; }
            const next = select(current);
            if (deepEqual(next, picked)) return;
            picked = next;
            pickedWatchers.notify(picked);
          });
        },
        () => {
          stopSource?.();
          stopSource = undefined;
        },
      );
      return {
        get: () => (stopSource ? picked : select(value)),
        watch: (callback, watchOptions) => pickedWatchers.add(() => picked, callback, watchOptions),
      };
    },
  };
  if (!adapter) return Object.freeze(store);
  const ready = load().then((result) => {
    loaded = true;
    return result;
  });
  return Object.freeze({
    ...store,
    ready,
    reload: load,
    loaded: Object.freeze({
      get: () => loadedValue,
      watch: (callback: (result: PersistResult | null) => unknown, watchOptions?: SignalOptions) =>
        loadedWatchers.add(() => loadedValue, callback, watchOptions),
    }),
    saved: Object.freeze({
      get: () => savedValue,
      watch: (callback: (result: PersistResult) => unknown, watchOptions?: SignalOptions) =>
        savedWatchers.add(() => savedValue, callback, watchOptions),
    }),
  });
}

type LiveValues<Sources> = { [K in keyof Sources]: Sources[K] extends Live<infer V> ? V : never };

/**
 * A read-only `Live` computed from others (stores, picks, host `Live`s). It recomputes when a
 * source changes and notifies only on a deep-unequal result; it holds its sources only while watched.
 *
 * ```ts
 * export const language = derive([override, lx.app.language], (o, l) => o ?? l);
 * ```
 */
export function derive<const Sources extends readonly Live<unknown>[], U>(
  sources: Sources,
  compute: (...values: LiveValues<Sources>) => U,
): Live<U> {
  if (!Array.isArray(sources) || sources.some((source) => !source || typeof source.get !== 'function' || typeof source.watch !== 'function')) {
    throw new TypeError('derive takes an array of Live values and a function: derive([a, b], (a, b) => …)');
  }
  if (typeof compute !== 'function') throw new TypeError('derive takes a function: derive([a, b], (a, b) => …)');
  const run = (values: unknown[]) => compute(...(values as LiveValues<Sources>));
  let values: unknown[] = [];
  let result: U;
  let stops: (() => void)[] = [];
  const watchers: Watchers<U> = new Watchers<U>(
    'derive().watch',
    () => {
      // Each `watch` hands over its current value at once, so no `get` runs: a persisted
      // store's `get` before its load settled would warn of a read nothing made.
      values = new Array(sources.length);
      let ready = false;
      stops = sources.map((source, index) => source.watch((value) => {
        values[index] = value;
        if (!ready) return;
        let next: U;
        try {
          next = run(values);
        } catch (error) {
          reportFailure('derive: the compute function threw', error, { kind: 'app', hook: 'store' });
          return;
        }
        if (deepEqual(next, result)) return;
        result = next;
        watchers.notify(result);
      }));
      try {
        result = run(values);
      } catch (error) {
        for (const stop of stops) stop();
        stops = [];
        throw error;
      }
      ready = true;
    },
    () => {
      for (const stop of stops) stop();
      stops = [];
    },
  );
  return Object.freeze({
    get: () => (stops.length > 0 ? result : run(sources.map((source) => source.get()))),
    watch: (callback: (value: U) => unknown, options?: SignalOptions) => watchers.add(() => result, callback, options),
  });
}
