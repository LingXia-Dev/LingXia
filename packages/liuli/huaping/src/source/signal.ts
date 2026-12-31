/** The part of `AbortSignal` Huaping uses; Logic has it, the package's ES lib does not declare it. */
export interface AbortSignalLike {
  /** Whether the caller ended the wait. */
  readonly aborted: boolean;
  /** Calls `listener` when the wait ends by abort. */
  addEventListener(type: 'abort', listener: () => void, options?: {
    /** @default false */
    readonly once?: boolean;
  }): void;
  /** Stops listening for an abort. */
  removeEventListener(type: 'abort', listener: () => void): void;
}

declare const AbortSignal: { timeout(ms: number): AbortSignalLike };

/** Runs `run` after `ms`, unless the returned function is called first. */
export function after(ms: number, run: () => void): () => void {
  let isWanted = true;
  AbortSignal.timeout(ms).addEventListener('abort', () => isWanted && run(), { once: true });
  return () => {
    isWanted = false;
  };
}

/** Waits for `work`, whose signal is aborted when it takes longer than `ms`; then rejects with what `late` gives. */
export function withDeadline<Result>(ms: number, work: (signal: AbortSignal) => Promise<Result>, late: () => Error): Promise<Result> {
  const ended = new AbortController();
  return new Promise<Result>((resolve, reject) => {
    const cancel = after(ms, () => {
      reject(late());
      ended.abort();
    });
    Promise.resolve(work(ended.signal)).then(resolve, reject).finally(cancel);
  });
}
