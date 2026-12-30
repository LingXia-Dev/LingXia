interface NetworkStatus {
  get(): { readonly connected: boolean };
  watch(callback: (status: { readonly connected: boolean }) => void): () => void;
}

/** The host's own, so nothing has to be set up; there is none in plain Node. */
declare const lx: { readonly network?: { readonly status?: NetworkStatus } } | undefined;

/** Runs `back` once the device is online again, unless stopped before. Undefined when it is online, or nothing here can tell. */
export function whenOnline(back: () => void): (() => void) | undefined {
  try {
    const status = typeof lx === 'undefined' ? undefined : lx.network?.status;
    if (!status || status.get().connected) return undefined;
    let isOver = false;
    let unwatch: (() => void) | undefined;
    const stop = () => {
      isOver = true;
      unwatch?.();
    };
    unwatch = status.watch(({ connected }) => {
      if (isOver || !connected) return;
      stop();
      back();
    });
    if (isOver) unwatch();
    return stop;
  } catch {
    return undefined;
  }
}
