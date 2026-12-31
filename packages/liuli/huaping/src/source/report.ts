// Neither a page's nor Node's types come with this package.
declare const console: { error(...words: unknown[]): void };

/** The app's developer reads this in the log, while the person sees a plain sentence. */
export const report = (what: string, error: unknown): void => console.error(`Huaping: ${what}`, error);
