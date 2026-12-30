import type { DialogSize } from './Dialog';

type Edge = 'start' | 'end';

export const dialogParts = {
  panel: 'dialog',
  grabber: 'view',
  media: 'view',
  mediaClose: 'button',
  header: 'view',
  title: 'text',
  headerEnd: 'view',
  close: 'button',
  closeIcon: 'vector',
  description: 'text',
  body: 'scroll',
  content: 'view',
  footer: 'view',
  failure: 'view',
  failureIcon: 'vector',
  failureText: 'text',
} as const;

/**
 * A modal panel. Centered, it fades and scales from 95%; on a side edge it slides in from that edge, rounded
 * on its inner side; on the bottom edge it slides up, rounded at the top, and follows the finger between its
 * detents, keeping to 640 px centered on a wide screen. Under reduced motion each only fades. The backdrop is
 * the primitive's `bg-scrim`.
 */
export const dialogRecipe = {
  panel: {
    base: 'gap-4',
    /** Liquid Glass floating modal or sheet surface. */
    glass: 'glass-regular bg-transparent border-transparent shadow-none',
    center: 'p-5 transition duration-base ease-standard starting:opacity-0 exit:opacity-0',
    /** A floating panel sits on the overlay surface and rises 8 px into place; it holds a scroll, which the View never scales. */
    floating: 'w-[90%] max-h-[85vh] rounded-dialog border border-line bg-surface-overlay shadow-modal motion-safe:starting:translate-y-2 motion-safe:exit:translate-y-2',
    /** Of glass, it is rounder: concentric with the capsules its actions become. */
    glassFloating: 'rounded-[calc(var(--radius-3xl)*1.4)]',
    /** `full` has nothing behind it to float over: it is a page, on the page's canvas, and only fades. */
    size: { sm: 'max-w-90', md: 'max-w-120', lg: 'max-w-160', full: 'w-full h-full rounded-none bg-canvas' } satisfies Record<DialogSize, string>,
    side: 'h-full w-[88%] p-5 border-line bg-surface-overlay shadow-modal transition duration-slow ease-standard starting:opacity-0 exit:opacity-0',
    edge: {
      end: 'ms-auto me-0 rounded-s-dialog border-s motion-safe:starting:translate-x-full motion-safe:exit:translate-x-full rtl:motion-safe:starting:-translate-x-full rtl:motion-safe:exit:-translate-x-full',
      start: 'me-auto ms-0 rounded-e-dialog border-e motion-safe:starting:-translate-x-full motion-safe:exit:-translate-x-full rtl:motion-safe:starting:translate-x-full rtl:motion-safe:exit:translate-x-full',
    } satisfies Record<Edge, string>,
    sideSize: { sm: 'max-w-80', md: 'max-w-105', lg: 'max-w-140' } satisfies Record<Exclude<DialogSize, 'full'>, string>,
    bottom: 'mt-auto mb-0 w-full max-w-160 px-5 pt-2 pb-5 rounded-t-dialog border border-b-0 border-line bg-surface-overlay shadow-modal transition duration-slow ease-spring motion-safe:starting:translate-y-full motion-safe:exit:translate-y-full motion-reduce:starting:opacity-0 motion-reduce:exit:opacity-0',
    /** Of glass and as tall as its content: clear of every edge, round at every corner; it leaves past the gap under it. */
    inset: 'mt-auto mb-2 mx-auto max-w-160 px-5 pt-2 pb-5 rounded-[calc(var(--radius-3xl)*1.4)] transition duration-slow ease-spring motion-safe:starting:translate-y-[115%] motion-safe:exit:translate-y-[115%] motion-reduce:starting:opacity-0 motion-reduce:exit:opacity-0',
    detents: { fit: 'max-h-[90vh]', expandable: 'h-[90vh]' },
    /** With content that scrolls itself, a panel sized by its content stands at its tallest instead. */
    tall: { center: 'h-[85vh]', sheet: 'h-[90vh]' },
  },
  /** At the bottom, the handle that says the sheet moves; decoration, as the sheet itself is the adjustable. */
  grabber: {
    base: 'self-center w-9 h-1 rounded-full bg-text/20 contrast-more:bg-line-strong',
    /** With no header between them, the description comes as near as under a title. */
    described: '-mb-2',
  },
  /** The picture above the title: it undoes the panel's padding to reach three edges, and takes the top corners. */
  media: {
    base: 'relative -mx-5 -mt-5 overflow-hidden',
    floating: 'rounded-t-dialog',
    glass: 'rounded-t-[calc(var(--radius-3xl)*1.4)]',
    picture: 'self-stretch',
  },
  /** Over a picture the close button brings its own dock, so it reads on any image. */
  mediaClose: {
    base: 'absolute end-3 top-3 size-8 items-center justify-center rounded-full bg-media text-on-media focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
  },
  header: {
    base: 'flex-row items-start gap-3',

    sheet: 'min-h-8',
    /** A sheet's description, nearer the title than the panel's gap. */
    described: '-mb-2',
    /** No title drawn: the close button and any header action keep to the end. */
    bare: 'justify-end',
  },
  title: {
    base: 'grow basis-0 min-w-0 text-title font-semibold tracking-tight text-text break-words',
    sheet: 'pt-1',
  },
  /** One small control beside the title, on the close button's line. */
  headerEnd: {
    base: 'shrink-0 flex-row items-center gap-1 min-h-8 -mt-1',
    sheet: 'mt-0',
  },
  close: {
    base: 'size-8 -me-1.5 -mt-1 items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    sheet: 'mt-0',
  },
  closeIcon: {
    base: 'size-5',
  },
  /** The body's first lines: it scrolls with the content, so the buttons stay in reach however long it is. */
  description: {
    base: 'text-body whitespace-pre-line break-words',
    /** With the body's gap, the panel's gap. */
    above: 'mb-1',
    /** On glass what must be read keeps the full ink. */
    ink: { solid: 'text-muted', glass: 'text-text' },
    sheet: '-mt-2',
  },
  body: {
    base: 'shrink min-h-0 gap-3 -mx-5 px-5',
    /** Full screen, on a side or at the bottom, the body takes the height the header and footer leave. */
    fill: 'grow',
    sheet: 'overscroll-contain',
  },
  /**
   * With `contentScrolls`, the body's place without its scroll: one cell that takes the height the header and
   * footer leave, which its child fills on both axes.
   */
  content: {
    base: 'grow shrink basis-0 min-h-0 grid grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)]',
    /** A long description scrolls above it rather than closing it up. */
    described: 'min-h-1/3',
  },
  footer: {
    base: 'gap-2',
    row: 'flex-row flex-wrap justify-end',
    /** On a phone, when a label would not fit its share of the row: one action a row, each the footer's width, the main one on top. */
    stacked: 'flex-col',
  },
  /** An AlertDialog's destructive action on glass: the danger is the word's, over the same soft fill as Cancel. */
  destructive: {
    base: 'text-danger',
  },
  /**
   * An AlertDialog's failed action, right above the buttons and never scrolled away: the words in the body
   * color, which reads on every surface, marked by the danger glyph.
   */
  failure: {
    base: 'flex-row items-start gap-2',
  },
  failureIcon: {
    base: 'size-5 shrink-0 text-danger',
  },
  failureText: {
    base: 'flex-1 min-w-0 text-body text-text break-words',
  },
} as const;
