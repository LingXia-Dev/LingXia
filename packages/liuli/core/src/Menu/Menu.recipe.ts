import type { ButtonSize } from '../Button/Button';
import type { MenuItemVariant, MenuPlacement } from './Menu';

export const menuParts = {
  target: 'view',
  menu: 'view',
  title: 'text',
  items: 'view',
  header: 'view',
  footer: 'view',
  item: 'button',
  itemIcon: 'vector',
  itemText: 'view',
  itemLabel: 'text',
  itemDescription: 'text',
  itemEnd: 'view',
  itemCheck: 'vector',
  itemDash: 'vector',
  submenuChevron: 'vector',
  back: 'button',
  radioGroup: 'view',
  group: 'view',
  groupLabel: 'text',
  divider: 'view',
} as const;

/**
 * The menu and its rows; the trigger is the author's own Button. Asked for on a thing, the menu opens at the
 * point from a mouse or the keyboard, and from a finger docks to the bottom edge like a sheet, so it always
 * fits and sits under the thumb.
 */
export const menuRecipe = {
  /** The wrapper around what a context menu is for. */
  target: {
    base: '',
  },
  menu: {
    base: 'transition duration-fast ease-standard starting:opacity-0 exit:opacity-0',
    /** As wide as its widest item, at least 192 pt, up to 90 % of the screen; past that an item wraps and the menu grows taller. */
    panel: 'min-w-48 max-w-[90vw] p-1 gap-0.5 rounded-container border border-line bg-surface-overlay shadow-raised',
    /** Liquid Glass floating menu surface. */
    glass: 'glass-regular bg-transparent border-transparent shadow-none',
    /** On a phone the glass menu is as round as a sheet; its rows stay concentric. */
    round: 'rounded-[calc(var(--radius-3xl)*1.4)] p-2',
    reveal: 'motion-safe:starting:scale-[0.35] motion-safe:exit:scale-[0.55] transition duration-base ease-standard',
    /** The gap between the trigger and the menu, on the side the menu opens to. */
    offset: { bottom: 'mt-1 motion-safe:starting:-translate-y-1', top: 'mb-1 motion-safe:starting:translate-y-1' } satisfies Record<MenuPlacement, string>,
    /** A submenu overlaps its parent by the parent's padding, so the two read as one piece. */
    side: '-ms-1 motion-safe:starting:-translate-x-1 rtl:motion-safe:starting:translate-x-1',
    /** Where a submenu takes the panel, the panel changes height around it. */
    drill: 'overflow-hidden transition-[height,opacity,transform]',
    /** At a point: placed in its layer, never `fixed`, since a fixed box in a top layer stops at the bottom safe area. */
    point: 'absolute',
    /** It slides 4 px out from the point, downward or, in the lower part of the page, upward. */
    from: { below: 'motion-safe:starting:-translate-y-1', above: 'motion-safe:starting:translate-y-1' },
    /**
     * Docked, the menu is an edge sheet: full width, square at the foot, over a scrim that takes the
     * tap that closes it. It runs to the edge; the layer pads it by the home indicator's inset.
     */
    docked: 'mt-auto mb-0 mx-0 w-full max-h-[90vh] px-2 pt-2 pb-2 gap-1 rounded-t-dialog rounded-b-none border border-b-0 border-line bg-surface-overlay shadow-modal backdrop:bg-scrim motion-safe:starting:translate-y-4 motion-safe:exit:translate-y-4',
    /** Docked and of glass: the same sheet clear of every edge. */
    inset: 'mt-auto mb-2 mx-auto max-h-[90vh] px-2 pt-2 pb-2 gap-1 rounded-[calc(var(--radius-3xl)*1.4)] backdrop:bg-scrim motion-safe:starting:translate-y-4 motion-safe:exit:translate-y-4',
  },
  /** Docked, the menu says what it is for; at a point the thing under the pointer says it. */
  title: {
    base: 'px-3 pt-1.5 pb-1 text-footnote font-medium text-muted',
  },
  /** The items, at the menu's own rhythm. */
  items: {
    base: 'gap-0.5',
    /** At a point or docked: the rows scroll when there are more than the page has room for. */
    scroller: 'shrink min-h-0 overscroll-contain',
  },
  /** Above the rows, apart from them by a hairline. */
  header: {
    base: '-mx-1 -mt-1 mb-0.5 p-1.5 border-b border-line',
  },
  footer: {
    base: '-mx-1 -mb-1 mt-0.5 p-1.5 border-t border-line',
  },
  item: {
    /** Concentric with the menu: its radius less the menu's padding. */
    base: 'flex-row items-center gap-3 px-3 py-2 rounded-control text-start text-text hover:bg-text/5 active:bg-text/8 focus-visible:bg-text/8 disabled:opacity-40',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<ButtonSize, string>,
    /** In a panel as round as a sheet. */
    round: 'rounded-[calc(var(--radius-3xl)*1.1)]',
  },
  itemIcon: {
    base: 'size-4 shrink-0',
    variant: { default: 'text-muted', destructive: 'text-danger' } satisfies Record<MenuItemVariant, string>,
  },
  /** Its natural width counts toward the menu's, so a label sets the menu's width before it wraps. */
  itemText: {
    base: 'grow shrink min-w-0 gap-0.5',
  },
  itemLabel: {
    base: 'text-body break-words',
    /** A destructive item is red in word and icon, as menus are on every platform. */
    variant: { default: '', destructive: 'text-danger' } satisfies Record<MenuItemVariant, string>,
  },
  itemDescription: {
    base: 'text-footnote text-muted break-words',
  },
  /** After the text, at the trailing edge, so it mirrors in RTL; muted, as a shortcut is in a platform menu. */
  itemEnd: {
    base: 'shrink-0 flex-row items-center gap-1 text-footnote text-muted',
  },
  /** The check at the end of a checked checkbox or radio row. */
  itemCheck: {
    base: 'size-4 shrink-0 text-accent',
  },
  /** Partly on: a dash where the check goes, a glyph like it, since glass keeps ink readable but not a fill. */
  itemDash: {
    base: 'size-4 shrink-0 text-accent',
  },
  /** Spaced as the menu spaces its items. */
  radioGroup: {
    base: 'gap-0.5',
  },
  group: {
    base: 'gap-0.5',
  },
  /** A quiet heading at the items' inset. */
  groupLabel: {
    base: 'px-3 pt-1.5 pb-1 text-caption font-medium text-muted',
  },
  /** Points to where the submenu opens; mirrored for right-to-left text by the icon itself. */
  submenuChevron: {
    base: 'size-4 shrink-0 text-muted',
  },
  /** The first row of a submenu that has taken the panel: it names the submenu and goes back. */
  back: {
    base: 'gap-2',
    /** Sized by its words and wrapping, never cut: it names where the row goes. */
    label: 'grow shrink min-w-0 text-body font-medium break-words',
  },
  divider: {
    base: 'h-px -mx-1 my-1 bg-line',
  },
} as const;
