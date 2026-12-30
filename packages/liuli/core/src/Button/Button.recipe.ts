import type { ButtonEdge, ButtonSize, ButtonVariant, ButtonWidth } from './Button';

/** The element each part lands on. */
export const buttonParts = { root: 'button', glyph: 'vector', icon: 'view', spinner: 'view', label: 'text', reason: 'text' } as const;

/** Button classes by part, then by prop value. */
export const buttonRecipe = {
  root: {
    // Neighbors never squeeze a button into wrapping its label; only a button wider than its whole row wraps it.
    base: 'flex-row items-center shrink-0 rounded-control transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    variant: {
      primary: 'bg-accent-solid text-on-accent-solid border border-transparent shadow-control-solid hover:bg-accent-solid-hover active:bg-accent-solid-pressed',
      secondary: 'bg-surface text-text border border-line shadow-control hover:bg-text/5 active:bg-text/8',
      /** A soft ink fill, no edge or shadow: lighter than secondary, firmer than ghost. */
      tonal: 'bg-text/6 text-text border border-transparent hover:bg-text/10 active:bg-text/14',
      ghost: 'bg-transparent text-text border border-transparent hover:bg-text/5 active:bg-text/8',
      link: 'bg-transparent text-accent border border-transparent hover:bg-accent/6 active:bg-accent/10',
      destructive: 'bg-danger-solid text-on-danger-solid border border-transparent shadow-control-solid hover:bg-danger-solid-hover active:bg-danger-solid-pressed',
      /** Translucent Liquid Glass for floating controls over rich or scrolling content: a capsule, which swells under a finger. */
      glass: 'glass-regular rounded-full bg-transparent text-text border border-transparent transition-[transform,background-color] duration-fast ease-spring-bouncy hover:bg-text/5 active:bg-text/8 motion-safe:active:scale-[1.08]',
      /** Prominent Liquid Glass for the primary floating action: the accent is the surface. Hover and press step away from its ink. */
      'glass-prominent': 'glass-prominent rounded-full bg-transparent text-on-accent border border-transparent transition-[transform,background-color] duration-fast ease-spring-bouncy hover:bg-text/5 active:bg-text/8 motion-safe:active:scale-[1.08]',
    } satisfies Record<ButtonVariant, string>,
    /**
     * Disabled drops the variant's color for a faint ink fill and muted text, which stays above
     * 4.5:1 in both themes; fading the variant would leave its label below 3:1.
     */
    disabled: {
      primary: 'disabled:bg-text/6 disabled:text-muted disabled:border-transparent disabled:shadow-none',
      secondary: 'disabled:bg-text/6 disabled:text-muted disabled:border-transparent disabled:shadow-none',
      tonal: 'disabled:text-muted',
      ghost: 'disabled:text-muted',
      link: 'disabled:text-muted',
      destructive: 'disabled:bg-text/6 disabled:text-muted disabled:border-transparent disabled:shadow-none',
      glass: 'disabled:text-muted',
      /** The accent goes with the action. */
      'glass-prominent': 'disabled:glass-regular disabled:text-muted',
    } satisfies Record<ButtonVariant, string>,
    /**
     * The vertical padding is a one-line label's own gap, (min height − border − line height) / 2, so one line
     * still sits at the min height and a wrapped label keeps that room above its first line and below its last.
     */
    size: {
      sm: 'min-h-control-sm px-3 py-1.5 gap-1.5',
      md: 'min-h-control-md px-4 py-2 gap-2',
      lg: 'min-h-control-lg px-5 py-2.75 gap-2',
    } satisfies Record<ButtonSize, string>,
    /** Square, for a trigger that shows only its icon. */
    square: {
      sm: 'size-control-sm p-0',
      md: 'size-control-md p-0',
      lg: 'size-control-lg p-0',
    } satisfies Record<ButtonSize, string>,
    /** In a modal footer at compact width: an equal share of the row, until a label does not fit it and the footer stacks. */
    share: 'grow basis-0',
    width: {
      content: 'self-start',
      fill: 'self-stretch',
    } satisfies Record<ButtonWidth, string>,
    /**
     * A button wider than its row wraps its label. Not with an edge: the row is measured without the
     * hanging padding, so 100% of it is narrower than the label and a short label would wrap.
     */
    fit: 'max-w-full',
    // Padding plus the 1 pt border hang past the edge; an icon adds its drawing's inset (5/24 of its box). A square hangs its
    // inset around the glyph: (square − glyph) / 2 plus that drawing inset.
    edge: {
      start: {
        label: { sm: '-ms-[calc(var(--spacing)*3+1px)]', md: '-ms-[calc(var(--spacing)*4+1px)]', lg: '-ms-[calc(var(--spacing)*5+1px)]' },
        icon: { sm: '-ms-[calc(var(--spacing)*3.8325+1px)]', md: '-ms-[calc(var(--spacing)*4.9375+1px)]', lg: '-ms-[calc(var(--spacing)*6.0425+1px)]' },
        square: { sm: '-ms-[calc(var(--spacing)*2.8325)]', md: '-ms-[calc(var(--spacing)*3.6875)]', lg: '-ms-[calc(var(--spacing)*4.5425)]' },
      },
      end: {
        label: { sm: '-me-[calc(var(--spacing)*3+1px)]', md: '-me-[calc(var(--spacing)*4+1px)]', lg: '-me-[calc(var(--spacing)*5+1px)]' },
        icon: { sm: '-me-[calc(var(--spacing)*3.8325+1px)]', md: '-me-[calc(var(--spacing)*4.9375+1px)]', lg: '-me-[calc(var(--spacing)*6.0425+1px)]' },
        square: { sm: '-me-[calc(var(--spacing)*2.8325)]', md: '-me-[calc(var(--spacing)*3.6875)]', lg: '-me-[calc(var(--spacing)*4.5425)]' },
      },
    } satisfies Record<ButtonEdge, Record<'label' | 'icon' | 'square', Record<ButtonSize, string>>>,
    /** A link where a part sets an edge: no padding on that side, so its text meets the content edge. */
    flush: { start: 'ps-0', end: 'pe-0' } satisfies Record<ButtonEdge, string>,
    /**
     * In an attached group: neighbors share an edge and only the group's ends are round. The focus
     * ring is drawn inside the button, where the next button cannot cover it.
     */
    attached: 'rounded-none first:rounded-s-control last:rounded-e-control -ms-px first:ms-0 focus-visible:ring-0 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    /** Centered; in a stacked group the labels start together, so their icons line up. */
    justify: { center: 'justify-center-safe', start: 'justify-start' },
    /** `attached`, stacked: neighbors share a top and bottom edge. */
    attachedVertical: 'rounded-none first:rounded-t-control last:rounded-b-control -mt-px first:mt-0 focus-visible:ring-0 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    /** Inside an attached glass ButtonGroup: the group owns the glass slab; each segment draws only ink and a hairline seam. */
    attachedGlass: 'first:rounded-s-full last:rounded-e-full bg-transparent text-text border-0 border-s border-line first:border-s-0 ms-0 hover:bg-text/5 active:bg-text/8',
    attachedGlassVertical: 'bg-transparent text-text border-0 border-t border-line first:border-t-0 mt-0 hover:bg-text/5 active:bg-text/8',
    /** In an attached prominent group the slab is the accent. */
    attachedProminent: 'text-on-accent disabled:text-on-accent disabled:opacity-60',
    /** On an accent fill, where an accent focus ring would vanish. */
    attachedAccentFocus: 'focus-visible:inset-ring-on-accent',
    /** Inside a padded glass capsule: concentric with it, fill and focus ring alike. */
    clustered: 'rounded-full',
    /** Joined to a field: its edge and no lift, so the button reads as the row's end. */
    fieldEdge: 'border-line-strong shadow-none',
  },
  glyph: {
    size: { sm: 'size-4 shrink-0', md: 'size-4.5 shrink-0', lg: 'size-5 shrink-0' } satisfies Record<ButtonSize, string>,
  },
  icon: {
    base: 'items-center justify-center',
  },
  spinner: {
    base: 'motion-safe:animate-spin',
    size: { sm: 'size-4', md: 'size-4', lg: 'size-5' } satisfies Record<ButtonSize, string>,
  },
  label: {
    /** As the button places it: a label that wraps fills the button's width, so each line is centered, or starts with its neighbors'. */
    align: { center: 'text-center', start: 'text-start' },
    /** A link reads as text in a sentence, so it keeps the regular weight. */
    weight: { primary: 'font-medium', secondary: 'font-medium', tonal: 'font-medium', ghost: 'font-medium', link: 'font-normal', destructive: 'font-medium', glass: 'font-medium', 'glass-prominent': 'font-semibold' } satisfies Record<ButtonVariant, string>,
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<ButtonSize, string>,
  },
  /** The disabled reason: not drawn, read as the description. */
  reason: {
    base: 'sr-only',
  },
} as const;
