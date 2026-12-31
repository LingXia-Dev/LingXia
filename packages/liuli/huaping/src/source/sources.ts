import { type HuapingBindablePage, type HuapingPageBinding, type HuapingPageState, pageStateOf } from './page.ts';
import { report } from './report.ts';
import { after } from './signal.ts';
import { type CloseResult, type UnopenedSource, type Written, createHuapingSource, draftFor, missingReasonOf } from './source.ts';
import type { ChannelParams, HuapingChannel, HuapingSource, HuapingSourceOptions, HuapingSourceState, HuapingStorage, HuapingUnsaved } from './types.ts';

/**
 * What came of `remove`.
 * - `removed`: it is gone, its unsaved work too.
 * - `refused`: nothing was tried, for `reason`.
 * - `failed`: the drawing could not be deleted and is as it was, open with all that is unsaved in it; or it was, and the device still has its unsaved work: call `remove` again, which goes on from there.
 */
export type RemoveResult =
  | { readonly status: 'removed' }
  | { readonly status: 'refused'; /** `not-supported`: its options have no `remove`. `not-found`: the app knows no such key. */ readonly reason: 'not-supported' | 'not-found' }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string };

/**
 * What came of `saveAll`.
 * - `safe`: closing the app now loses nothing.
 * - `would-lose`: it would lose work of the drawings `keys`.
 */
export type SaveAllResult = { readonly status: 'safe' } | { readonly status: 'would-lose'; readonly keys: readonly string[] };

/** How a drawing stands, for a list of them. */
export interface HuapingOverview {
  /** The store has all that was drawn. False while edits wait to be saved, or failed to be. */
  readonly saved: boolean;
  /** How many changes of agents wait for the person. */
  readonly suggestionCount: number;
  /** Pages showing it now. */
  readonly viewers: number;
}

/** The drawings of an app, by key: what `createHuapingSources` gives. */
export interface HuapingSources {
  /**
   * The one source for `key`, loaded on first use: pages and agents that open it share its draft. Null for an unknown
   * key or a file that is gone with no draft to recover. A failed read, including lost access without a draft,
   * rejects the promise. A source the app opens stays
   * open until it is released, or removed, or the app ends. One used only by boards and tools can close after a minute without them,
   * once everything is saved and answered.
   */
  open(key: string): Promise<HuapingSource | null>;
  /** The source for `key` if something opened it already. Use it at once: unlike `open`, this does not keep it open. */
  peek(key: string): HuapingSource | undefined;
  /** Says that the app is done with a source that `open` gave it, wherever it asked for it. It closes once no page and no agent uses it either, and everything is saved and answered. */
  release(key: string): void;
  /** How a drawing stands, open or not, for a list: a closed one is judged by its draft on the device and is not loaded. Null for an unknown key. Rejects when the device cannot be read. */
  overview(key: string): Promise<HuapingOverview | null>;
  /** Calls `listener` with the key of an open drawing when its `overview` changes, or once it is removed, until what it returns is called. */
  subscribe(listener: (key: string) => void): () => void;
  /**
   * Deletes a drawing: the `remove` of its options deletes what is stored, then its draft goes and pages showing it are
   * told it is gone. Without one, removal is refused.
   */
  remove(key: string): Promise<RemoveResult>;
  /**
   * Before closing the app, saves open drawings that have a `save` and brings drafts on the device up to date.
   * A restored draft still waiting for the person stays unsaved. Names the keys whose work might be lost,
   * including pages that did not answer in time. Check `peek(key)?.getState()` for what waits or failed.
   * The call waits up to 25 seconds.
   */
  saveAll(): Promise<SaveAllResult>;
  /** May the app close now? The worst `unsaved` of all open drawings, for a guard that has to answer at once. */
  readonly unsaved: HuapingUnsaved;
  /** A page's `syncDrawing` action as it is; an unknown key closes the channel with `E_NOT_FOUND`. */
  readonly serve: (params: unknown, channel: HuapingChannel) => void;
  /**
   * Shows how a drawing stands in a page's data while the page is there: `write` runs when `show(key)` starts and on every change.
   * The source looks at the store again whenever the page is shown again and whenever its window has the focus again. When the
   * page goes out of sight, as with the app in the background, what is drawn is saved or kept at once. The board shows the
   * drawing without this; it has its channel.
   */
  bind<Data>(page: HuapingBindablePage<Data>, write: (draft: Data, drawing: HuapingPageState, state: HuapingSourceState | undefined) => void): HuapingPageBinding;
}

const RELEASE_MS = 60_000;
/** However slow stores, devices and pages are, an app that closes has its answer by then. */
const CLOSING_MS = 25_000;
const WORST: readonly HuapingUnsaved[] = ['none', 'on-device', 'in-memory'];
const kindOf = (value: unknown) => (value === null ? 'null' : Array.isArray(value) ? 'an array' : typeof value === 'object' ? 'an object' : value === undefined ? 'nothing' : `a ${typeof value}`);
function checkKey(method: string, key: unknown): asserts key is string {
  if (typeof key !== 'string' || key === '') throw new TypeError(`Huaping: \`${method}\` needs the key of a drawing, not ${key === '' ? 'an empty text' : kindOf(key)}.`);
}

type Lender = Pick<HuapingSources, 'open' | 'peek' | 'overview'>;
const lenders = new WeakMap<object, Lender>();

/** The app's sources for a use that ends by itself, as an agent's call: what it opens is not kept for it. */
export const borrowing = (sources: Lender): Lender => lenders.get(sources) ?? sources;

/** The drawings open now that keep a draft, by the storage it is in. */
const drafts = new WeakMap<HuapingStorage, Set<string>>();

/** Takes the place of a key's draft in a storage, and answers what gives it back. */
function claimDraft(storage: HuapingStorage | undefined, key: string): () => void {
  if (!storage) return () => {};
  const taken = drafts.get(storage) ?? new Set();
  if (taken.has(key)) throw new Error(`Huaping: "${key}" is already open from another createHuapingSources with this \`storage\`, where the keys of all of them are one namespace: give each a prefix of its own, as in "notes/${key}".`);
  drafts.set(storage, taken.add(key));
  let isMine = true;
  return () => {
    if (isMine) taken.delete(key);
    isMine = false;
  };
}

/** Keeps one source per drawing. Return options or null from `optionsFor` at once. Do the work that takes time in `load`. */
export function createHuapingSources(optionsFor: (key: string) => HuapingSourceOptions | null): HuapingSources {
  const optionsOf = (key: string) => {
    const options = optionsFor(key);
    if (typeof (options as PromiseLike<unknown> | null)?.then === 'function') throw new TypeError('Huaping: the function given to createHuapingSources must answer at once, with the options of a source or null; do what takes time in `load`.');
    return options;
  };
  const ready = new Map<string, UnopenedSource>();
  const opening = new Map<string, Promise<UnopenedSource | null>>();
  const closing = new Map<string, { readonly source: UnopenedSource; readonly done: Promise<unknown> }>();
  /** Pages' batches in drawings that were closed: a page that missed the answer sends them again. */
  const landed = new Map<string, readonly string[]>();
  /** Saves that closed sources left under way: the draft each had goes on from what they stored, whether that is before or after the next open. */
  const underway = new Map<string, Promise<Written | null>>();

  /** Takes a removed drawing's unsaved work off the device; until that is done, the key is of nothing new. */
  const leftOver = new Map<string, () => Promise<void>>();
  const takeOffDraft = (key: string, run: () => Promise<void>): Promise<void> => {
    const takeOff = () => run().then(() => void leftOver.delete(key));
    leftOver.set(key, takeOff);
    return takeOff();
  };
  /** Drawings being deleted: who opens one then hears what came of it. */
  const removing = new Map<string, Promise<RemoveResult>>();
  /** Sources of drawings that were removed while they closed. */
  const removed = new WeakSet<HuapingSource>();
  /** Sources the app was handed: it may go on with them at any time. */
  const kept = new WeakSet<HuapingSource>();
  /** How many bindings show each key. */
  const bound = new Map<string, number>();
  const waits = new Map<string, () => void>();
  const stayFor = (key: string) => {
    waits.get(key)?.();
    waits.delete(key);
  };
  /** Starts the wait for a source nobody uses and that has nothing left to do, or ends it. Asked at every change. */
  const settle = (key: string) => {
    const source = ready.get(key);
    const { viewers = 0, saveStatus = 'saved', unsaved, waiting = [] } = source?.getState() ?? {};
    if (!source || kept.has(source) || bound.has(key) || viewers || saveStatus !== 'saved' || unsaved === 'in-memory' || waiting.some(({ kind }) => kind === 'suggestion')) stayFor(key);
    else if (!waits.has(key)) waits.set(key, after(RELEASE_MS, () => void ready.get(key)?.close()));
  };
  const bindTo = (key: string) => {
    bound.set(key, (bound.get(key) ?? 0) + 1);
    settle(key);
    return () => {
      const left = bound.get(key)! - 1;
      if (left) bound.set(key, left);
      else bound.delete(key);
      settle(key);
    };
  };

  /** Pages that follow a key, and hear of the source it has now, or that it has none. */
  const followers = new Map<string, Set<(source: UnopenedSource | null) => void>>();
  const tell = (key: string, source: UnopenedSource | null) => {
    for (const follow of [...(followers.get(key) ?? [])]) follow(source);
  };

  const listeners = new Set<(key: string) => void>();
  const tellLists = (key: string) => {
    for (const listener of [...listeners]) {
      try {
        listener(key);
      } catch (error) {
        report(`a subscriber that was told of "${key}" failed`, error);
      }
    }
  };
  const overviewOf = ({ saveStatus, waiting, viewers }: HuapingSourceState): HuapingOverview => {
    const suggestionCount = waiting.filter(({ kind }) => kind === 'suggestion').length;
    // What waits beside them is a draft or a conflict.
    return { saved: saveStatus === 'saved' && waiting.length === suggestionCount, suggestionCount, viewers };
  };

  const start = async (key: string, options: HuapingSourceOptions): Promise<UnopenedSource> => {
    // Its last save has to be in the store before the drawing is read from there again.
    await closing.get(key)?.done.catch(() => {});
    // It could not be closed without losing something, and goes on.
    const still = ready.get(key);
    if (still) return still;
    const source = createHuapingSource({ ...options, key }, landed.get(key), underway.get(key));
    const release = claimDraft(options.storage, key);
    try {
      await source.open();
    } catch (error) {
      release();
      throw error;
    }
    landed.delete(key);
    underway.delete(key);
    /** Until this is done, the key is not opened again. */
    const ends = <Ended>(work: Promise<Ended>): Promise<Ended> => {
      const done = work.finally(() => {
        if (ready.get(key) !== shared) release();
        if (closing.get(key)?.done === done) closing.delete(key);
      });
      closing.set(key, { source: shared, done });
      return done;
    };
    const shared: UnopenedSource = {
      ...source,
      close(options) {
        if (ready.get(key) !== shared) return (closing.get(key)?.done as Promise<CloseResult> | undefined) ?? Promise.resolve({ status: 'closed' });
        ready.delete(key);
        stayFor(key);
        const end = async (): Promise<CloseResult> => {
          const result = await source.close(options);
          if (result.status === 'failed') {
            if (!removed.has(shared)) ready.set(key, shared);
            settle(key);
            return result;
          }
          landed.set(key, source.landed());
          const save = source.underway();
          if (save) {
            underway.set(key, save);
            void save.then(written => !written && underway.get(key) === save && underway.delete(key));
          }
          if (!ready.has(key)) tell(key, null);
          return result;
        };
        return ends(end());
      },
      discard: () =>
        ends(
          source.discard().then(() => {
            removed.add(shared);
            if (ready.get(key) === shared) ready.delete(key);
            stayFor(key);
          }),
        ),
    };
    ready.set(key, shared);
    let last = overviewOf(source.getState());
    source.subscribe(state => {
      settle(key);
      const now = overviewOf(state);
      const isSame = now.saved === last.saved && now.suggestionCount === last.suggestionCount && now.viewers === last.viewers;
      last = now;
      if (!isSame) tellLists(key);
    });
    settle(key);
    tell(key, shared);
    return shared;
  };

  const reach = async (key: string): Promise<UnopenedSource | null> => {
    await removing.get(key);
    const known = ready.get(key) ?? opening.get(key);
    if (known) return known;
    const options = optionsOf(key);
    if (!options) return null;
    // It would be taken for unsaved work on the new one.
    await leftOver.get(key)?.();
    const other = ready.get(key) ?? opening.get(key);
    if (other) return other;
    // A failed load is not kept: the next open tries again.
    const opened = start(key, options).finally(() => opening.delete(key));
    opening.set(key, opened);
    return opened;
  };

  const load = (key: string) => reach(key).catch((error: unknown) => {
    if (missingReasonOf(error) === 'not-found') return null;
    throw error;
  });

  const keep = <Source extends HuapingSource | null | undefined>(key: string, source: Source): Source => {
    if (source) kept.add(source);
    settle(key);
    return source;
  };
  /** Its minute begins again with each use. */
  const lend = <Source extends HuapingSource | null | undefined>(key: string, source: Source): Source => {
    stayFor(key);
    settle(key);
    return source;
  };

  const remove = async (key: string): Promise<RemoveResult> => {
    await opening.get(key)?.catch(() => {});
    if (leftOver.has(key)) {
      await leftOver.get(key)!();
      return { status: 'removed' };
    }
    const source = ready.get(key) ?? closing.get(key)?.source;
    let draft: ReturnType<typeof draftFor>;
    if (source) {
      if (!source.canRemove) return { status: 'refused', reason: 'not-supported' };
      await source.discard();
    } else {
      const options = optionsOf(key);
      if (!options) return { status: 'refused', reason: 'not-found' };
      if (!options.remove) return { status: 'refused', reason: 'not-supported' };
      draft = draftFor(options, key);
      await options.remove();
    }
    landed.delete(key);
    underway.delete(key);
    tell(key, null);
    tellLists(key);
    await takeOffDraft(key, async () => (source ? source.removeDraft() : draft?.inTurn(draft.remove)));
    return { status: 'removed' };
  };

  /** The sources there are, those that end among them. */
  const alive = () => new Map([...[...closing].map(([key, { source }]) => [key, source] as const), ...ready]);

  const saveAll = async (): Promise<SaveAllResult> => {
    /** The drawings whose pages all handed over what they had. */
    const handedOver = new Set<UnopenedSource>();
    const wrapUp = async (key: string) => {
      await opening.get(key)?.catch(() => {});
      await closing.get(key)?.done.catch(() => {});
      const source = ready.get(key);
      await source?.wrapUp(() => handedOver.add(source));
    };
    await new Promise<void>(resolve => {
      const cancel = after(CLOSING_MS, resolve);
      void Promise.all([...new Set([...opening.keys(), ...closing.keys(), ...ready.keys()])].map(key => wrapUp(key).catch((error: unknown) => report(`"${key}" could not be saved`, error)))).then(() => {
        cancel();
        resolve();
      });
    });
    // Judged at once, as they stand by now: what one said earlier may no longer be so.
    const keys = [...alive()].flatMap(([key, source]) => (source.getState().unsaved === 'in-memory' || (ready.has(key) && !handedOver.has(source) && source.getState().viewers) ? [key] : []));
    return keys.length === 0 ? { status: 'safe' } : { status: 'would-lose', keys };
  };

  const overview = async (key: string): Promise<HuapingOverview | null> => {
    await removing.get(key);
    const nothing = { saved: true, suggestionCount: 0, viewers: 0 };
    const stateOf = () => alive().get(key)?.getState();
    const open = stateOf();
    if (open) return overviewOf(open);
    const options = optionsOf(key);
    if (!options) return null;
    // What a removed drawing left on the device is of nothing now.
    const draft = leftOver.has(key) ? undefined : draftFor(options, key);
    const words = await draft?.inTurn(draft.glance);
    const since = stateOf();
    if (since) return overviewOf(since);
    return words ? { ...nothing, saved: !words.hasEdits, suggestionCount: words.suggestionCount } : nothing;
  };

  const sources: HuapingSources = {
    async open(key) {
      checkKey('open', key);
      return keep(key, await load(key));
    },
    peek(key) {
      checkKey('peek', key);
      return ready.get(key);
    },
    release(key) {
      checkKey('release', key);
      const source = ready.get(key);
      if (source) kept.delete(source);
      settle(key);
    },
    overview(key) {
      checkKey('overview', key);
      return overview(key);
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    saveAll,
    get unsaved() {
      return [...alive().values()].reduce<HuapingUnsaved>((worst, source) => WORST[Math.max(WORST.indexOf(worst), WORST.indexOf(source.getState().unsaved))], 'none');
    },
    remove(key) {
      checkKey('remove', key);
      const asked = removing.get(key);
      if (asked) return asked;
      const done = remove(key)
        .catch((error: unknown): RemoveResult => {
          report(`"${key}" could not be removed`, error);
          return { status: 'failed', error: error instanceof Error ? error.message : String(error) };
        })
        .finally(() => removing.delete(key));
      removing.set(key, done);
      return done;
    },
    serve(params, channel) {
      const key = (params as ChannelParams | undefined)?.drawing ?? '';
      const refuse = (code: 'E_INVALID_ARG' | 'E_NOT_FOUND', message: string) => {
        report('a board could not be opened', new Error(message));
        channel.close({ code, message });
      };
      if (!key) return refuse('E_INVALID_ARG', 'The board has a `channel` and no `drawingKey`: give it the key of the drawing beside the channel, as in `<HuapingEditor channel={actions.syncDrawing} drawingKey="plan" />`.');
      void reach(key).then(
        source => (source ? source.serve(params, channel) : refuse('E_NOT_FOUND', `No drawing has the key "${key}": what was given to createHuapingSources, or its \`load\`, answered null for it.`)),
        (error: unknown) => {
          report(`"${key}" could not be opened`, error);
          const { code, reason } = (error && typeof error === 'object' ? error : {}) as { code?: unknown; reason?: unknown };
          const missing = missingReasonOf(error);
          channel.close({
            code: typeof code === 'string' ? code : 'E_IO',
            message: error instanceof Error ? error.message : String(error),
            ...(missing && typeof reason === 'string' ? { reason } : {}),
            ...(missing ? { data: { missing } } : {}),
          });
        },
      );
    },
    bind(page, write) {
      let stop = () => {};
      let shown = 0;
      let source: UnopenedSource | null = null;
      const put = (doc: HuapingPageState, state?: HuapingSourceState) => {
        try {
          page.update(draft => void write(draft, doc, state));
        } catch (error) {
          report(`the \`write\` of a page that shows "${doc.key}" failed`, error);
        }
      };
      let unfollow = () => {};
      /** Keeps to one key, through whichever sources it has while the page is there. */
      const follow = (key: string) => {
        let isShown = false;
        const to = (next: UnopenedSource | null) => {
          if (next === source && isShown) return;
          isShown = true;
          stop();
          stop = () => {};
          source = next;
          if (!next) return put(pageStateOf(key, 'missing', { missing: 'not-found' }));
          const show = (state: HuapingSourceState) => put(pageStateOf(key, 'ready', state), state);
          show(next.getState());
          stop = next.subscribe(show);
        };
        const all = followers.get(key) ?? new Set();
        followers.set(key, all.add(to));
        unfollow = () => {
          all.delete(to);
          if (!all.size && followers.get(key) === all) followers.delete(key);
        };
        to(ready.get(key) ?? null);
      };
      let letGo = () => {};
      const release = () => {
        letGo();
        letGo = () => {};
      };
      /** Both may turn at once, as when a window comes back to the front. */
      let isLooking = false;
      const look = () => {
        if (isLooking || !source) return;
        isLooking = true;
        void source.refresh().finally(() => (isLooking = false));
      };
      const whenBack = (state: HuapingBindablePage<unknown>['visible'] | undefined, onLeave = () => {}) => {
        let was: boolean | undefined;
        return state?.watch(is => {
          if (is && was === false) look();
          if (!is && was !== false) onLeave();
          was = is;
        });
      };
      const offs = [whenBack(page.visible, () => source?.saveOnLeave()), whenBack(page.focused)];
      const leave = () => {
        shown += 1;
        unfollow();
        stop();
        release();
        for (const off of offs) off?.();
      };
      if (page.signal.aborted) leave();
      else page.signal.addEventListener('abort', leave, { once: true });
      return {
        async show(key) {
          checkKey('show', key);
          const turn = ++shown;
          unfollow();
          unfollow = () => {};
          stop();
          stop = () => {};
          source = null;
          // Not before the new one is held, or showing a key again would let go of it.
          const letGoOfLast = letGo;
          letGo = page.signal.aborted ? () => {} : bindTo(key);
          letGoOfLast();
          const wasOpen = ready.has(key);
          put(pageStateOf(key, 'loading'));
          try {
            const opened = await load(key);
            if (turn !== shown) return opened;
            if (!opened) {
              put(pageStateOf(key, 'missing', { missing: 'not-found' }));
              return null;
            }
            follow(key);
            // One opened before may have missed a change while no page showed it.
            if (wasOpen) void opened.refresh();
            return opened;
          } catch (error) {
            const missing = missingReasonOf(error);
            if (!missing) report(`"${key}" could not be opened`, error);
            if (turn === shown) put(pageStateOf(key, missing ? 'missing' : 'failed', missing ? { missing } : { error: error instanceof Error ? error.message : String(error) }));
            return null;
          }
        },
      };
    },
  };
  lenders.set(sources, { open: async key => lend(key, await load(key)), peek: key => ready.get(key), overview });
  return sources;
}
