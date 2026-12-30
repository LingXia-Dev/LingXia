import { ClusterContext } from '../internal/cluster';
import { cx, useId, useRef, type Child, type Editor, type ElementHandle } from '@lingxia/view';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { wired } from '../internal/trigger';
import { popoverRecipe as r } from './Popover.recipe';
import { dataOf } from '../internal/data';

/** `end` and `start` open beside the trigger, where there is room at its side: a toolbar down an edge, a row in a sidebar. */
export type PopoverPlacement = 'bottom' | 'top' | 'end' | 'start';
export type PopoverAlignment = 'start' | 'center' | 'end';

/** Opened by its own trigger, or placed against an element by id and opened by the caller. */
export type PopoverAnchoring =
  | {
      /** The trigger: a Button, an IconButton or any element, which is then wrapped in a plain button. With `openOn="interest"`, often words: the name of what the panel previews. */
      children: Child;
      anchor?: never;
      /** Controls whether it is open; unset, the trigger owns it. */
      open?: boolean;
      /** Runs when the panel opens or closes: a press, a tap outside, Escape, or interest coming and going. */
      onOpenChange?: (open: boolean) => void;
    }
  | {
      children?: never;
      /** The id of an element elsewhere on the page to open against, in place of a trigger: a chart mark, a row's badge. */
      anchor: string;
      /** Whether it is open: with `anchor` there is no trigger, so the caller opens it. */
      open: boolean;
      /** Runs when a tap outside, Escape or back closes it; set `open` from it, or the panel cannot be closed. */
      onOpenChange: (open: boolean) => void;
    };

/** Opened by a press: a panel people work in. */
export type PopoverOnPress = PopoverAnchoring & {
  /** What opens it: `press`, a panel people work in; `interest`, a preview shown while a pointer rests on the trigger or focus is on it, and on a tap where there is no pointer. It goes away by itself, so it holds nothing to reach. @default 'press' */
  openOn?: 'press';
  /** A close button at the top end, beside the title: for a panel people work in, where a tap outside is not an obvious way out. @default false */
  hasCloseButton?: boolean;
  /**
   * Where focus lands on opening, when the control the panel is for is not its first: a `useElement()`
   * handle on a slider under a heading's button. Without it the first control takes focus. `false` leaves focus
   * where it was, for a panel that follows typing or a pointer elsewhere, such as suggestions under a field;
   * Tab then reaches the panel after the page's own controls. A modal panel always takes focus.
   */
  initialFocus?: ElementHandle | Editor | false;
  /** Keeps focus and assistive tech inside the panel until it closes, for a short task that must be finished or left: a form to fill in. A tap outside still closes it. @default false */
  modal?: boolean;
  disabled?: never;
  openDelayMs?: never;
  closeDelayMs?: never;
};

/** Shown on interest: a preview of what the trigger names, with nothing to reach in it. */
export type PopoverOnInterest = {
  openOn: 'interest';
  children: Child;
  anchor?: never;
  /** Controls whether it is open; unset, interest opens and closes it. */
  open?: boolean;
  /** Runs when the panel opens or closes: a press, a tap outside, Escape, or interest coming and going. */
  onOpenChange?: (open: boolean) => void;
  hasCloseButton?: never;
  initialFocus?: never;
  modal?: never;
  /** With `openOn="interest"`, leaves the trigger as it is, with no panel. @default false */
  disabled?: boolean;
  /** Milliseconds interest must rest before the hint opens; 500 unless set. */
  openDelayMs?: number;
  /** Milliseconds after interest leaves before the hint closes; 250 unless set. The pointer may cross into the hint within `closeDelayMs`. */
  closeDelayMs?: number;
};

/** A panel with a heading is named by it; one without names itself with `label`. */
export type PopoverNaming =
  | {
      /** A heading at the top of the panel, and its accessible name. */
      title: string;
      /** The panel's accessible name, where the heading alone does not say it. Defaults to `title`. */
      label?: string;
    }
  | {
      title?: string;
      label: string;
    };

export type PopoverProps = (PopoverOnPress | PopoverOnInterest) & PopoverNaming & {
  /** The panel's content: a few lines, a short form, a handful of controls. */
  content: Child;
  /** Which side of the trigger the panel opens on. Beside the trigger it flips to the other side for room, and falls back to below or above. @default 'bottom' */
  placement?: PopoverPlacement;
  /** Which edge of the trigger the panel lines up with: for `end` and `start`, `start` is the top of the trigger and `end` its bottom. @default 'start' */
  alignment?: PopoverAlignment;
  /** Draws the floating panel in Liquid Glass. @default false */
  glass?: boolean;
  /** Classes for the panel. */
  panelClassName?: string;
  /** On the trigger (the wrapper, or a Button or Link child without a test id of its own), and on the panel as `<testid>-panel`. */
  'data-testid'?: string;
};

// Logical areas, so start and end mirror in right-to-left.
const areas = {
  bottom: { start: 'bottom span-inline-end', center: 'bottom', end: 'bottom span-inline-start' },
  top: { start: 'top span-inline-end', center: 'top', end: 'top span-inline-start' },
  end: { start: 'inline-end span-block-end', center: 'inline-end', end: 'inline-end span-block-start' },
  start: { start: 'inline-start span-block-end', center: 'inline-start', end: 'inline-start span-block-start' },
} as const satisfies Record<PopoverPlacement, Record<PopoverAlignment, string>>;

/**
 * A panel of content that opens beside its trigger. Opened by a press, a tap outside, Escape or back
 * closes it and focus goes back to the trigger; shown on interest, it goes away by itself.
 */
export function Popover({
  children,
  content,
  label,
  title,
  placement = 'bottom',
  alignment = 'start',
  openOn = 'press',
  glass = false,
  anchor,
  open,
  onOpenChange,
  hasCloseButton = false,
  modal = false,
  initialFocus,
  disabled = false,
  openDelayMs,
  closeDelayMs,
  panelClassName,
  'data-testid': testId, ...attributes
}: PopoverProps) {
  const id = useId();
  const onInterest = openOn === 'interest';
  // Whether this opening has placed the focus: later changes of the panel's size leave it alone.
  const isPlaced = useRef(false);
  if (open === false) isPlaced.current = false;
  const placeFocus = () => {
    if (!initialFocus || isPlaced.current) return;
    isPlaced.current = true;
    initialFocus.focus();
  };
  if (disabled) return <>{children}</>;
  return (
    <>
      {anchor === undefined
        && wired({ wiring: onInterest ? { interestFor: id, popoverTarget: id } : { popoverTarget: id }, className: onInterest ? r.trigger.hint : undefined, 'data-testid': testId, ...dataOf(attributes), children })}
      <ClusterContext.Provider value={null}>
        <popover
          id={id}
          mode={onInterest ? 'hint' : undefined}
          openDelayMs={openDelayMs}
          closeDelayMs={closeDelayMs}
          role="dialog"
          aria-label={label ?? title}
          aria-modal={modal || undefined}
          autoFocus={initialFocus !== false || modal ? undefined : false}
          open={open}
          onOpenChange={next => { if (next) { isPlaced.current = false; placeFocus(); } onOpenChange?.(next); }}
          // Opened by the app, it has no handler to place the focus in before it is on the page.
          onLayout={open && initialFocus ? placeFocus : undefined}
          anchor={anchor}
          data-testid={testId && `${testId}-panel`}
          // With no trigger the panel is all there is to mark.
          {...(anchor === undefined ? {} : dataOf(attributes))}
          style={{ positionArea: areas[placement][alignment] }}
          className={cx(r.panel.base, glass && r.panel.glass, r.panel.openOn[openOn], r.panel.offset[placement], !onInterest && r.panel.motion[placement], panelClassName)}
        >
          {hasCloseButton ? (
            <view className={r.header.base}>
              {title !== undefined ? <text role="heading" aria-level={2} className={cx(r.title.base, r.title.beside)}>{title}</text> : <view className={r.title.beside} />}
              {/* It toggles the panel as its trigger does, so it closes a panel the trigger or the app opened. */}
              {wired({ wiring: { popoverTarget: id }, 'data-testid': testId && `${testId}-close`,
                children: <IconButton label={liuliText('@liuli.close')} icon="close" size="sm" variant="ghost" className={r.close.base} /> })}
            </view>
          ) : title !== undefined && <text role="heading" aria-level={2} className={r.title.base}>{title}</text>}
          {content}
        </popover>
      </ClusterContext.Provider>
    </>
  );
}
