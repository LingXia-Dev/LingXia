import type { TourPlacement } from './Tour';

export const tourParts = {
  callout: 'view',
  caret: 'view',
  title: 'text',
  description: 'text',
  footer: 'view',
  count: 'text',
  actions: 'view',
  quiet: 'Button',
} as const;

/** A callout on the inverted surface, as InfoTip\'s note is, so it reads as apart from the page it points at. */
export const tourRecipe = {
  /** Anchored to the target and kept clear of it by its margin, on whichever side it lands. */
  callout: {
    base: 'w-72 m-3 p-4 gap-2 rounded-container bg-text shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0',
  },
  /**
   * A square turned on its corner, half out of the callout's edge facing the target, on the target's
   * center line even when the callout is pushed in from a screen edge; large enough to read against a filled target.
   * Its tip is rounded in step with the callout's corners. Hidden until the callout lands on its side.
   */
  caret: {
    base: 'absolute size-4 rotate-45 rounded-[calc(var(--radius-container)/7)] bg-text opacity-0',
    side: {
      bottom: '-top-2 start-[anchor(center)] -ms-2 side-bottom:opacity-100',
      top: '-bottom-2 start-[anchor(center)] -ms-2 side-top:opacity-100',
      end: '-start-2 top-[anchor(center)] -mt-2 side-end:opacity-100',
      start: '-end-2 top-[anchor(center)] -mt-2 side-start:opacity-100',
    } satisfies Record<TourPlacement, string>,
  },
  title: {
    base: 'text-body font-semibold text-surface text-balance',
  },
  description: {
    base: 'text-footnote text-surface whitespace-pre-line',
  },
  /** At large text the buttons wrap under the count, kept at the end. */
  footer: {
    base: 'flex-row flex-wrap items-center justify-between gap-x-3 gap-y-2 pt-1',
  },
  count: {
    base: 'text-caption text-surface/70 tabular-nums',
  },
  actions: {
    base: 'flex-row flex-wrap items-center justify-end gap-1 ms-auto',
  },
  /** Ghost buttons on the inverted surface take its text color. */
  quiet: {
    base: 'text-surface hover:bg-surface/10 active:bg-surface/15',
  },
} as const;
