import { SizeClassScope, createContext, cx, useBackHandler, useContext, useEnv, useLocal, useRef, type Child, type Local } from '@lingxia/view';
import { Button } from '../Button/Button';
import { paneSize, usePaneFrame, usePaneResize } from '../internal/paneResize';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { dataOf } from '../internal/data';
import { listDetailRecipe as r } from './ListDetail.recipe';

/** `prose` keeps text to about 720 pt, `wide` examples to about 960, `full` takes the pane. */
export type ListDetailContentWidth = 'prose' | 'wide' | 'full';

interface ListDetailState {
  isCompact: boolean;
  selected: string | null;
  clearSelection: () => void;
  canGoBack: boolean;
  wentBack: boolean;
  listLabel: string;
  paneWidth: number;
  minWidth: number;
  mainBasis: number;
  detailWidth: number;
  fixedSeam: boolean;
  handle: Child;
  hingeGapWidth: number;
  contentWidth: ListDetailContentWidth;
  /** Wide screen: whether the list can be hidden, and whether it is. */
  collapsible: boolean;
  isCollapsed: boolean;
  toggleList: () => void;
  testId?: string;
}

const ListDetailContext = createContext<ListDetailState | null>(null);

export interface ListDetailListProps {
  /** The list, usually an ItemList of rows; it scrolls on its own. */
  children?: Child;
  className?: string;
}

export interface ListDetailDetailProps {
  /** The chosen record's title, as the detail pane's name; the detail shows its own heading. */
  title?: string;
  /** Shown beside the list while nothing is chosen; it keeps its state across a resize, and goes when a row is chosen. */
  placeholder?: Child;
  /** Actions on the chosen record, such as Approve: a row under the detail, outside its scroll, so they stay in view. */
  actions?: Child;
  /** The chosen record's detail; it scrolls on its own and starts at its top for each new choice. */
  children?: Child;
  className?: string;
}

/** Which row is chosen: a View-local cell, or a value with its change handler. The rows set it; Back clears it. */
export type ListDetailSelection =
  | {
      /** A View-local cell holding the chosen row's id, `null` while none is. */
      bind: Local<string | null>;
      value?: never;
      onChange?: (value: string | null) => void;
    }
  | {
      bind?: never;
      /** The chosen row's id, held by the caller: in Logic state, or from a deep link. `null` while none is. */
      value: string | null;
      /** Runs with `null` when Back or the back button leaves the detail on a phone. */
      onChange: (value: string | null) => void;
    };

export type ListDetailProps = ListDetailSelection & {
  /** Names the list pane: what it lists, "Orders". It is also the back button's label on a phone. */
  listLabel: string;
  /** The list shrinks to 240 pt if needed and keeps any smaller width you set. @default 360 */
  paneWidth?: number;
  /**
   * Drag the list's edge or use the arrow keys to resize it. The list shrinks to 240 pt before
   * the detail drops below 360 pt. No handle on a phone, at a fold or without room to drag. @default false
   */
  resizable?: boolean;
  /** You can drag the list down to this width, even below 240 pt. @default 240 */
  minPaneWidth?: number;
  /** The widest the list is dragged to. @default 480 */
  maxPaneWidth?: number;
  /** Reports the list's width in whole points after a drag or key step. */
  onPaneWidthChange?: (width: number) => void;
  /** How wide the detail may grow; past it the surplus falls on the far side. @default 'wide' */
  contentWidth?: ListDetailContentWidth;
  /**
   * On a wide screen, a sidebar button at the list's top end hides it, giving the detail the window; the
   * button then stands at the detail's top start and brings it back. A phone shows one pane at a time already. @default false
   */
  collapsible?: boolean;
  /** `<ListDetail.List>` and `<ListDetail.Detail>`. */
  children?: Child;
  className?: string;
  /** On the root; the panes get `<testid>-list` and `<testid>-detail`, the back button `<testid>-back`, the sidebar button `<testid>-sidebar`, the actions `<testid>-actions`. */
  'data-testid'?: string;
};

/** Hides the list from its own top end, and brings it back from where it stood, at the detail's top start. */
function SidebarButton({ className }: { className: string }) {
  const ctx = useContext(ListDetailContext);
  if (!ctx) return null;
  return (
    <IconButton
      icon="sidebar"
      label={liuliText(ctx.isCollapsed ? '@liuli.listDetail.showList' : '@liuli.listDetail.hideList', { list: ctx.listLabel })}
      variant="ghost"
      size="sm"
      onClick={ctx.toggleList}
      className={className}
      data-testid={ctx.testId && `${ctx.testId}-sidebar`}
    />
  );
}

/** The list pane of a `<ListDetail>`. */
export function ListDetailList({ children, className }: ListDetailListProps) {
  const ctx = useContext(ListDetailContext);
  if (!ctx) throw Error('ListDetail.List must be rendered inside <ListDetail>');
  const hidden = ctx.isCompact ? ctx.selected !== null : ctx.isCollapsed;
  const pane = (
    <view
      role="group"
      aria-label={ctx.listLabel}
      inert={hidden}
      aria-hidden={hidden}
      data-testid={ctx.testId && `${ctx.testId}-list`}
      className={cx(
        r.list.base,
        ctx.isCompact ? r.list.compact : r.list.regular,
        !ctx.isCompact && (ctx.fixedSeam ? r.list.fold : r.list.side),
        !hidden && ctx.isCompact && r.list.transition,
        !hidden && ctx.wentBack && r.list.returning,
        className,
        hidden && r.list.hidden,
      )}
      style={ctx.isCompact ? (hidden ? { width: '100%' } : undefined) : { width: ctx.paneWidth, minWidth: ctx.minWidth }}
    >
      <scroll className={r.scroll.base}>
        <view className={cx(r.listInner.base, ctx.isCompact ? r.listInner.compact : r.listInner.regular)}>{children}</view>
      </scroll>
      {!ctx.isCompact && ctx.collapsible && !ctx.isCollapsed && <SidebarButton className={r.sidebar.inList} />}
      {ctx.handle}
    </view>
  );
  return <SizeClassScope value="compact">{pane}</SizeClassScope>;
}

/** The detail pane of a `<ListDetail>`. */
export function ListDetailDetail({ title, placeholder, actions, children, className }: ListDetailDetailProps) {
  const ctx = useContext(ListDetailContext);
  if (!ctx) throw Error('ListDetail.Detail must be rendered inside <ListDetail>');
  const { selected } = ctx;
  const hasSelection = selected !== null;
  const hasShownEmpty = useRef(false);
  hasShownEmpty.current = !hasSelection && (!ctx.isCompact || hasShownEmpty.current);
  const scope = ctx.isCompact ? 'compact' : paneSize(ctx.detailWidth);
  const narrow = ctx.detailWidth < 480;
  const spacing = ctx.isCompact ? 'compact' : narrow ? 'narrow' : 'regular';
  const reserve = !ctx.isCompact && !ctx.isCollapsed && !ctx.fixedSeam;
  const wasSelected = useRef(false);
  const entering = hasSelection && !wasSelected.current;
  wasSelected.current = hasSelection;
  const testId = ctx.testId && `${ctx.testId}-detail`;
  const base = cx(r.detail.base, reserve ? r.detail.reserved : r.detail.fill, className);
  const style = reserve ? { flexBasis: ctx.mainBasis } : ctx.fixedSeam ? { marginInlineStart: ctx.hingeGapWidth } : undefined;
  // Distinct keys let the record play its exit on Back.
  const pane = hasSelection ? (
    <view
      key="record"
      role="group"
      aria-label={title ?? ctx.listLabel}
      data-testid={testId}
      className={cx(base, r.detail.transition, ctx.isCompact && r.detail.compact, ctx.isCompact && entering && r.detail.entering)}
      style={style}
    >
      {ctx.isCompact && (
        <view className={r.back.base}>
          {ctx.canGoBack && (
            <Button label={ctx.listLabel} startIcon="chevron-start" variant="ghost" size="sm" width="content" className={r.back.button} onClick={ctx.clearSelection} data-testid={ctx.testId && `${ctx.testId}-back`} />
          )}
        </view>
      )}
      <scroll key={selected} className={r.scroll.base}>
        <view className={cx(
          r.detailInner.base,
          r.detailInner[spacing],
          ctx.isCollapsed && r.detailInner.collapsible,
          !ctx.isCompact && r.detailInner.width[ctx.contentWidth],
        )}>{children}</view>
      </scroll>
      {actions !== undefined && (
        <view className={cx(r.actions.base, r.actions[spacing])} data-testid={ctx.testId && `${ctx.testId}-actions`}>{actions}</view>
      )}
      {ctx.isCollapsed && <SidebarButton className={r.sidebar.inDetail} />}
    </view>
  ) : (
    <view
      key="empty"
      role="group"
      aria-label={title ?? ctx.listLabel}
      aria-hidden={ctx.isCompact}
      inert={ctx.isCompact}
      data-testid={testId}
      className={cx(base, ctx.isCompact && r.detail.hidden)}
      style={style}
    >
      {hasShownEmpty.current && <view className={cx(r.placeholder.base, narrow ? r.placeholder.narrow : r.placeholder.regular)}>{placeholder ?? null}</view>}
      {ctx.isCollapsed && <SidebarButton className={r.sidebar.inDetail} />}
    </view>
  );
  return <SizeClassScope value={scope}>{pane}</SizeClassScope>;
}

/**
 * A list and the detail of the row chosen in it. On a wide screen the two sit side by side, the list
 * at the start (at a fold, on its leaf); on a phone the list fills the screen and choosing a row opens
 * its detail over it, with a way back that Back also takes. Each pane scrolls on its own. It fills its
 * page; put it straight in a `<page>`, without a scroll around it.
 */
export function ListDetail(props: ListDetailProps) {
  const {
    listLabel, paneWidth = 360, contentWidth = 'wide', collapsible = false, resizable = false, minPaneWidth, maxPaneWidth = 480, onPaneWidthChange,
    children, className, 'data-testid': testId, ...rest
  } = props;
  const env = useEnv();
  const isControlled = typeof props.onChange === 'function';
  const raw = props.bind ? props.bind.value : props.value;
  const selected = raw === undefined || raw === '' ? null : raw;
  const isCompact = env.sizeClass === 'compact';
  const { total, onLayout, hinge } = usePaneFrame();
  // Widening ends this Back gesture, even if the next narrow view also shows the list.
  const wentBack = isCompact ? useLocal(false) : null;
  const listCollapsed = useLocal(false);
  // Back leaves the detail only when something can clear the choice; a `value` given without `onChange` would trap it.
  const canGoBack = props.bind !== undefined || isControlled;
  const clearSelection = () => {
    wentBack?.set(true);
    if (props.bind) props.bind.set(null);
    props.onChange?.(null);
  };
  const canCollapse = collapsible && !isCompact;
  const isCollapsed = canCollapse && listCollapsed.value;
  useBackHandler(clearSelection, { enabled: isCompact && selected !== null && canGoBack });

  const verticalHinge = !isCompact && !isCollapsed && hinge?.orientation === 'vertical' ? hinge : null;
  const hingeGapWidth = verticalHinge ? Math.max(0, verticalHinge.width) : 0;
  const line = (state: 'rest' | 'hover' | 'held') => cx(r.handleLine.base, r.handleLine.state[state]);
  const resize = usePaneResize({
    isEnabled: resizable && !isCompact && !isCollapsed && !verticalHinge,
    width: paneWidth,
    min: minPaneWidth,
    max: maxPaneWidth,
    total,
    side: 'start',
    label: listLabel,
    classes: { handle: r.handle.base, line: { rest: line('rest'), hover: line('hover'), held: line('held') } },
    onWidthChange: onPaneWidthChange,
    testId: testId && `${testId}-handle`,
  });
  // The list leads: at a fold it takes the start leaf, the right one in right-to-left.
  const resolvedListWidth = verticalHinge
    ? Math.max(0, env.direction === 'rtl' ? total - verticalHinge.x - hingeGapWidth : verticalHinge.x)
    : resize.width;
  const detailWidth = isCompact || isCollapsed ? total
    : verticalHinge ? total - resolvedListWidth - hingeGapWidth : total - resize.fittedWidth;

  return (
    <ListDetailContext.Provider
      value={{
        isCompact, selected, clearSelection, canGoBack, wentBack: wentBack?.value ?? false, listLabel,
        paneWidth: resolvedListWidth, minWidth: resize.minWidth, mainBasis: resize.mainBasis,
        detailWidth, fixedSeam: !!verticalHinge, handle: resize.handle, hingeGapWidth,
        contentWidth, collapsible: canCollapse, isCollapsed, toggleList: () => listCollapsed.set(!listCollapsed.value), testId,
      }}
    >
      <view onLayout={onLayout} data-testid={testId} {...dataOf(rest)} className={cx(r.root.base, isCompact ? r.root.compact : r.root.regular, className)}>
        {children}
      </view>
    </ListDetailContext.Provider>
  );
}

ListDetail.List = ListDetailList;
ListDetail.Detail = ListDetailDetail;
