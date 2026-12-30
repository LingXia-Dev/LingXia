import type { ToggleButtonSize } from './ToggleButton';

export const toggleButtonParts = { root: 'button', glyph: 'vector', label: 'text' } as const;

/**
 * A secondary button that stays down while on: the soft accent fill and an accent hairline, so the
 * state is in the fill and the edge, not the label's color alone. Disabled keeps that fill when on,
 * so a locked option still shows its state.
 */
export const toggleButtonRecipe = {
  root: {
    base: 'flex-row items-center justify-center-safe gap-1.5 rounded-control border transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    off: 'bg-surface text-text border-line-strong shadow-control hover:bg-text/5 active:bg-text/8 disabled:bg-text/6 disabled:text-muted disabled:border-transparent disabled:shadow-none',
    on: 'bg-accent-soft text-text border-accent hover:bg-accent/16 active:bg-accent/20 disabled:bg-accent-soft/50 disabled:text-faint disabled:border-transparent',
    /** Ghost, for a toolbar beside icon buttons: no edge or fill until hovered; on, the soft accent fill alone. */
    ghost: {
      off: 'bg-transparent text-text border-transparent hover:bg-text/5 active:bg-text/8 disabled:text-muted',
      on: 'bg-accent-soft text-accent border-transparent hover:bg-accent/16 active:bg-accent/20 disabled:bg-accent-soft/50 disabled:text-faint',
    },
    /** Liquid Glass for floating toolbars: regular when off, prominent when pressed. */
    glass: {
      off: 'glass-regular rounded-full bg-transparent text-text border-transparent transition-[transform,background-color] duration-fast ease-spring-bouncy hover:bg-text/5 active:bg-text/8 motion-safe:active:scale-[1.08] disabled:text-muted',
      on: 'glass-prominent rounded-full bg-transparent text-on-accent border-transparent transition-[transform,background-color] duration-fast ease-spring-bouncy hover:bg-text/5 active:bg-text/8 motion-safe:active:scale-[1.08] disabled:opacity-60',
    },
    attachedGlass: {
      off: 'bg-transparent text-text hover:bg-text/5 active:bg-text/8 disabled:text-muted',
      on: 'bg-accent text-on-accent hover:bg-accent/90 active:bg-accent/85 disabled:opacity-60',
      /** On an accent slab the pair swaps: an accent fill would not show. */
      prominent: {
        off: 'bg-transparent text-on-accent hover:bg-text/5 active:bg-text/8 disabled:opacity-60',
        on: 'bg-on-accent text-accent disabled:opacity-60',
      },
      horizontal: 'first:rounded-s-full last:rounded-e-full border-0 border-s border-line first:border-s-0 ms-0',
      vertical: 'border-0 border-t border-line first:border-t-0 mt-0',
    },
    size: {
      sm: 'min-h-control-sm px-3',
      md: 'min-h-control-md px-4',
      lg: 'min-h-control-lg px-5',
    } satisfies Record<ToggleButtonSize, string>,
    /** Icon-only: a square the height of its size, grown with the glyph. */
    square: {
      sm: 'size-control-sm px-0',
      md: 'size-control-md px-0',
      lg: 'size-control-lg px-0',
    } satisfies Record<ToggleButtonSize, string>,
  },
  glyph: {
    size: { sm: 'size-4 shrink-0', md: 'size-4.5 shrink-0', lg: 'size-5 shrink-0' } satisfies Record<ToggleButtonSize, string>,
  },
  label: {
    base: 'font-medium text-start',
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<ToggleButtonSize, string>,
  },
} as const;
