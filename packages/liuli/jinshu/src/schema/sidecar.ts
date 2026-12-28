import type { JinshuDocument } from './types.ts';

/** Top-level block indexes an `applyOps` batch left as they were: validating its result does not fail the batch on them. */
export const untouchedTops = new WeakMap<JinshuDocument, { has(top: number): boolean }>();

/** Ids `loadDocument` replaced because they did not match the id pattern, old to new. */
export const remintedIds = new WeakMap<JinshuDocument, ReadonlyMap<string, string>>();
