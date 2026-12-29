import type { Child, LinkTarget } from '@lingxia/view';
import type { ButtonSize } from '../Button/Button';
import type { IconRef } from '../Icon/Icon';
import { dataOf } from '../internal/data';
import { AnchoredMenu, PointMenu, checkEntries } from '../internal/menu';

export type MenuItemVariant = 'default' | 'destructive';
export type MenuPlacement = 'bottom' | 'top';
export type MenuAlignment = 'start' | 'center' | 'end';

/** One action, or a submenu when it has `items`. */
export interface MenuItemData {
  /** The row's own name: keys it, so it keeps its focus when the list reorders or grows; unique within its list. @default its place in the list */
  id?: string;
  /** The row's text and its accessible name. */
  label: string;
  /** A second line, read as the row's description. Not on a submenu. */
  description?: string;
  /** An icon by name from the set, or a definition, before the label; hidden from assistive tech. */
  icon?: IconRef;
  /** Runs on choice; the menu then closes, unless `keepOpen` is on for the row or, left unset there, for the menu. Leave it out on a submenu. */
  onClick?: () => void;
  /** Leaves the menu open after `onClick`, for a row pressed again and again: "Zoom in". `false` closes it though the menu's `keepOpen` is on. Not with `to` or `items`. @default the menu's `keepOpen` */
  keepOpen?: boolean;
  /** Goes to a page instead of running `onClick`: `{ page, params }`, `{ tab }`, `{ back: 1 }`. Read as a menu item that is a link. Not on a submenu. */
  to?: LinkTarget;
  /** At the row's trailing edge, muted: a shortcut as a `Kbd`, or a count. Not read; name a shortcut in `description` if it matters. Not on a submenu. */
  endContent?: Child;
  /** Makes the row a submenu of these rows, which may hold submenus of their own. */
  items?: readonly MenuEntry[];
  /** @default false */
  disabled?: boolean;
  /** `destructive` draws the label and the icon in the danger role. Not on a submenu. @default 'default' */
  variant?: MenuItemVariant;
  'data-testid'?: string;
}

/** A row that turns one option on or off, checked at its end. Choosing it keeps the menu open, unless `keepOpen` is false. */
export interface MenuCheckboxData {
  type: 'checkbox';
  /** Keys the row, as an action's `id` does. */
  id?: string;
  /** The row's text and its accessible name. */
  label: string;
  /** A second line, read as the row's description. */
  description?: string;
  /** An icon by name from the set, or a definition, before the label; hidden from assistive tech. */
  icon?: IconRef;
  value: boolean;
  /** Stands for a set that is partly on, such as "All labels": draws a dash and is read as mixed. A press asks for all. @default false */
  indeterminate?: boolean;
  /** Runs with the new state. */
  onChange: (value: boolean) => void;
  /** Leaves the menu open after a choice, so the change can be seen; `false` closes it, for a one-off choice. Unlike an action row's, on unless turned off. @default true */
  keepOpen?: boolean;
  /** @default false */
  disabled?: boolean;
  'data-testid'?: string;
}

/** One choice of a radio set. */
export interface MenuRadioOption {
  /** What `onChange` carries. */
  value: string;
  /** The row's text and its accessible name. */
  label: string;
  /** A second line, read as the row's description. */
  description?: string;
  /** @default false */
  disabled?: boolean;
  'data-testid'?: string;
}

/** Rows of which one is checked, at its end. Choosing one keeps the menu open, unless `keepOpen` is false. */
export interface MenuRadioData {
  type: 'radio';
  /** Names the choices for assistive tech when the menu's label does not, as in a menu with other rows. */
  label?: string;
  /** The checked option's value; `null` while none is. */
  value: string | null;
  /** Runs with the value of the option chosen. */
  onChange: (value: string) => void;
  /** Leaves the menu open after a choice, so the change can be seen; `false` closes it, as for a sort order. Unlike an action row's, on unless turned off. @default true */
  keepOpen?: boolean;
  options: readonly MenuRadioOption[];
}

/** Rows under a heading, read as the group's name: "Sort by". Put a divider between groups. */
export interface MenuGroupData {
  type: 'group';
  label: string;
  items: readonly MenuEntry[];
}

/** A row of a menu: an action or a submenu, a checkbox, a radio set, rows under a heading, or a divider. */
export type MenuEntry = MenuItemData | MenuCheckboxData | MenuRadioData | MenuGroupData | { type: 'divider' };

interface MenuOwnProps {
  /** The menu's accessible name; docked from a finger, its title too. */
  label: string;
  /** The rows, in order. In a context menu the same actions must be reachable another way. */
  items: readonly MenuEntry[];
  /** Runs when the menu opens and when it closes, however it closes. */
  onOpenChange?: (open: boolean) => void;
  /** Above the rows and not one of them: a search field, a title. Arrow keys do not reach it. */
  header?: Child;
  /** Under the rows and not one of them: a note, a button that manages the list. */
  footer?: Child;
  /** Leaves the menu open after an action row runs, for a panel of repeated actions; a row's own `keepOpen` wins. Checkable rows keep it open unless their own `keepOpen` is false, and a row that goes to a page always closes it. @default false */
  keepOpen?: boolean;
  /** Draws the panel in glass; `false` makes it solid. Unlike other components', on when left out, unless there is a `header` or `footer`, whose own content glass may not keep readable; set it there when that content is in `text` alone. */
  glass?: boolean;
  /** Classes for the menu panel. */
  panelClassName?: string;
  /** On the trigger (the wrapper, or a Button or Link child without a test id of its own) or the target's wrapper. The menu gets `<testid>-panel`. */
  'data-testid'?: string;
}

export type MenuProps = MenuOwnProps & (
  | {
      /**
       * What opens the menu. `press`: `children` is its trigger. `context`: `children` is what the menu is for, a row, a
       * card or a picture, and a long press, a secondary click or the Menu key on it opens the menu there. @default 'press'
       */
      openOn?: 'press';
      /** The trigger: a Button or an IconButton, or any element, which is then wrapped in a plain button. In a context menu, the thing it is for. */
      children: Child;
      /** The rows' height; match the trigger's size. A context menu sizes its rows for the pointer that asked instead. @default 'md' */
      size?: ButtonSize;
      /** Controls whether the menu is open; unset, the trigger owns it. Opened from code it still sits at its trigger. Not in a context menu. */
      open?: boolean;
      /** Which side of the trigger the menu opens on. Not in a context menu. @default 'bottom' */
      placement?: MenuPlacement;
      /** Which edge of the trigger the menu lines up with. Not in a context menu. @default 'start' */
      alignment?: MenuAlignment;
      disabled?: never;
      className?: never;
    }
  | {
      openOn: 'context';
      children: Child;
      /** Stops the target asking for the menu. Only with `openOn="context"`; a trigger has its own. @default false */
      disabled?: boolean;
      /** Classes for the wrapper around the target. Only with `openOn="context"`. */
      className?: string;
      size?: never;
      open?: never;
      placement?: never;
      alignment?: never;
    }
);

/**
 * A menu of actions: opened from its trigger, or asked for on a thing with a long press, a secondary click or the
 * Menu key. It has the View's menu keyboard: arrows, Home, End and type-ahead, opened from the keyboard on its first row.
 */
export function Menu(props: MenuProps) {
  const {
    openOn = 'press', children, items, label, onOpenChange, header: ownHeader, footer: ownFooter, keepOpen = false, glass: asked, panelClassName,
    size = 'md', open, placement = 'bottom', alignment = 'start', disabled = false, className, 'data-testid': testId, ...attributes
  } = props as MenuOwnProps & { openOn?: 'press' | 'context'; children: Child; size?: ButtonSize; open?: boolean; placement?: MenuPlacement; alignment?: MenuAlignment; disabled?: boolean; className?: string };
  checkEntries('Menu', items);
  // `cond && <Search />` that comes out false is no header.
  const drawn = (part: Child) => part === null || typeof part === 'boolean' ? undefined : part;
  const header = drawn(ownHeader), footer = drawn(ownFooter);
  // By what the panel holds, never by a row: the ink guard keeps every row's own colors readable, but not custom content's.
  const glass = asked ?? (header === undefined && footer === undefined);
  const panel = { label, entries: items, onOpenChange, header, footer, keepOpen, glass, panelClassName, testId, data: dataOf(attributes) };
  return openOn === 'context'
    ? <PointMenu {...panel} target={children} disabled={disabled} className={className} />
    : <AnchoredMenu {...panel} trigger={children} size={size} open={open} placement={placement} alignment={alignment} />;
}
