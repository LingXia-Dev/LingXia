import type { ConfiguredPageName } from "@lingxia/logic";

/** A page the lxapp declares: a directory under `pages/`, named by the directory. */
export interface DeclaredPage {
  readonly name: ConfiguredPageName;
  /** `pages/<directories>/index`, relative to the lxapp. */
  readonly path: string;
}

declare global {
  // Set by the `lxdev test` bundle before any spec module runs.
  // eslint-disable-next-line no-var
  var __LINGXIA_TEST_PAGES__: readonly DeclaredPage[] | undefined;
}

const outside = (): never => {
  throw new Error("`pages` from @lingxia/test is filled in by `lxdev test`; run the spec there");
};

/**
 * The pages the lxapp under test declares, entry first, known while specs register, so a spec can
 * be written per page. `t.app.pages()` is what the running app reports.
 */
export const pages: readonly DeclaredPage[] =
  globalThis.__LINGXIA_TEST_PAGES__ ??
  new Proxy(Object.freeze([]) as readonly DeclaredPage[], { get: outside, has: outside, ownKeys: outside });
