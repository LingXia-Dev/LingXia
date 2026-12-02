import {
  getPageActions,
  getPageSnapshot,
  subscribePageSnapshot,
  whenPageReady,
  waitForPageState,
  type ActionMap,
  type Snapshot,
  type View,
} from "@lingxia/page-runtime";

/**
 * Resolves once the first state arrives. By default a delayed startup shows
 * a fault panel and keeps waiting, just like React. An explicit timeout
 * rejects instead; `null` waits without the panel. Await before `getView()`.
 */
export function pageReady(options?: { timeoutMs?: number | null }): Promise<void> {
  return options?.timeoutMs === undefined ? waitForPageState() : whenPageReady(options);
}

/**
 * This page's Logic state and actions, as React's `useView`:
 * `getView<typeof page>()` with `import type page from './index.ts'`, or
 * `getView<Actions, Data>()`. `data` is readonly: Logic owns it (in a dev
 * session a write throws).
 */
export function getView<A = ActionMap, D = Snapshot>(): View<A, D> {
  return { data: getPageSnapshot(), actions: getPageActions() } as View<A, D>;
}

/** Follow the page's state. Change-only; read it with `getView()`. Returns an unsubscribe. */
export function subscribeView(listener: () => void): () => void {
  return subscribePageSnapshot(listener);
}
