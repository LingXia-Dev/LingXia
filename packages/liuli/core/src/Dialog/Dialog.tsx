import { cx, SizeClassScope, useContext, useEnv, useId, useLocal, type Child } from '@lingxia/view';
import { Button } from '../Button/Button';
import { runAction } from '../internal/action';
import { reportFailure } from '../internal/report';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { warnOnce } from '../internal/warn';
import { ClusterContext } from '../internal/cluster';
import { dialogRecipe as r } from './Dialog.recipe';
import { dataOf } from '../internal/data';
import { isTightTitle, titleRecipe } from '../internal/title';
import { Footer, useBodyEdges, useOpenings } from '../internal/footer';
import { AlertHostContext, type AlertDialogHost } from './alertHost';
import { useFloatingSheet } from '../internal/floatingSheet';

export type { AlertDialogHost, ConfirmOptions } from './alertHost';

export type DialogPlacement = 'center' | 'start' | 'end' | 'bottom';
export type DialogSize = 'sm' | 'md' | 'lg' | 'full';
export type DialogClosedBy = 'any' | 'closerequest' | 'none';
/**
 * `fit` is as tall as its content; `expandable` opens halfway and drags up to nearly full height;
 * a list of shares of the screen's height, such as `[0.3, 0.6, 0.9]`, gives the heights it rests at.
 */
export type DialogDetents = 'fit' | 'expandable' | readonly number[];

interface DialogOwnProps {
  /** Whether it is shown. A closed dialog renders nothing, so local state inside starts over. */
  open: boolean;
  /** Called with `false` on a close request: Escape, back, the backdrop or a drag off screen per `closedBy`, the close button. */
  onOpenChange: (open: boolean) => void;
  /** The title, and the dialog's accessible name. */
  label: string;
  /** Keeps `label` as the name without drawing it as a title. @default false */
  labelHidden?: boolean;
  /** One or two sentences under the title, read as the dialog's description. When the panel reaches its height it scrolls with the body, between the title and the actions. */
  description?: string;
  /** The body; it scrolls when the panel reaches its height, unless `contentScrolls`. */
  children?: Child;
  /**
   * The body is not a scroll: `children`, one element, fills the room between the header and the footer and scrolls
   * itself, such as a `<List>` that pages in with its own `scrollEdgeAction`. The panel stands at its tallest, since
   * the content gives it no height: a centered one at 85% of the screen, a `fit` sheet at 90%. @default false
   */
  contentScrolls?: boolean;
  /** The footer, typically Buttons, the main action last. On a phone they share the row equally; when a label would not fit its share on one line they stack, a row each, the main action on top. */
  actions?: Child;
  /** Beside the title, before the close button: one small control that acts on the whole panel, such as Refresh. */
  headerEnd?: Child;
  /**
   * Shows a close button in the header. @default true, except at the bottom, where Escape, a tap outside,
   * Back or a drag already close it
   */
  hasCloseButton?: boolean;
  /** Names the close button. Defaults to "Close" in the page's language. */
  closeLabel?: string;
  /** Which requests close it, as HTML's `closedby`: `any` adds a backdrop tap (and at the bottom a drag off screen) to `closerequest` (Escape, back); `none` leaves closing to your code, for a step that must finish. @default 'any' */
  closedBy?: DialogClosedBy;
  /** Draws the floating modal or sheet panel in Liquid Glass. A `full` dialog floats over nothing and stays solid. @default false */
  glass?: boolean;
  /** Classes for the panel. */
  className?: string;
  'data-testid'?: string;
}

export type DialogDetent = 'full' | 'half' | number;

export type DialogProps = DialogOwnProps & (
  | {
      /**
       * Where the panel sits. `center` floats over the page, for a decision or a short task. `end` and `start` are
       * the screen's height on a side edge, for details, filters or an app's places beside the page; on a compact
       * window they come up from the bottom instead. `bottom` is in reach of a thumb and follows a drag between
       * its `detents`. @default 'center'
       */
      placement?: 'center';
      /** Maximum width: 360, 480 or 640. `full` covers the screen, for a task with its own scrolling content: an editor, a long form on a phone. @default 'md' */
      size?: DialogSize;
      /**
       * A picture or an illustration above the title, edge to edge under the panel's top corners: for a dialog that
       * introduces something. Give it its own height or aspect ratio. The close button, if any, sits over it.
       */
      media?: Child;
      detents?: never;
      defaultDetent?: never;
    }
  | {
      placement: Extract<DialogPlacement, 'start' | 'end'>;
      /** Maximum width: 320, 420 or 560; never more than most of the screen. @default 'md' */
      size?: Exclude<DialogSize, 'full'>;
      media?: never;
      detents?: never;
      defaultDetent?: never;
    }
  | {
      placement: 'bottom';
      /** The heights the sheet rests at. @default 'fit' */
      detents?: DialogDetents;
      /**
       * Where an `expandable` sheet opens: `full` when its working field sits at its bottom (a composer, a form), which `half`
       * would hide. With a list of detents, one of them; the lowest by default. @default 'half'
       */
      defaultDetent?: DialogDetent;
      /**
       * `false` leaves the page in use around the sheet: no scrim, taps outside reach the page, and Escape and back
       * do not close it. For results over a map, or a player under the page. It still drags between its detents, and
       * off screen per `closedBy`. Unlike Popover's, on unless turned off: a sheet holds the page. @default true
       */
      modal?: boolean;
      size?: never;
      media?: never;
    }
);

type Offset = number | `${number}%`;
interface Shape { stay: readonly Offset[]; leave: readonly Offset[]; open: number; key: string; height?: `${number}vh` }

// Offsets down from where the sheet sits, as a share of its height; the last is off screen.
const points: Record<'fit' | 'expandable', Shape> = {
  fit: { stay: [0], leave: [0, '100%'], open: 0, key: 'fit' },
  expandable: { stay: [0, '45%'], leave: [0, '45%', '100%'], open: 1, key: 'expandable' },
};

/** The sheet is as tall as its highest detent; each lower one is an offset down from there. */
function shapeOf(detents: DialogDetents, initial: 'full' | 'half' | number): Shape {
  if (typeof detents === 'string') {
    const shape = points[detents];
    return detents === 'expandable' && initial === 'full' ? { ...shape, open: 0 } : shape;
  }
  if (detents.length === 0 || detents.some(share => !(share > 0 && share <= 0.9))) {
    throw Error('Dialog: detents are shares of the screen height, each above 0 and at most 0.9: [0.4, 0.9]');
  }
  const heights = [...new Set(detents)].sort((a, b) => b - a);
  const top = heights[0];
  const stay = heights.map((share): Offset => (share === top ? 0 : `${Math.round((1 - share / top) * 1000) / 10}%`));
  const open = typeof initial === 'number' ? heights.indexOf(initial) : heights.length - 1;
  if (open < 0) throw Error(`Dialog: defaultDetent ${initial} is not one of its detents`);
  return { stay, leave: [...stay, '100%'], open, key: heights.join(','), height: `${Math.round(top * 1000) / 10}vh` };
}

/**
 * A modal panel over the page: centered, on a side edge, or on the bottom edge. Focus moves in when it is
 * opened from a keyboard and returns on close; assistive tech reads only the dialog while it is open.
 */
export function Dialog(props: DialogProps) {
  return panel(props, false);
}

// A dialog covers the page, but this body runs under its opener's scope: its form follows the page's size class.
function panel(props: DialogProps, isAlert: boolean) {
  return <SizeClassScope value="page"><Panel props={props} isAlert={isAlert} /></SizeClassScope>;
}

function Panel({ props, isAlert }: { props: DialogProps; isAlert: boolean }) {
  const {
    open, onOpenChange, label, labelHidden = false, description, children, contentScrolls = false, actions, headerEnd,
    closeLabel = liuliText('@liuli.close'), closedBy = isAlert ? 'closerequest' : 'any', glass = false, className, 'data-testid': testId,
    placement: asked = 'center', size, media, detents = 'fit', defaultDetent = 'half', modal = true, hasCloseButton: ownClose, ...attributes
  } = props as DialogOwnProps & { placement?: DialogPlacement; size?: DialogSize; media?: Child; detents?: DialogDetents; defaultDetent?: 'full' | 'half' | number; modal?: boolean };
  const { sizeClass } = useEnv();
  // A side panel on a compact window would leave a strip of page too narrow to use: it comes up from the bottom.
  const placement = (asked === 'start' || asked === 'end') && sizeClass !== 'regular' ? 'bottom' : asked;
  const isSheet = placement === 'bottom';
  // A side panel that comes up from the bottom on a compact window stays modal, as it is on a wide one.
  const isPanel = isSheet && asked === 'bottom' && !modal;
  const panelId = useId();
  // A sheet beside the page closes on no tap outside, Escape or back: its button is the keyboard's way out.
  const hasCloseButton = ownClose ?? (isAlert ? false : asked !== 'bottom' || isPanel);
  if (!hasCloseButton && closedBy !== 'any' && actions === undefined) {
    warnOnce(`Dialog "${label}" has no way out: no close button, no tap outside, no actions. Set hasCloseButton, or closedBy="any", or give it an action that closes it.`);
  }
  // Each opening starts at the opening detent and fresh scroll edges, however the last one ended.
  const opening = useOpenings(open);
  const bodyEdges = useBodyEdges(opening);
  const descriptionId = `${useId()}-description`;
  const shape = shapeOf(detents, defaultDetent);
  // The dialog's bound detent goes back to where it opened when it closes; the panel's is its own.
  const detent = useLocal(shape.open);
  const panelDetent = useLocal({ opening, index: shape.open });
  const close = () => onOpenChange(false);
  // Glass as tall as its content floats clear of the edges, so leaving takes it past the gap too.
  const isInset = isSheet && !isPanel && glass && detents === 'fit' && !contentScrolls;
  const inset = useFloatingSheet(isInset, 20);
  const dragPoints = closedBy === 'none' ? shape.stay : isInset ? [0, '115%'] as const : shape.leave;
  const dragProps: { drag: 'y'; dragSnapPoints: readonly Offset[]; snapBind: typeof detent } | { drag?: undefined } = isSheet
    ? { drag: 'y', dragSnapPoints: dragPoints, snapBind: detent }
    : {};
  // Nothing closes a page's own panel for it, so coming to rest off screen is heard here.
  const panelDrag = {
    drag: 'y', dragSnapPoints: dragPoints, snapIndex: panelDetent.value.opening === opening ? panelDetent.value.index : shape.open,
    onSnapIndexChange: (index: number) => (closedBy !== 'none' && index === dragPoints.length - 1 ? close() : panelDetent.set({ opening, index })),
  } as const;
  const isFull = placement === 'center' && size === 'full';
  const isGlass = glass && !isFull;
  const hasMedia = placement === 'center' && media !== undefined;
  const hasHeader = !labelHidden || headerEnd !== undefined || (hasCloseButton && !hasMedia);
  const isDescribed = description !== undefined;
  // Content that scrolls itself has a place of its own, and an alert's failure stays in sight above its buttons.
  const inBody = children !== undefined && !contentScrolls && !isAlert;
  const closeButton = (className: string) => (
    <button aria-label={closeLabel} onClick={close} data-testid={testId && `${testId}-close`} className={className}>
      <Glyph name="close" className={r.closeIcon.base} />
    </button>
  );
  const panelClass = cx(
    placement === 'center'
      ? cx(r.panel.base, r.panel.center, !isFull && r.panel.floating, r.panel.size[size ?? 'md'], contentScrolls && !isFull && r.panel.tall.center)
      : placement === 'bottom'
        ? cx(r.panel.base, isInset ? r.panel.inset : r.panel.bottom, typeof detents === 'string' && r.panel.detents[detents], contentScrolls && detents === 'fit' && r.panel.tall.sheet)
        : cx(r.panel.base, r.panel.side, r.panel.edge[placement], r.panel.sideSize[size === 'full' || size === undefined ? 'md' : size]),
    isGlass && r.panel.glass, isGlass && placement === 'center' && r.panel.glassFloating,
  );
  const content = (
    <>
      {isSheet && <view aria-hidden className={cx(r.grabber.base, isDescribed && !hasHeader && r.grabber.described)} />}
      {hasMedia && (
        <view className={cx(r.media.base, !isFull && r.media.floating, isGlass && r.media.glass)}>
          <view aria-hidden className={r.media.picture}>{media}</view>
          {hasCloseButton && closeButton(r.mediaClose.base)}
        </view>
      )}
      {hasHeader && (
        <view className={cx(r.header.base, isSheet && r.header.sheet, isSheet && isDescribed && r.header.described, labelHidden && r.header.bare)}>
          {!labelHidden && <text role="heading" aria-level={2} className={cx(r.title.base, isTightTitle(label) && titleRecipe.tight, isSheet && r.title.sheet)}>{label}</text>}
          {headerEnd !== undefined && <view className={cx(r.headerEnd.base, isSheet && r.headerEnd.sheet)}>{headerEnd}</view>}
          {hasCloseButton && !hasMedia && closeButton(cx(r.close.base, isSheet && r.close.sheet))}
        </view>
      )}
      {(isDescribed || inBody) && (
        <scroll className={cx(r.body.base, inBody && (isFull || placement !== 'center') && r.body.fill, isSheet && r.body.sheet, bodyEdges.className)} scrollEdgeAction={bodyEdges.scrollEdgeAction}>
          {isDescribed && <text id={descriptionId} className={cx(r.description.base, r.description.ink[isGlass ? 'glass' : 'solid'], inBody && r.description.above)}>{description}</text>}
          {inBody && <ClusterContext.Provider value={null}><>{children}</></ClusterContext.Provider>}
        </scroll>
      )}
      {contentScrolls && children !== undefined && (
        <view className={cx(r.content.base, isDescribed && r.content.described)}><ClusterContext.Provider value={null}><>{children}</></ClusterContext.Provider></view>
      )}
      {isAlert && children}
      {actions !== undefined && (
        <ClusterContext.Provider value={isGlass ? 'dialog' : null}>
          <Footer className={r.footer.base} rowClassName={r.footer.row} stackedClassName={r.footer.stacked}>{actions}</Footer>
        </ClusterContext.Provider>
      )}
    </>
  );
  const style = inset ?? (isSheet && shape.height !== undefined ? { height: shape.height } : undefined);
  if (isPanel) {
    return (
      <popover
        id={panelId} mode="manual"
        open={open}
        role="dialog"
        aria-label={label}
        aria-describedby={description !== undefined ? descriptionId : undefined}
        {...panelDrag}
        data-testid={testId} {...dataOf(attributes)}
        style={style}
        className={cx(panelClass, className)}
      >
        {content}
      </popover>
    );
  }
  return (
    <dialog
      open={open}
      onOpenChange={close}
      closedBy={closedBy}
      role={isAlert ? 'alertdialog' : undefined}
      aria-label={label}
      aria-describedby={description !== undefined ? descriptionId : undefined}
      {...dragProps}
      data-testid={testId} {...dataOf(attributes)}
      style={style}
      className={cx(panelClass, className)}
    >
      {content}
    </dialog>
  );
}

export type AlertDialogProps = AlertDialogAnswers & {
  /** Whether it is shown. */
  open: boolean;
  /** Called with `false` on cancel, Escape or back, and after `confirmAction` succeeds. */
  onOpenChange: (open: boolean) => void;
  /** The question, as the title and the dialog's accessible name ("Delete this note?"). */
  label: string;
  /** What happens if the person goes on. */
  description?: string;
  /** Names the action by its outcome ("Delete"). */
  confirmLabel: string;
  /** Draws the action in the danger color, for something that cannot be undone. @default false */
  destructive?: boolean;
  /** Names the cancel button. Defaults to "Cancel" in the page's language. */
  cancelLabel?: string;
  /** Shown in the dialog when `confirmAction` fails; the person can try again or cancel. Defaults to "That didn't work. Try again." in the page's language. */
  failedMessage?: string;
  'data-testid'?: string;
};

/** One button that acknowledges, with an action to run or none; or the common case, Cancel and an action. */
export type AlertDialogAnswers =
  | {
      /** Without Cancel the alert is acknowledged with its one button; Escape and back still close it. */
      hasCancel: false;
      /** Runs as the button is pressed, as with Cancel; without it the button only closes the alert. */
      confirmAction?: () => void | Promise<unknown>;
    }
  | {
      /** Offers Cancel beside the action. @default true */
      hasCancel?: true;
      /** Runs the action. A returned promise keeps the dialog open with the button loading until it settles; it closes on success and shows `failedMessage` on failure. */
      confirmAction: () => void | Promise<unknown>;
    };

// Answers that say yes without saying to what.
const vague = new Set(['ok', 'okay', 'yes', 'confirm', 'sure', '确定', '确认', '好', '好的', '是', '是的', 'はい']);

/**
 * A confirmation with two answers. Cancel comes first and takes focus from a keyboard; Escape and
 * back cancel, a backdrop tap does nothing. While the action runs, nothing closes it.
 */
export function AlertDialog({
  open,
  onOpenChange,
  label,
  description,
  confirmLabel,
  confirmAction,
  destructive = false,
  cancelLabel = liuliText('@liuli.cancel'),
  hasCancel = true,
  failedMessage = liuliText('@liuli.actionFailed'),
  'data-testid': testId,
  ...attributes
}: AlertDialogProps) {
  if (open && hasCancel) {
    if (vague.has(confirmLabel.trim().toLowerCase().replace(/[.!。！]$/, ''))) warnOnce(`AlertDialog "${label}": confirmLabel "${confirmLabel}" names no outcome; name the action, as in "Delete" or "Send".`);
    if (confirmLabel.trim() === cancelLabel.trim()) warnOnce(`AlertDialog "${label}": confirm and cancel both read "${confirmLabel}".`);
    if (destructive && !description) warnOnce(`AlertDialog "${label}" is destructive with no description; say what cannot be undone.`);
  }
  const pending = useLocal(false);
  const failed = useLocal(false);
  const change = (next: boolean) => {
    if (pending.value) return;
    if (!next) failed.set(false);
    onOpenChange(next);
  };
  const confirm = async () => {
    if (pending.value) return;
    failed.set(false);
    const result = confirmAction && runAction(confirmAction);
    if (!result) return onOpenChange(false);
    pending.set(true);
    try {
      await result;
      pending.set(false);
      onOpenChange(false);
    } catch (error) {
      reportFailure('AlertDialog', label, error);
      failed.set(true);
      pending.set(false);
    }
  };
  return panel({
    open,
    onOpenChange: change,
    label,
    description,
    closedBy: pending.value ? 'none' : 'closerequest',
    size: 'sm',
    glass: true,
    'data-testid': testId,
    ...attributes,
    actions: (
      <>
        {hasCancel && <Button label={cancelLabel} variant="tonal" size="lg" disabled={pending.value} onClick={() => change(false)} data-testid={testId && `${testId}-cancel`} />}
        <Button label={confirmLabel} variant={destructive ? 'tonal' : 'primary'} size="lg" className={destructive ? r.destructive.base : undefined} loading={pending.value} onClick={confirm} data-testid={testId && `${testId}-confirm`} />
      </>
    ),
    children: failed.value ? (
      <view role="alert" className={r.failure.base} data-testid={testId && `${testId}-failure`}>
        <Glyph name="error" className={r.failureIcon.base} />
        <text className={r.failureText.base}>{failedMessage}</text>
      </view>
    ) : undefined,
  }, true);
}

/** A one-line confirmation from a handler: `if (await alert.confirm({ … })) …`. Shown by the nearest ToastRegion. */
export function useAlertDialog(): AlertDialogHost {
  return useContext(AlertHostContext);
}
