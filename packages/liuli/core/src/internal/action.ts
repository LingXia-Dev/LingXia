/** An `*Action` callback's result: nothing when it is done at once, or a promise to wait on. */
export type ActionResult = void | Promise<unknown>;

/** Runs an `*Action` callback: `undefined` when it finished at once, else a promise of it; a synchronous throw rejects. */
export function runAction<Args extends unknown[]>(action: (...args: Args) => ActionResult, ...args: Args): Promise<unknown> | undefined {
  try {
    const result: unknown = action(...args);
    return typeof (result as PromiseLike<unknown> | undefined)?.then === 'function' ? Promise.resolve(result) : undefined;
  } catch (error) {
    return Promise.reject(error);
  }
}
