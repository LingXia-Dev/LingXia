import type { Sketch } from './sketch.ts';

/** Runs the recipe of an `edit`: what it does later would change nothing any more. */
export function runRecipe(recipe: (plan: Sketch) => unknown, plan: Sketch): void {
  const answer = recipe(plan) as (PromiseLike<unknown> & Partial<Sketch>) | null | undefined;
  if (typeof answer?.then === 'function') throw new TypeError('Huaping: the recipe of `edit` cannot wait for anything; get what it needs first.');
  if (answer && (answer as unknown) !== plan && typeof answer.drawing === 'function') throw new TypeError('Huaping: the recipe of `edit` made a sketch of its own, which changes nothing; use the one it is given: edit(plan => plan.shape(…)).');
}
