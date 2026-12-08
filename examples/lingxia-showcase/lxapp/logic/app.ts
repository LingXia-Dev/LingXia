import { defineStore, type AppLifecycleEventArgs } from '@lingxia/logic';

/** Lifecycle counts the App and home page keep for `lxdev test`, which reads them as `globalThis.showcaseAppState`. */
export const appState = {
  lifecycle: {
    launches: 0,
    shows: 0,
    hides: 0,
    last: '',
    pageHides: 0,
    pageShows: 0,
    /** The last App `onShow` options, for reopen probes in specs. */
    lastShow: undefined as AppLifecycleEventArgs | undefined,
  },
};
(globalThis as Record<string, unknown>).showcaseAppState = appState;

/** The device's public address: `''` while it is looked up, `null` when the lookup failed. */
export const publicIp = defineStore<string | null>('');
