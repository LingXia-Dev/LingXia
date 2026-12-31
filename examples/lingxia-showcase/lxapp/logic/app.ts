/** Lifecycle counts the App and home page keep for `lxdev test`, which reads them as `globalThis.showcaseAppState`. */
export const appState = {
  lifecycle: {
    launches: 0,
    shows: 0,
    hides: 0,
    last: '',
    pageHides: 0,
    pageShows: 0,
  },
};
(globalThis as Record<string, unknown>).showcaseAppState = appState;
