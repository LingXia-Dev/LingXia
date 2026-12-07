import type { AbortSignalLike } from './signal.ts';
import type { ChannelParams, JinshuSource, JinshuSourceState, MinimalChannelEndpoint } from './types.ts';

/** The part of a Logic page (`definePage`'s `setup(page)`) the binding uses. */
export interface MinimalPageContext {
  update(recipe: (draft: any) => void): void;
  /** Aborted as the page unloads. */
  readonly signal?: AbortSignalLike;
  /** `page.visible`: hiding the page counts as leaving the document. */
  readonly visible?: { watch(callback: (visible: boolean) => void): () => void };
}

/** The flags `bindJinshuPage` keeps in the page's data, for the page's own chrome. */
export interface JinshuPageFlags {
  readonly dirty: boolean;
  readonly saving: boolean;
  readonly saveStatus: JinshuSourceState['saveStatus'];
  readonly docProblems: number;
  readonly pendingSuggestions: number;
}

/**
 * Shows a shared source on a page: its compact flags go into the page's data and `syncDoc` serves
 * its channel. Hiding or unloading the page saves an auto-saving draft at once (`saveOnLeave`);
 * unloading stops the flags only, and the source and its draft live on for other pages and agents.
 */
export function bindJinshuPage(
  page: MinimalPageContext,
  source: JinshuSource,
): { readonly syncDoc: (params: unknown, channel: MinimalChannelEndpoint) => void } {
  const pushFlags = (s: JinshuSourceState) => {
    const flags: JinshuPageFlags = {
      dirty: s.dirty,
      saving: s.saving,
      saveStatus: s.saveStatus,
      docProblems: s.problems.length,
      pendingSuggestions: s.suggestions.length,
    };
    page.update(d => void Object.assign(d, flags));
  };
  pushFlags(source.getState());
  const unsub = source.subscribe(pushFlags);
  let shown = true;
  const offVisible = page.visible?.watch(visible => {
    if (shown && !visible) source.saveOnLeave();
    shown = visible;
  });
  page.signal?.addEventListener(
    'abort',
    () => {
      unsub();
      offVisible?.();
      source.saveOnLeave();
    },
    { once: true },
  );
  return {
    syncDoc(params, channel) {
      source.serve(channel, params as ChannelParams | undefined);
    },
  };
}
