import { createJinshuSource } from './source.ts';
import { draftStorageKeyOf, internals } from './internal.ts';
import { missingReasonOf } from './file.ts';
import { pageStateOf, type JinshuPageState } from './page.ts';
import type { ChannelParams, JinshuChannel, JinshuSource, JinshuSourceOptions, JinshuSourceState } from './types.ts';

/** The part of a Logic page (`definePage`'s `setup(page)`) a binding uses. */
export interface JinshuBindablePage<Data> {
  update(recipe: (draft: Data) => void): void;
  /** Aborted as the page unloads. */
  readonly signal: AbortSignal;
  readonly visible: { watch(callback: (visible: boolean) => unknown): () => void };
  readonly focused?: { watch(callback: (focused: boolean) => unknown): () => void };
}

export interface JinshuSources {
  /**
   * The one source for `key`, made on first use: a stored draft is restored, else the document is
   * loaded. Pages and agent tools open the same key and share its draft; `null` for an unknown key.
   */
  open(key: string): Promise<JinshuSource | null>;
  /** The source for `key` if something already opened it, without loading anything. */
  peek(key: string): JinshuSource | undefined;
  /**
   * Moves the unsaved draft kept for `fromKey` to `toKey`, as when a reopened file comes back under a
   * new key; call it before `toKey` opens. Never replaces a draft `toKey` has; true when one moved.
   */
  moveDraft(fromKey: string, toKey: string): Promise<boolean>;
  /**
   * A page's `syncDoc` action as it is: serves the document the component asked for (`docKey`). An
   * unknown key closes the channel with `NOT_FOUND`.
   */
  readonly serve: (params: ChannelParams | undefined, channel: JinshuChannel) => void;
  /**
   * Shows a document's state in a page's data while the page shows it: `write` runs now and on every
   * change. Hiding or unloading the page is the person leaving: an auto-saving draft saves at once.
   * The source and its draft outlive the page, for other pages and agents.
   */
  bind<Data>(
    page: JinshuBindablePage<Data>,
    write: (draft: Data, doc: JinshuPageState, state: JinshuSourceState | undefined) => void,
  ): JinshuPageBinding;
}

export interface JinshuPageBinding {
  /** Shows the document `key`, from `onLoad` or later; showing another one stops following the first. */
  show(key: string): Promise<JinshuSource | null>;
  /** Runs `write` again with the current state, after something else `write` reads changed. */
  refresh(): void;
}

/** Keeps one source per document key for as long as Logic runs; no page owns one. */
export function createJinshuSources(
  optionsFor: (key: string) => Omit<JinshuSourceOptions, 'key'> | null,
): JinshuSources {
  const sources = new Map<string, JinshuSource>();
  const ready = new Map<string, Promise<JinshuSource | null>>();

  const open = (key: string): Promise<JinshuSource | null> => {
    const known = ready.get(key);
    if (known) return known;
    const options = optionsFor(key);
    if (!options) return Promise.resolve(null);
    const source = createJinshuSource({ ...options, key });
    sources.set(key, source);
    const inner = internals(source);
    const opened = inner
      .restoreDraft()
      .then(restored => (restored || !options.load ? source : inner.load().then(() => source)));
    ready.set(key, opened);
    // A failed load is not kept: the next open tries again.
    opened.catch(() => {
      if (ready.get(key) !== opened) return;
      ready.delete(key);
      sources.delete(key);
    });
    return opened;
  };

  const serve = (params: ChannelParams | undefined, channel: JinshuChannel): void => {
    const key = params?.doc;
    void open(typeof key === 'string' ? key : '').then(
      source => {
        if (source) source.serve(params, channel);
        else channel.close({ code: 'E_NOT_FOUND', message: `No document "${String(key ?? '')}"` });
      },
      (err: unknown) => {
        const { code, reason } = (err && typeof err === 'object' ? err : {}) as { code?: unknown; reason?: unknown };
        const missingReason = missingReasonOf(err);
        channel.close({
          code: missingReason && typeof code === 'string' ? code : 'E_IO',
          message: err instanceof Error ? err.message : String(err),
          ...(missingReason && typeof reason === 'string' ? { reason } : {}),
          // The editor shows the file's own notice in place of the document.
          ...(missingReason ? { data: { missingReason } } : {}),
        });
      },
    );
  };

  const moveDraft = async (fromKey: string, toKey: string): Promise<boolean> => {
    if (fromKey === toKey) return false;
    const from = optionsFor(fromKey)?.storage;
    const to = optionsFor(toKey)?.storage;
    if (!from || !to) return false;
    const draft = await from.get(draftStorageKeyOf(fromKey));
    if (draft === undefined || draft === null) return false;
    const existing = await to.get(draftStorageKeyOf(toKey));
    if (existing !== undefined && existing !== null) return false;
    await to.set(draftStorageKeyOf(toKey), draft);
    await from.delete(draftStorageKeyOf(fromKey));
    return true;
  };

  return {
    open,
    peek: key => sources.get(key),
    moveDraft,
    serve,
    bind(page, write) {
      let stop = () => {};
      let shown = 0;
      let leaving: JinshuSource | undefined;
      let current: { key: string; follow?: (state: JinshuSourceState) => void } | undefined;
      const put = (doc: JinshuPageState, state: JinshuSourceState | undefined) => page.update(d => void write(d, doc, state));
      const offVisible = page.visible.watch(visible => {
        if (!visible && leaving) internals(leaving).saveOnLeave();
      });
      let wasFocused: boolean | undefined;
      const offFocused = page.focused?.watch(focused => {
        const gained = wasFocused === false && focused === true;
        wasFocused = focused;
        if (gained && leaving) void leaving.refresh();
      });
      page.signal.addEventListener(
        'abort',
        () => {
          stop();
          offVisible();
          offFocused?.();
          if (leaving) internals(leaving).saveOnLeave();
        },
        { once: true },
      );
      return {
        refresh() {
          if (current?.follow && leaving) current.follow(leaving.getState());
        },
        async show(key) {
          if (leaving && leaving.key === key) {
            current?.follow?.(leaving.getState());
            return leaving;
          }
          const token = ++shown;
          current = { key };
          stop();
          if (leaving && leaving.key !== key) internals(leaving).saveOnLeave();
          leaving = undefined;
          put(pageStateOf(key, 'loading'), undefined);
          // A source opened before may have missed a change to its file while no page showed it.
          const reopened = sources.has(key);
          let source: JinshuSource | null;
          try {
            source = await open(key);
          } catch (err) {
            if (token === shown) put(pageStateOf(key, 'failed', undefined, err instanceof Error ? err.message : String(err)), undefined);
            return null;
          }
          if (token !== shown) return source;
          if (!source) {
            put(pageStateOf(key, 'missing'), undefined);
            return null;
          }
          const follow = (state: JinshuSourceState) => put(pageStateOf(key, 'ready', state), state);
          current = { key, follow };
          follow(source.getState());
          stop = source.subscribe(follow);
          leaving = source;
          if (reopened) void source.refresh();
          return source;
        },
      };
    },
  };
}
