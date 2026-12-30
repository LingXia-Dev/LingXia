import { createJinshuSource } from './source.ts';
import { draftChangesKeyOf, draftStorageKeyOf, draftWriterKeyOf, internals, type SourceInternals } from './internal.ts';
import { isObject, kindOf, report, UNREADABLE } from './check.ts';
import { missingReasonOf } from './file.ts';
import { whenOnline } from './network.ts';
import { timeoutSignal } from './signal.ts';
import { pageStateOf, type JinshuPageState } from './page.ts';
import type { PageChannel } from '@lingxia/logic';
import type { JinshuDraftStorage, JinshuSource, JinshuSourceOptions, JinshuSourceState, JinshuUnsaved } from './types.ts';
import type { ChannelParams, WireChannel } from './wire.ts';

/** The part of a Logic page (`definePage`'s `setup(page)`) a binding uses. */
export interface JinshuBindablePage<Data> {
  /** Changes the page's data. */
  update(recipe: (draft: Data) => void): void;
  /** Aborted as the page unloads. */
  readonly signal: AbortSignal;
  /** Whether the page is on screen. */
  readonly visible: { watch(callback: (visible: boolean) => unknown): () => void };
  /** Whether its window has the focus. */
  readonly focused?: { watch(callback: (focused: boolean) => unknown): () => void };
}

/**
 * What came of `moveDraft`.
 * - `moved`: `toKey` has it now.
 * - `unchanged`: `fromKey` has no unsaved draft, or both keys are the same.
 * - `refused`: nothing moved, for `reason`; the draft is still at `fromKey`.
 * - `failed`: the storage could not be read or written. The draft is at `fromKey`, at `toKey` or at both: call it again.
 */
export type MoveDraftResult =
  | { readonly status: 'moved' }
  | { readonly status: 'unchanged' }
  | { readonly status: 'refused'; /** `has-draft`: `toKey` has unsaved work of its own. `no-storage`: one of the two keys is unknown, or its options have no `storage`. */ readonly reason: 'has-draft' | 'no-storage' }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string };

/**
 * What came of `remove`.
 * - `removed`: it is gone, its unsaved work too.
 * - `refused`: nothing was tried, for `reason`.
 * - `failed`: the document could not be deleted and is as it was, open with all that is unsaved in it; or it was, and the device still has its unsaved work: call `remove` again, which goes on from there.
 */
export type RemoveResult =
  | { readonly status: 'removed' }
  | { readonly status: 'refused'; /** `not-supported`: its options have no `remove`. `not-found`: the app knows no such key. */ readonly reason: 'not-supported' | 'not-found' }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string };

/**
 * What came of `saveAll`.
 * - `safe`: closing the app now loses nothing.
 * - `would-lose`: it would lose work of the documents `keys`.
 */
export type SaveAllResult = { readonly status: 'safe' } | { readonly status: 'would-lose'; readonly keys: readonly string[] };

/**
 * The documents of an app, by key: what `createJinshuSources` gives. A key names one document of one person, and has the person
 * in it where people sign in and out (`${userId}/notes`): a document and its unsaved draft outlive a sign-out.
 */
export interface JinshuSources {
  /**
   * The one source for `key`, loaded on first use, or from the draft of an earlier run: pages and agents that open it share its
   * draft. Null when there is no such document; rejects when it cannot be read. It stays as long as the app runs, whoever signs in.
   */
  open(key: string): Promise<JinshuSource | null>;
  /** The source for `key` if something opened it already. */
  peek(key: string): JinshuSource | undefined;
  /**
   * Deletes a document for good: the `remove` of its options deletes what is stored, then its unsaved work goes and pages
   * showing it are told it is gone. The one way to delete a document that may be open.
   */
  remove(key: string): Promise<RemoveResult>;
  /** Moves the unsaved draft kept for `fromKey` to `toKey`, as when a file the person opens again has a new key. Call it before `toKey` is opened. */
  moveDraft(fromKey: string, toKey: string): Promise<MoveDraftResult>;
  /**
   * For closing the app: saves every open document that has a `save`, words being typed included, brings the drafts on the device up
   * to date, and answers whether closing now would still lose something: for each key it names, `peek(key)?.getState()` has in
   * `waiting`, `saveError` and `draftError` what stands in the way. It saves `manual` documents too: ask the person first where
   * they decide when the file is written. It answers within half a minute, whatever a store or a page does, and leaves a
   * restored draft that nobody answered unsaved, on the device.
   */
  saveAll(): Promise<SaveAllResult>;
  /** May the app close now? The worst `unsaved` of all open documents, for a guard that has to answer at once. */
  readonly unsaved: JinshuUnsaved;
  /** A page's `syncDoc` action as it is; an unknown key closes the channel with `E_NOT_FOUND`. */
  readonly serve: (params: unknown, channel: PageChannel) => void;
  /**
   * Shows how a document stands in a page's data while the page is there: `write` runs now and on every change.
   * The source looks at the store again whenever the page is shown again and whenever its window has the focus again, and a
   * draft that saves by itself is saved at once when the page is hidden. The editor itself needs none of this; it has its channel.
   */
  bind<Data>(
    page: JinshuBindablePage<Data>,
    write: (draft: Data, page: JinshuPageState, state: JinshuSourceState | undefined) => void,
  ): JinshuPageBinding;
}

/** A page's hold on the document it shows. */
export interface JinshuPageBinding {
  /** Shows the document `key`, from `onLoad` or later, in place of the one before. Null when it is not there or could not be loaded, as the page's `status` then says; it never rejects. One that comes later is shown then. */
  show(key: string): Promise<JinshuSource | null>;
  /** Runs `write` again with the current state, after something else `write` reads changed. */
  writeAgain(): void;
}

/** By storage and key, what opened the document whose draft is there. */
const openedBy = new WeakMap<JinshuDraftStorage, Map<string, string>>();

/** Two documents that keep their drafts in one place would each open with the other's. Made anew by the same code, as after a restart, it is the same document. */
function claim(storage: JinshuDraftStorage, key: string, optionsFor: unknown): void {
  const claims = openedBy.get(storage) ?? new Map<string, string>();
  openedBy.set(storage, claims);
  const code = String(optionsFor);
  if ((claims.get(key) ?? code) !== code) {
    throw new Error(`Jinshu: two \`createJinshuSources\` opened a document by the key "${key}", and both keep unsaved drafts in the same \`storage\`, so one would open with the draft of the other. Open each by a key of its own, such as "note/${key}" and "report/${key}".`);
  }
  claims.set(key, code);
}

/** Before a restored draft is shown it is held against what is stored, unless the store is slower than this. */
const COMPARE_MS = 1_000;

/** However slow stores, devices and pages are, an app that closes has its answer by then. */
const CLOSING_MS = 25_000;
const WORST: readonly JinshuUnsaved[] = ['none', 'on-device', 'in-memory'];

function checkKey(method: string, key: unknown): asserts key is string {
  if (typeof key !== 'string' || key === '') throw new TypeError(`Jinshu: \`${method}\` needs the key of a document, not ${key === '' ? 'an empty text' : kindOf(key)}.`);
}

/** `done`, or no longer than `ms`. */
const within = (ms: number, done: Promise<unknown>): Promise<unknown> =>
  Promise.race([done, new Promise<void>(resolve => timeoutSignal(ms).addEventListener('abort', () => resolve(), { once: true }))]);

const messageOf = (err: unknown): string => (err instanceof Error ? err.message : String(err));

/**
 * Keeps one source per document key for as long as Logic runs; no page owns one. The function is asked once for a key: where
 * people sign in and out, the key has the person in it.
 */
export function createJinshuSources(
  optionsFor: (key: string) => JinshuSourceOptions | null,
): JinshuSources {
  const sources = new Map<string, JinshuSource>();
  const ready = new Map<string, Promise<JinshuSource | null>>();
  // What a page showing that a document failed to load does once it is here after all.
  const awaiting = new Set<(key: string) => void>();
  /** Keys being deleted: opened again, they start from nothing. */
  const endings = new Map<string, Promise<RemoveResult>>();
  /** Where the device did not delete the draft of a deleted document. */
  const leftovers = new Map<string, JinshuDraftStorage>();

  /** Rejects also when nothing is stored for a known key. */
  const reach = (key: string): Promise<JinshuSource | null> => {
    const known = ready.get(key);
    if (known) return known;
    const ending = endings.get(key);
    if (ending) return ending.then(() => reach(key));
    let options: ReturnType<typeof optionsFor>;
    let source: JinshuSource;
    try {
      options = optionsFor(key);
      if (!options) return Promise.resolve(null);
      if (options.storage) claim(options.storage, key, optionsFor);
      source = createJinshuSource({ ...options, key });
    } catch (err) {
      return Promise.reject(err);
    }
    const { load } = options;
    sources.set(key, source);
    const inner = internals(source);
    const opened = inner
      .restoreDraft()
      .then(async restored => {
        if (!restored && load) await inner.load();
        // Said now rather than on the first save: the stored file may have changed since the draft was kept.
        else if (restored) await within(COMPARE_MS, source.refresh());
        return inner.hasEnded() ? null : source;
      });
    ready.set(key, opened);
    void opened.then(found => found && [...awaiting].forEach(tell => tell(key)), () => {});
    // A failed load is not kept: the next open tries again.
    opened.catch(() => {
      if (ready.get(key) !== opened) return;
      ready.delete(key);
      sources.delete(key);
      inner.close();
    });
    return opened;
  };

  const open = async (key: string) => {
    checkKey('open', key);
    return reach(key).catch((err: unknown) => {
      if (missingReasonOf(err) === 'not-found') return null;
      throw err;
    });
  };

  const serve = (params: unknown, page: PageChannel): void => {
    const channel = page as unknown as WireChannel;
    const key = isObject(params) ? (params as ChannelParams).doc : undefined;
    if (typeof key !== 'string' || key === '') {
      const message = 'Expected a nonempty params.doc. For a page, pass documents.serve as syncDoc.';
      report('an editor could not be opened', new Error(message));
      return channel.close({ code: 'E_INVALID_ARG', message });
    }
    let isClosed = false;
    void channel.closed.then(() => (isClosed = true));
    void reach(key).then(
      source => {
        if (isClosed) return;
        if (source) internals(source).serve(params, page);
        else channel.close({ code: 'E_NOT_FOUND', message: `No document has the key "${key}": what was given to createJinshuSources, or its \`load\`, answered null for it.` });
      },
      (err: unknown) => {
        const { code, reason } = (err && typeof err === 'object' ? err : {}) as { code?: unknown; reason?: unknown };
        const missing = missingReasonOf(err);
        const isUnreadable = code === UNREADABLE;
        const stop = missing || isUnreadable || isClosed ? undefined : whenOnline(() => serve(params, page));
        if (stop) {
          void channel.closed.then(stop);
          channel.send({ t: 'offline' });
          return;
        }
        channel.close({
          code: (missing || isUnreadable) && typeof code === 'string' ? code : 'E_IO',
          message: messageOf(err),
          ...(missing && typeof reason === 'string' ? { reason } : {}),
          // The editor shows the file's own notice in place of the document.
          ...(missing ? { data: { missing } } : {}),
        });
      },
    );
  };

  // One at a time, so that two moves the opposite ways do not wait for each other.
  let moves: Promise<unknown> = Promise.resolve();
  const moveDraft = (fromKey: string, toKey: string): Promise<MoveDraftResult> => {
    checkKey('moveDraft', fromKey);
    checkKey('moveDraft', toKey);
    const moved = moves.then(() => moveNow(fromKey, toKey)).catch((err): MoveDraftResult => ({ status: 'failed', error: messageOf(err) }));
    moves = moved;
    return moved;
  };

  const DRAFT_KEYS = [draftWriterKeyOf, draftChangesKeyOf, draftStorageKeyOf];
  async function moveNow(fromKey: string, toKey: string): Promise<MoveDraftResult> {
    if (fromKey === toKey) return { status: 'unchanged' };
    const from = optionsFor(fromKey)?.storage;
    const to = optionsFor(toKey)?.storage;
    if (!from || !to) return { status: 'refused', reason: 'no-storage' };
    const stored = (storage: JinshuDraftStorage, key: string) => Promise.all(DRAFT_KEYS.map(async keyOf => (await storage.get(keyOf(key))) ?? null));
    const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
    const between: SourceInternals['betweenWrites'] = move => {
      const source = sources.get(fromKey);
      return source ? internals(source).betweenWrites(move) : move({ isLatest: () => true, isDue: () => false, gone: () => {} });
    };
    const done: MoveDraftResult = { status: 'moved' };
    const all = async (): Promise<MoveDraftResult> => {
      let moved: readonly unknown[] | undefined;
      // Under edits that never pause, the old one stays as well.
      for (let round = 0; round < 8; round++) {
        const held = await between(() => stored(from, fromKey));
        const there = await stored(to, toKey);
        if (held[2] === null) return moved ? done : { status: 'unchanged' };
        if (there[2] !== null && !isSame(there, moved) && !isSame(there, held)) return moved ? done : { status: 'refused', reason: 'has-draft' };
        // The draft last, as it would be an older one without the rest. An edit made meanwhile is still written under the old key.
        for (const [i, keyOf] of DRAFT_KEYS.entries()) {
          if (held[i] !== null) await to.set(keyOf(toKey), held[i]);
          else if (there[i] !== null) await to.delete(keyOf(toKey));
        }
        moved = held;
        const isDone = await between(async ({ isLatest, isDue, gone }) => {
          if (isDue() || !isSame(await stored(from, fromKey), held) || !isSame(await stored(to, toKey), held)) return false;
          // What only the old key's source has, it goes on trying to write there.
          if (!isLatest()) return true;
          for (const keyOf of [...DRAFT_KEYS].reverse()) await from.delete(keyOf(fromKey));
          gone();
          // Typed while the old one was being deleted: that goes over as well.
          return !isDue();
        });
        if (isDone) return done;
      }
      return done;
    };
    const target = sources.get(toKey);
    return target ? internals(target).betweenWrites(all) : all();
  }

  function remove(key: string): Promise<RemoveResult> {
    checkKey('remove', key);
    const known = endings.get(key);
    if (known) return known;
    const ending = moves.then(async (): Promise<RemoveResult> => {
      const source = sources.get(key);
      try {
        let storage = source ? internals(source).storage : leftovers.get(key);
        if (source) {
          if (!internals(source).canRemove) return { status: 'refused', reason: 'not-supported' };
          await internals(source).remove(() => {
            sources.delete(key);
            ready.delete(key);
          });
        } else if (!storage) {
          const options = optionsFor(key);
          if (!options) return { status: 'refused', reason: 'not-found' };
          if (!options.remove) return { status: 'refused', reason: 'not-supported' };
          await options.remove();
          storage = options.storage;
        }
        if (!storage) return { status: 'removed' };
        leftovers.set(key, storage);
        if (source) await internals(source).untilStill();
        // The draft first: the rest means nothing without it.
        for (const keyOf of [...DRAFT_KEYS].reverse()) await storage.delete(keyOf(key));
        leftovers.delete(key);
        openedBy.get(storage)?.delete(key);
        return { status: 'removed' };
      } catch (err) {
        return { status: 'failed', error: messageOf(err) };
      } finally {
        endings.delete(key);
      }
    });
    endings.set(key, ending);
    moves = ending;
    return ending;
  }

  async function saveAll(): Promise<SaveAllResult> {
    /** Those whose pages sent all they had. */
    const handedOver = new Set<JinshuSource>();
    const wrapUp = async (key: string) => {
      await endings.get(key);
      await ready.get(key)?.catch(() => {});
      const source = sources.get(key);
      if (source) await internals(source).wrapUp(() => handedOver.add(source));
    };
    const all = Promise.all([...sources.keys()].map(key => wrapUp(key).catch((err: unknown) => report(`"${key}" could not be saved`, err))));
    await within(CLOSING_MS, all);
    // Judged at once, as they stand by now: what one said earlier may no longer be so.
    const keys = [...sources].flatMap(([key, source]) => (source.getState().unsaved === 'in-memory' || (internals(source).holdsPages() && !handedOver.has(source)) ? [key] : []));
    return keys.length === 0 ? { status: 'safe' } : { status: 'would-lose', keys };
  }

  return {
    open,
    peek(key) {
      checkKey('peek', key);
      return sources.get(key);
    },
    saveAll,
    get unsaved() {
      return [...sources.values()].reduce<JinshuUnsaved>((worst, source) => WORST[Math.max(WORST.indexOf(worst), WORST.indexOf(source.getState().unsaved))], 'none');
    },
    moveDraft,
    remove,
    serve,
    bind(page, write) {
      let stop = () => {};
      let shown = 0;
      let leaving: JinshuSource | undefined;
      let current: { key: string; follow?: (state: JinshuSourceState) => void } | undefined;
      const put = (doc: JinshuPageState, state: JinshuSourceState | undefined) => page.update(d => void write(d, doc, state));
      /** Both may turn at once, as when a window comes back to the front. */
      let isLooking = false;
      const look = () => {
        if (isLooking || !leaving) return;
        isLooking = true;
        void leaving.refresh().finally(() => (isLooking = false));
      };
      const whenBack = (state: JinshuBindablePage<unknown>['visible'] | undefined, onLeave = () => {}) => {
        let was: boolean | undefined;
        return state?.watch(is => {
          if (!is) onLeave();
          else if (was === false) look();
          was = is;
        });
      };
      const offVisible = whenBack(page.visible, () => leaving && internals(leaving).saveOnLeave());
      const offFocused = whenBack(page.focused);
      page.signal.addEventListener(
        'abort',
        () => {
          stop();
          offVisible?.();
          offFocused?.();
          if (leaving) internals(leaving).saveOnLeave();
        },
        { once: true },
      );
      /** Shows `key` once something else opened it after all. */
      const whenOpened = (key: string) => {
        const tell = (opened: string) => void (opened === key && void binding.show(key));
        awaiting.add(tell);
        return () => void awaiting.delete(tell);
      };
      const binding: JinshuPageBinding = {
        writeAgain() {
          if (current?.follow && leaving) current.follow(leaving.getState());
        },
        async show(key) {
          checkKey('show', key);
          if (leaving && leaving.key === key) {
            current?.follow?.(leaving.getState());
            return leaving;
          }
          const token = ++shown;
          // Another document is shown by now, or the page is gone, which nothing may listen for any more.
          const isOver = () => token !== shown || page.signal.aborted;
          current = { key };
          stop();
          if (leaving && leaving.key !== key) internals(leaving).saveOnLeave();
          leaving = undefined;
          put(pageStateOf(key, 'loading'), undefined);
          const isGone = () => {
            current = { key };
            put(pageStateOf(key, 'missing', { missing: 'not-found' }), undefined);
            stop = whenOpened(key);
          };
          // A source opened before may have missed a change to its file while no page showed it.
          const reopened = sources.has(key);
          let source: JinshuSource | null;
          try {
            source = await open(key);
          } catch (err) {
            if (isOver()) return null;
            const missing = missingReasonOf(err);
            put(pageStateOf(key, missing ? 'missing' : 'failed', missing ? { missing } : { error: messageOf(err) }), undefined);
            const [offOpened, offOnline] = [whenOpened(key), whenOnline(() => void binding.show(key))];
            stop = () => {
              offOpened();
              offOnline?.();
            };
            return null;
          }
          if (isOver()) return source;
          if (!source) {
            isGone();
            return null;
          }
          const { hasEnded } = internals(source);
          const follow = (state: JinshuSourceState) => {
            if (!hasEnded()) return put(pageStateOf(key, 'ready', state), state);
            leaving = undefined;
            isGone();
          };
          current = { key, follow };
          follow(source.getState());
          stop = source.subscribe(follow);
          leaving = source;
          if (reopened) void source.refresh();
          return source;
        },
      };
      return binding;
    },
  };
}
