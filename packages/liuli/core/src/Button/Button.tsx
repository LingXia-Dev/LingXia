import { cx, useContext, useId, useLocal, type Child, type Color, type ElementHandle, type LinkTarget, type ClickEvent, type JSX } from '@lingxia/view';
import { ButtonGroupContext } from '../internal/buttonGroup';
import type { Press } from '../internal/press';
import type { GlassButtonProps } from '../internal/glassButton';
import type { IconRef } from '../Icon/Icon';
import { Glyph, glyphGrowth, useTextGrowth } from '../internal/Glyph';
import { ActionEdge } from '../internal/actionEdge';
import { SpinnerMark } from '../internal/spinner';
import { ActionRow } from '../internal/menu';
import { runAction } from '../internal/action';
import { reportFailure } from '../internal/report';
import { registerPressable, identityOf, useTrigger } from '../internal/trigger';
import { useInCluster, useInGlassBar } from '../internal/cluster';
import { warnOnce } from '../internal/warn';
import { dataOf } from '../internal/data';
import { buttonRecipe as r } from './Button.recipe';
import { HoverHint } from '../internal/HoverHint';
import { SharedRowContext, useSeat } from '../internal/footer';

// On a solid fill the spinner's ring is the fill's own on-color, faint.
const spinnerRing: Partial<Record<ButtonVariant, Color>> = { primary: 'on-accent-solid/30', destructive: 'on-danger-solid/30', 'glass-prominent': 'on-accent/30' };

export type ButtonVariant = 'primary' | 'secondary' | 'tonal' | 'ghost' | 'link' | 'destructive' | 'glass' | 'glass-prominent';
export type ButtonSize = 'sm' | 'md' | 'lg';
export type ButtonWidth = 'content' | 'fill';
export type ButtonEdge = 'start' | 'end';

export interface ButtonOwnProps {
  /** The visible text and the accessible name. Name the outcome: "Save changes", not "OK". */
  label: string;
  /**
   * In a ButtonGroup the group's variant, unless set here. `primary` for the one main action in view, `tonal` for a secondary action inside a card or row, filled without an edge, `destructive` for an action that loses data, `link`
   * for a quiet way out beside a form's main action ("Forgot password?").
   * `glass` for a control floating over content, `glass-prominent` for the one primary action there.
   * In a glass TopBar it is `ghost` unless set.
   * @default 'secondary'
   */
  variant?: ButtonVariant;
  /** In a ButtonGroup the group's size, unless set here. @default 'md' */
  size?: ButtonSize;
  /** An icon before the label, by name or as a definition; hidden from assistive tech, since the label names the button. */
  startIcon?: IconRef;
  /** An icon after the label: a chevron for a button that opens something, an arrow for one that goes on. */
  endIcon?: IconRef;
  /** Drawn after the label: a count, a shortcut hint. Hidden from assistive tech. */
  endContent?: Child;
  /** `content` keeps its own width in a column; `fill` stretches across. Unset follows the parent. */
  width?: ButtonWidth;
  /** For a ghost or link button at the edge of a row: its padding hangs past that side, so the label or the icon's drawing lines up with the content edge, as the text above and below does. */
  edge?: ButtonEdge;
  /** A press leaves the focused editor editing, its caret, selection and keyboard kept: for a format bar. @default false */
  keepFocus?: boolean;
  /** A `useElement()` handle attached to the button: to bring focus back to it after an action. */
  ref?: ElementHandle;
  /** @default false */
  disabled?: boolean;
  /** Why it is disabled. With it, a disabled button keeps its Tab stop, is described by the reason, and shows it as a hint under a resting pointer or a long press. */
  disabledMessage?: string;
  /** Shows a spinner and ignores presses; the button stays focusable and reports busy. @default false */
  loading?: boolean;
  /** Merged last, so its classes win over the Button's own. */
  className?: string;
  /** The element's id, for another element that names this button: `aria-actions`, `aria-controls`. */
  id?: string;
  'data-testid'?: string;
}

/** What a press on a Button or IconButton does. */
export interface ButtonActions {
  /** Runs on press, before `clickAction`; `event.timeStamp` is when the press arrived. */
  onClick?: (event: ClickEvent) => void;
  /** An action, such as a Logic action. A returned promise shows the button loading until it settles; a rejection is logged with the label. */
  clickAction?: () => void | Promise<unknown>;
  /** Whether what the button shows and hides in place is open: read as expanded or collapsed, never drawn. Unset, the button is read as opening nothing. Not for the trigger of a Menu or a Popover, which reports it by itself. */
  expanded?: boolean;
}

export type ButtonProps = ButtonOwnProps & GlassButtonProps & Press<ButtonActions>;

/** What `buttonClasses` matches. */
export interface ButtonClassesOptions {
  /** @default 'secondary' */
  variant?: ButtonVariant;
  /** @default 'md' */
  size?: ButtonSize;
  width?: ButtonWidth;
}

/**
 * Classes that make a raw `<button>` (a `popoverTarget` invoker, say) look like a Button. The options
 * are the contract; the returned string is not, so pass it on whole and never parse it.
 */
export function buttonClasses({ variant = 'secondary', size = 'md', width }: ButtonClassesOptions = {}): string {
  return cx(r.root.base, r.root.justify.center, r.root.fit, r.root.variant[variant], r.root.disabled[variant], r.root.size[size], width && r.root.width[width], r.label.weight[variant], r.label.size[size]);
}

/** The glyph's side in px at the default text size; it grows with the text, up to half again. */
const glyphSides = { sm: 16, md: 18, lg: 20 } satisfies Record<ButtonSize, number>;
/** An icon-only button's square in px, as `size-control-*`. */
const squareSides = { sm: 32, md: 40, lg: 48 } satisfies Record<ButtonSize, number>;

/** Runs an action when pressed. */
export function Button({
  label,
  keepFocus,
  ref,
  variant: ownVariant,
  glassId,
  glassTint,
  size: ownSize,
  startIcon,
  endIcon,
  endContent,
  width,
  edge: ownEdge,
  disabled: ownDisabled = false,
  disabledMessage,
  loading = false,
  onClick,
  clickAction,
  expanded,
  to,
  className,
  id,
  'data-testid': testId, ...attributes
}: ButtonProps) {
  const group = useContext(ButtonGroupContext);
  // IconButton's own: the icon alone in a square, the label read, not drawn.
  const isIconOnly = (attributes as { lxIconOnly?: boolean }).lxIconOnly === true;
  // Composer can cancel the work its spinner shows.
  const pressWhileLoading = (attributes as { lxPressWhileLoading?: boolean }).lxPressWhileLoading === true;
  // A button never moves between a group's row and its menu: each place mounts its own.
  if (group?.inMenu) {
    const run = (event: ClickEvent) => { onClick?.(event); if (clickAction) runAction(clickAction)?.catch(error => reportFailure(isIconOnly ? 'IconButton' : 'Button', label, error)); };
    const variant = (ownVariant ?? group.variant) === 'destructive' ? 'destructive' : 'default';
    const disabled = ownDisabled || group.disabled;
    return to !== undefined
      ? <ActionRow label={label} icon={startIcon} to={to} disabled={disabled} variant={variant} testId={testId} />
      : <ActionRow label={label} icon={startIcon} onClick={run} disabled={disabled} variant={variant} testId={testId} />;
  }
  const row = useContext(SharedRowContext);
  const isSeated = row?.shares === true && width === undefined && !isIconOnly && group === null;
  const shares = isSeated && row?.stacked !== true;
  const isClustered = useInCluster();
  const inGlassBar = useInGlassBar();
  const trigger = useTrigger();
  const variant = ownVariant ?? group?.variant ?? (inGlassBar ? 'ghost' : 'secondary');
  if (isClustered && variant === 'glass') warnOnce(`Button "${label}": glass on a glass bar is a plain fill; use variant="ghost"`);
  if ((glassId !== undefined || glassTint !== undefined) && variant !== 'glass' && variant !== 'glass-prominent') {
    throw Error(`Button "${label}": ${glassTint !== undefined ? 'glassTint' : 'glassId'} takes variant="glass" or "glass-prominent"`);
  }
  const size = ownSize ?? group?.size ?? 'md';
  // A link has no chrome of its own, so where a part sets an edge its text lines up with the content.
  const placedEdge = useContext(ActionEdge);
  const flush = ownEdge === undefined && variant === 'link' && placedEdge !== null ? placedEdge : undefined;
  const edge = ownEdge;
  // An icon-only square grows by what its glyph grows, keeping its padding; so does a hanging edge.
  const glyph = useTextGrowth(glyphSides[size], glyphGrowth);
  const square = isIconOnly && glyph ? squareSides[size] + glyph.width - glyphSides[size] : undefined;
  const squareStyle = square === undefined ? undefined : {
    width: square, height: square,
    ...(edge && { [edge === 'start' ? 'marginInlineStart' : 'marginInlineEnd']: -((square - glyph!.width) / 2 + glyph!.width * 5 / 24) }),
  };
  const disabled = ownDisabled || group?.disabled === true;
  // The tint is the action's color, and goes with it.
  const style = glassTint === undefined || disabled ? squareStyle : { ...squareStyle, glassTint };
  const own = useId();
  // Inside a footer or not is fixed for a mounted Button, so the seat's hooks keep their order.
  const seat = row === null ? undefined : useSeat(row, own);
  const reasonId = `${own}-reason`;
  const hasReason = disabled && disabledMessage !== undefined;
  // A disabled button that explains itself stays reachable; its reason is a hint unless an overlay already gives one.
  const reasonHint = hasReason && trigger?.interestFor === undefined ? `${own}-hint` : undefined;
  const interestFor = reasonHint ?? trigger?.interestFor;
  const pending = useLocal(false);
  const busy = loading || pending.value;
  const press = async (event: ClickEvent) => {
    if (busy && !pressWhileLoading) return;
    onClick?.(event);
    if (!clickAction) return;
    const result = runAction(clickAction);
    if (!result) return;
    pending.set(true);
    try {
      await result;
    } catch (error) {
      // Logged here, in every build: nothing else would show that the action failed.
      reportFailure(isIconOnly ? 'IconButton' : 'Button', label, error);
    } finally {
      pending.set(false);
    }
  };
  const place = group?.orientation === 'vertical' && !isIconOnly ? 'start' : 'center';
  const inAttachedGlass = Boolean(group?.attached && (group.variant === 'glass' || group.variant === 'glass-prominent') && (variant === 'glass' || variant === 'glass-prominent'));
  if (inAttachedGlass && (glassId !== undefined || glassTint !== undefined)) {
    throw Error('ButtonGroup owns the attached glass surface. Use separate buttons for individual glassTint or glassId.');
  }
  const classes = cx(
    r.root.base, r.root.justify[place], !edge && r.root.fit, !inAttachedGlass && r.root.variant[variant], r.root.disabled[inAttachedGlass ? 'glass' : variant], isIconOnly ? r.root.square[size] : r.root.size[size],
    isClustered && !group?.attached && r.root.clustered, flush && r.root.flush[flush], group?.attached && (group.orientation === 'vertical' ? r.root.attachedVertical : r.root.attached), inAttachedGlass && (group?.orientation === 'vertical' ? r.root.attachedGlassVertical : r.root.attachedGlass), inAttachedGlass && group?.variant === 'glass-prominent' && cx(r.root.attachedProminent, r.root.attachedAccentFocus), group?.fieldEdge && r.root.fieldEdge, width && r.root.width[width], shares && r.root.share, edge && r.root.edge[edge][isIconOnly ? 'square' : (edge === 'end' ? endIcon : startIcon) ? 'icon' : 'label'][size], className,
  );
  const content = (
    <>
      {busy ? (
        <SpinnerMark ring={spinnerRing[variant]} className={cx(r.spinner.base, r.spinner.size[size])} />
      ) : (
        startIcon !== undefined && <Glyph name={startIcon} side={glyphSides[size]} className={r.glyph.size[size]} />
      )}
      {/* An icon-only button keeps its label as the name; nothing else is drawn beside the icon. */}
      {!isIconOnly && <text className={cx(r.label.align[place], r.label.weight[variant], r.label.size[size])}>{label}</text>}
      {!isIconOnly && endIcon !== undefined && <Glyph name={endIcon} side={glyphSides[size]} className={r.glyph.size[size]} />}
      {!isIconOnly && endContent !== undefined && <view aria-hidden className={r.icon.base}>{endContent}</view>}
      {hasReason && <text id={reasonId} aria-hidden className={r.reason.base}>{disabledMessage}</text>}
    </>
  );
  // The reason's hint sits beside the button, as a Tooltip's does, so the button's children stay its content alone.
  const withHint = (control: JSX.Element) => (reasonHint ? <>{control}<HoverHint id={reasonHint} text={disabledMessage!} /></> : control);
  if (to !== undefined) {
    // A hint may ride on a link; opening a panel is an action of its own.
    if (onClick !== undefined || clickAction !== undefined || trigger?.popoverTarget !== undefined) throw Error(`Button "${label}": give to or an action, not both`);
    return withHint(
      <button to={to} id={id} glassId={glassId} {...identityOf(testId, attributes, trigger)} interestFor={interestFor} aria-label={label} aria-describedby={hasReason ? reasonId : trigger?.describedBy}
        disabled={disabled && !hasReason} aria-disabled={hasReason || undefined} onLayout={isSeated ? seat : undefined} style={style} className={classes}>
        {content}
      </button>,
    );
  }
  return withHint(
    <button
      {...identityOf(testId, attributes, trigger)}
      id={id ?? trigger?.id}
      glassId={glassId}
      aria-label={label}
      aria-describedby={hasReason ? reasonId : trigger?.describedBy}
      aria-busy={busy || undefined}
      aria-expanded={expanded}
      disabled={disabled && !hasReason}
      aria-disabled={hasReason || undefined}
      keepFocus={keepFocus || undefined}
      ref={ref}
      popoverTarget={trigger?.popoverTarget}
      interestFor={interestFor}
      onClick={press}
      onLayout={isSeated ? seat : undefined}
      style={style}
      className={classes}
    >
      {content}
    </button>,
  );
}
registerPressable(Button);
