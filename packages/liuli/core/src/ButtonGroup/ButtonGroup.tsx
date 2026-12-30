import { childrenToArray, cx, elementKey, elementType, useContext, useLocal, type BoxSize, type Child } from '@lingxia/view';
import { useInGlassBar } from '../internal/cluster';
import type { ButtonSize, ButtonVariant } from '../Button/Button';
import { ButtonGroupContext } from '../internal/buttonGroup';
import { AnchoredMenu, DividerRow } from '../internal/menu';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { buttonGroupRecipe as r } from './ButtonGroup.recipe';
import { dataOf } from '../internal/data';

export type ButtonGroupOrientation = 'horizontal' | 'vertical';
export type ButtonGroupOverflow = 'wrap' | 'menu';

export interface ButtonGroupProps {
  /** What the buttons have in common, read once as the group's name: "Text style". */
  label: string;
  /** Button, IconButton and ToggleButton elements; in a group that is not attached, ButtonGroupDivider and ButtonGroupSpacer between them. */
  children: Child;
  /** Joins the buttons edge to edge, for actions of one kind. A row too long for one line comes apart and wraps, each button whole, as apart ones do. @default false */
  attached?: boolean;
  /** The size of every button that sets none. */
  size?: ButtonSize;
  /** The variant of every button that sets none. `glass` for controls floating over content; attached, they are one surface. */
  variant?: ButtonVariant;
  /** `vertical` stacks the buttons, each as wide as the widest; Up and Down move between them as Left and Right do. @default 'horizontal' */
  orientation?: ButtonGroupOrientation;
  /**
   * What a row too long for one line does. `wrap` breaks it onto more lines, each button whole; `menu` keeps one
   * line and moves buttons, from the end, into a More menu, each a row of it. Not in a vertical group. @default 'wrap'
   */
  overflow?: ButtonGroupOverflow;
  /** Disables every button in the group. @default false */
  disabled?: boolean;
  className?: string;
  'data-testid'?: string;
}

/** How many elements `children` holds, through arrays. */
function count(children: unknown): number {
  if (Array.isArray(children)) return children.reduce((sum: number, child) => sum + count(child), 0);
  return children === null || children === undefined || typeof children === 'boolean' ? 0 : 1;
}

/** Buttons that belong together, as one stop for the keyboard and one named group for a screen reader. */
export function ButtonGroup({ label, children, attached = false, size, variant, orientation = 'horizontal', overflow = 'wrap', disabled = false, className, 'data-testid': testId, ...attributes }: ButtonGroupProps) {
  // Joined edges wrapped onto two lines leave square corners at the break, so an attached row
  // too long for one line lays out apart. Apart, each join holds an 8 pt gap, not a 1 pt overlap.
  const fits = useLocal(true);
  const isVertical = orientation === 'vertical';
  const isMenu = overflow === 'menu' && !isVertical;
  // A column never wraps, and a row that overflows into a menu stays one line, so both stay joined.
  const isJoined = attached && (isVertical || isMenu || fits.value);
  const joins = count(children) - 1;
  const measure = (box: BoxSize) => {
    const oneLine = box.maxContentWidth - (isJoined ? 0 : joins * 9);
    const next = oneLine <= box.width + 0.5;
    if (next !== fits.value) fits.set(next);
  };
  // How many children stay in the row, and the one-line width each count was measured to need, for these children.
  const items = childrenToArray(children);
  const kept = useLocal(items.length);
  const needs = useLocal<{ count: number; widths: Record<number, number> }>({ count: items.length, widths: {} });
  const widths = needs.value.count === items.length ? needs.value.widths : {};
  const shown = Math.min(kept.value, items.length);
  // One button at a time: out while the line is too long, back once the row is as wide as that count needed.
  const settle = (box: BoxSize) => {
    if (box.maxContentWidth > box.width + 0.5 && shown > 0) {
      needs.set({ count: items.length, widths: { ...widths, [shown]: box.maxContentWidth } });
      kept.set(shown - 1);
    } else if (shown < items.length && !(widths[shown + 1] > box.width + 0.5)) kept.set(shown + 1);
  };
  // A divider never ends the row nor starts the menu.
  const isDivider = (child: Child) => elementType(child) === ButtonGroupDivider;
  let cut = shown;
  while (cut > 0 && isDivider(items[cut - 1])) cut--;
  const rest = isMenu ? items.slice(cut).filter((child, index, all) => !isDivider(child) || (index > 0 && index < all.length - 1)) : [];
  const inGlassBar = useInGlassBar();
  const isGlass = variant === 'glass' || variant === 'glass-prominent';
  const state = { attached: isJoined, orientation, size, variant, disabled };
  // A spacer splits the group into a start and an end lane, so the group takes its row's length.
  const hasLanes = childrenToArray(children).some(child => typeof child === 'object' && child !== null && elementType(child) === ButtonGroupSpacer);
  return (
    <ButtonGroupContext.Provider value={state}>
      <view onLayout={isMenu ? settle : attached && !isVertical ? measure : undefined} role="toolbar" style={isGlass && !isVertical ? { scrollEdgeEffect: 'auto' } : undefined} aria-label={label} data-testid={testId} {...dataOf(attributes)}
        className={cx(isVertical ? r.root.vertical : r.root.base, isJoined ? (isVertical ? r.root.attachedVertical : r.root.attached) : r.root.apart, (hasLanes || isMenu) && r.root.lanes, isMenu && r.root.oneLine, isGlass && (isJoined ? cx(r.root.attachedGlass[variant], isVertical && r.root.attachedGlassVertical) : r.root.glassGroup), className)}>
        {isMenu ? items.slice(0, cut) : children}
        {rest.length > 0 && (
          <AnchoredMenu glass label={liuliText('@liuli.buttonGroup.more', { group: label })} size={size ?? 'md'} placement="bottom" alignment="end" testId={testId && `${testId}-more`} data={{}}
            rows={rest.flatMap((child, index) => typeof child !== 'object' ? [] : <ButtonGroupContext.Provider key={elementKey(child) ?? index} value={{ ...state, inMenu: true }}>{child}</ButtonGroupContext.Provider>)}
            // Attached, it is the row's last segment, so it takes the row's look.
            trigger={<IconButton icon="more" variant={isJoined ? variant ?? (inGlassBar ? 'ghost' : 'secondary') : undefined} label={liuliText('@liuli.buttonGroup.more', { group: label })} />}
          />
        )}
      </view>
    </ButtonGroupContext.Provider>
  );
}

/** A hairline between clusters of buttons in a group that is not attached; hidden from assistive tech. */
export function ButtonGroupDivider() {
  const group = useContext(ButtonGroupContext);
  if (group?.inMenu) return <DividerRow />;
  const isVertical = group?.orientation === 'vertical';
  return <view aria-hidden className={isVertical ? r.divider.vertical : r.divider.base} />;
}

/** Takes the free length of the group: the buttons after it sit at the group's end, still one stop for the keyboard. */
export function ButtonGroupSpacer() {
  if (useContext(ButtonGroupContext)?.inMenu) return null;
  return <view aria-hidden className={r.spacer.base} />;
}
