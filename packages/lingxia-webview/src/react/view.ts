import * as React from "react";
import { getLanguage, subscribeLanguage, t } from "../bridge/index.js";
import {
  getPageActions,
  getPageSnapshot,
  subscribePageSnapshot,
  type ActionMap,
  type DeepReadonly,
  type Snapshot,
  type View,
} from "../runtime/index.js";

/**
 * This page's Logic state and actions: `useView<typeof page>()` with
 * `import type page from './index.ts'`, or `useView<Actions, Data>()`. The
 * page mounts once its first state has arrived, so `data` is whole from the
 * first render, and it follows every `page.update`. `data` is readonly: Logic
 * owns it (in a dev session a write throws).
 */
export function useView<A = ActionMap, D = Snapshot>(): View<A, D> {
  const data = React.useSyncExternalStore(
    subscribePageSnapshot,
    getPageSnapshot<DeepReadonly<D>>,
    getPageSnapshot<DeepReadonly<D>>,
  );
  return { data, actions: getPageActions() } as View<A, D>;
}

/**
 * The lxapp's `t(key, args)` from its `i18n/` catalogues, in the page's
 * language; the component re-renders when that language changes.
 */
export function useText(): typeof t {
  const language = React.useSyncExternalStore(subscribeLanguage, getLanguage, getLanguage);
  return React.useMemo(
    () => ((...args: Parameters<typeof t>) => t(...args)) as typeof t,
    [language],
  );
}
