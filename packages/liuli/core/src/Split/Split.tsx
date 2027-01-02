import { SizeClassScope, cx, useEnv, type Child, type Local } from '@lingxia/view';
import { Dialog } from '../Dialog/Dialog';
import { dataOf } from '../internal/data';
import { paneSize, usePaneFrame, usePaneResize } from '../internal/paneResize';
import { splitRecipe as r } from './Split.recipe';

export type SplitCompactMode = 'stack' | 'sheet';

/** How the aside shows on a phone: under the main content, or in a sheet the page opens. */
export type SplitCompact =
  | {
      /** `stack` puts the aside under the main content; `sheet` puts it in a bottom sheet the page opens. @default 'stack' */
      compact?: 'stack';
      bind?: never;
      open?: never;
      onOpenChange?: never;
    }
  | {
      compact: 'sheet';
      /** A View-local cell: whether the sheet is open. */
      bind: Local<boolean>;
      open?: never;
      onOpenChange?: never;
    }
  | {
      compact: 'sheet';
      bind?: never;
      /** Whether the sheet is open. */
      open: boolean;
      /** Runs with `false` when the sheet is dismissed. */
      onOpenChange: (open: boolean) => void;
    };

export type SplitProps = SplitCompact & {
  /** The main content: a video, a document, a canvas. */
  children?: Child;
  /** The companion beside it: a live chat, comments, an inspector. */
  aside: Child;
  /** Names the companion for a screen reader in every form, beside, below or in a sheet: "Live chat", "Comments". Not drawn; start `aside` with its own heading. */
  asideLabel: string;
  /** The aside shrinks to 240 pt if needed and keeps any smaller width you set. @default 320 */
  paneWidth?: number;
  /**
   * Drag the aside's edge or use the arrow keys to resize it. The aside shrinks to 240 pt before
   * the main content drops below 360 pt. No handle on a phone, at a fold or without room to drag. @default false
   */
  resizable?: boolean;
  /** You can drag the aside down to this width, even below 240 pt. @default 240 */
  minPaneWidth?: number;
  /** The widest the aside is dragged to. @default 480 */
  maxPaneWidth?: number;
  /** Reports the aside's width in whole points after a drag or key step. */
  onPaneWidthChange?: (width: number) => void;
  className?: string;
  /** On the root; the panes get `<testid>-primary` and `<testid>-aside`, the sheet `<testid>-sheet`. */
  'data-testid'?: string;
};

/**
 * The main content and a companion beside it. On a wide screen the aside sits at the end (at a fold, on
 * the end leaf); on a foldable stood half open, the main content takes the upper half and the aside the
 * lower, so the Split must reach the page's bottom for the seam to meet the crease; on a phone the aside
 * stacks under the main content or opens in a sheet. Each pane's contents size themselves to the pane.
 */
export function Split(props: SplitProps) {
  const {
    children, aside, asideLabel, paneWidth = 320, resizable = false, minPaneWidth, maxPaneWidth = 480, onPaneWidthChange,
    compact = 'stack', className, 'data-testid': testId, ...rest
  } = props;
  const env = useEnv();
  const { hinge, total, height: contentHeight, onLayout } = usePaneFrame();
  const line = (state: 'rest' | 'hover' | 'held') => cx(r.handleLine.base, r.handleLine.state[state]);
  const verticalHinge = hinge && hinge.orientation === 'vertical' ? hinge : null;
  const tabletop = hinge?.orientation === 'horizontal' && hinge.posture === 'half-opened';
  const sideBySide = !tabletop && env.sizeClass === 'regular';
  const reserve = sideBySide && !verticalHinge;
  const asideLayout = sideBySide ? (verticalHinge ? 'fold' : 'side') : (tabletop ? 'tabletop' : 'stacked');
  const inSheet = !tabletop && !sideBySide && compact === 'sheet';
  const resize = usePaneResize({
    isEnabled: resizable && reserve,
    width: paneWidth,
    min: minPaneWidth,
    max: maxPaneWidth,
    total,
    side: 'end',
    label: asideLabel,
    classes: { handle: r.handle.base, line: { rest: line('rest'), hover: line('hover'), held: line('held') } },
    onWidthChange: onPaneWidthChange,
    testId: testId && `${testId}-handle`,
  });

  // Measure the lower leaf from the page bottom so a header cannot move the seam.
  const gapHeight = tabletop ? Math.max(0, hinge.height) : 0;
  const lowerHeight = tabletop ? Math.max(120, contentHeight - hinge.y - gapHeight) : 0;
  const hingeGapWidth = sideBySide && verticalHinge ? Math.max(0, verticalHinge.width) : 0;
  const resolvedAsideWidth = verticalHinge
    ? env.direction === 'rtl'
      ? Math.max(0, verticalHinge.x)
      : Math.max(0, total - verticalHinge.x - hingeGapWidth)
    : resize.width;
  const asideWidth = verticalHinge ? resolvedAsideWidth : resize.fittedWidth;
  const primaryWidth = total - asideWidth - hingeGapWidth;
  const primaryScope = sideBySide ? paneSize(primaryWidth) : tabletop ? paneSize(total) : env.sizeClass;
  const asideScope = sideBySide ? paneSize(asideWidth) : primaryScope;
  const handleOpenChange = (next: boolean) => {
    if (props.bind) props.bind.set(next);
    else props.onOpenChange?.(next);
  };

  return (
    <view onLayout={onLayout} data-testid={testId} {...dataOf(rest)} className={cx(r.root.base, sideBySide ? r.root.row : r.root.column, className)}>
      <SizeClassScope value={primaryScope}>
        <view
          data-testid={testId && `${testId}-primary`}
          className={cx(r.primary.base, reserve ? r.primary.reserved : r.primary.fill, tabletop && r.primary.tabletop)}
          style={reserve ? { flexBasis: resize.mainBasis } : undefined}
        >
          {children}
        </view>
      </SizeClassScope>
      <view
        aria-hidden
        className={hingeGapWidth > 0 || gapHeight > 0 ? r.hingeGap.base : r.hingeGap.hidden}
        style={tabletop ? { height: gapHeight } : { width: hingeGapWidth }}
      />
      <SizeClassScope value={asideScope}>
        {inSheet ? (
          <Dialog
            placement="bottom"
            open={props.bind ? props.bind.value : props.open === true}
            onOpenChange={handleOpenChange}
            label={asideLabel}
            labelHidden
            detents="expandable"
            defaultDetent="full"
            data-testid={testId && `${testId}-sheet`}
          >
            {aside}
          </Dialog>
        ) : (
          <view
            role="group"
            aria-label={asideLabel}
            data-testid={testId && `${testId}-aside`}
            className={cx(r.aside.base, r.aside[asideLayout])}
            style={sideBySide ? { width: resolvedAsideWidth, minWidth: resize.minWidth } : tabletop ? { height: lowerHeight } : undefined}
          >
            {aside}
            {resize.handle}
          </view>
        )}
      </SizeClassScope>
    </view>
  );
}
