import {
  SizeClassScope,
  createContext,
  cx,
  useBackHandler,
  useBox,
  useContext,
  useLocal,
  useView,
  type Child,
  type Local,
} from '@lingxia/view';
import { Button } from '../Button/Button';
import { usePaneResize } from '../internal/paneResize';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { dataOf } from '../internal/data';
import { contentHinge } from '../internal/hinge';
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
  handle: Child;
  hingeGapWidth: number;
  contentWidth: ListDetailContentWidth;
  /** Wide screen: whether the list can be hidden, and whether it is. */
  isCollapsible: boolean;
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
  /** Shown beside the list while nothing is chosen, on a wide screen: what choosing a row will show. */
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
      onChange?: never;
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
  /** The list's width in pt beside the detail, when no fold crosses the page; with `isResizable`, where it starts. @default 360 */
  paneWidth?: number;
  /**
   * The list's edge can be dragged, or stepped with the arrow keys, to widen or narrow it beside the
   * detail, which keeps at least 320 pt. Not on a phone or at a fold. @default false
   */
  isResizable?: boolean;
  /** The narrowest the list is dragged to. @default 240 */
  minPaneWidth?: number;
  /** The widest the list is dragged to. @default 480 */
  maxPaneWidth?: number;
  /** Runs with the list's width when a drag or a key step ends: to keep it for the next visit. */
  onPaneWidthChange?: (width: number) => void;
  /** How wide the detail may grow; past it the surplus falls on the far side. @default 'wide' */
  contentWidth?: ListDetailContentWidth;
  /**
   * On a wide screen, a sidebar button at the list's top end hides it, giving the detail the window; the
   * button then stands at the detail's top start and brings it back. A phone shows one pane at a time already. @default false
   */
  isListCollapsible?: boolean;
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
  const pane = (
    <view
      role="group"
      aria-label={ctx.listLabel}
      data-testid={ctx.testId && `${ctx.testId}-list`}
      className={cx(
        r.list.base,
        ctx.isCompact ? r.list.compact : r.list.regular,
        ctx.isCompact && ctx.selected !== null && r.list.hidden,
        ctx.isCompact && ctx.wentBack && r.list.returning,
        !ctx.isCompact && ctx.isCollapsed && r.list.hidden,
        className,
      )}
      style={ctx.isCompact ? undefined : { width: ctx.paneWidth }}
    >
      <scroll className={r.scroll.base}>
        <view className={cx(r.listInner.base, ctx.isCompact ? r.listInner.compact : r.listInner.regular)}>{children}</view>
      </scroll>
      {!ctx.isCompact && ctx.isCollapsible && !ctx.isCollapsed && <SidebarButton className={r.sidebar.inList} />}
      {ctx.handle}
    </view>
  );
  return ctx.isCompact ? pane : <SizeClassScope value="compact">{pane}</SizeClassScope>;
}

/** The detail pane of a `<ListDetail>`. */
export function ListDetailDetail({ title, placeholder, actions, children, className }: ListDetailDetailProps) {
  const ctx = useContext(ListDetailContext);
  if (!ctx) throw Error('ListDetail.Detail must be rendered inside <ListDetail>');
  const hasSelection = ctx.selected !== null;
  if (ctx.isCompact && !hasSelection) return null;
  const actionRow = hasSelection && actions !== undefined && (
    <view className={cx(r.actions.base, ctx.isCompact ? r.actions.compact : r.actions.regular)} data-testid={ctx.testId && `${ctx.testId}-actions`}>{actions}</view>
  );
  if (ctx.isCompact) {
    return (
      <view role="group" aria-label={title ?? ctx.listLabel} data-testid={ctx.testId && `${ctx.testId}-detail`} className={cx(r.detail.base, r.detail.compact, className)}>
        <view className={r.back.base}>
          {ctx.canGoBack && (
            <Button label={ctx.listLabel} startIcon="chevron-start" variant="ghost" size="sm" width="content" className={r.back.button} onClick={ctx.clearSelection} data-testid={ctx.testId && `${ctx.testId}-back`} />
          )}
        </view>
        <scroll key={ctx.selected ?? ''} className={r.scroll.base}>
          <view className={cx(r.detailInner.base, r.detailInner.compact)}>{children}</view>
        </scroll>
        {actionRow}
      </view>
    );
  }
  return (
    <SizeClassScope value="compact">
      <view
        role="group"
        aria-label={title ?? ctx.listLabel}
        data-testid={ctx.testId && `${ctx.testId}-detail`}
        className={cx(r.detail.base, className)}
        style={ctx.hingeGapWidth > 0 && !ctx.isCollapsed ? { marginInlineStart: ctx.hingeGapWidth } : undefined}
      >
        {hasSelection ? (
          <scroll key={ctx.selected ?? ''} className={r.scroll.base}>
            <view className={cx(r.detailInner.base, r.detailInner.regular, ctx.isCollapsible && ctx.isCollapsed && r.detailInner.collapsible, r.detailInner.width[ctx.contentWidth])}>{children}</view>
          </scroll>
        ) : (
          <view className={r.placeholder.base}>{placeholder ?? null}</view>
        )}
        {actionRow}
        {ctx.isCollapsible && ctx.isCollapsed && <SidebarButton className={r.sidebar.inDetail} />}
      </view>
    </SizeClassScope>
  );
}

/**
 * A list and the detail of the row chosen in it. On a wide screen the two sit side by side, the list
 * at the start (at a fold, on its leaf); on a phone the list fills the screen and choosing a row opens
 * its detail over it, with a way back that Back also takes. Each pane scrolls on its own. It fills its
 * page; put it straight in a `<page>`, without a scroll around it.
 */
export function ListDetail(props: ListDetailProps) {
  const {
    listLabel, paneWidth = 360, contentWidth = 'wide', isListCollapsible = false, isResizable = false, minPaneWidth = 240, maxPaneWidth = 480, onPaneWidthChange,
    children, className, 'data-testid': testId, ...rest
  } = props;
  const { env } = useView();
  const isControlled = typeof props.onChange === 'function';
  const raw = props.bind ? props.bind.value : props.value;
  const selected = raw === undefined || raw === '' ? null : raw;
  const wentBack = useLocal(false);
  const listCollapsed = useLocal(false);
  // Back leaves the detail only when something can clear the choice; a `value` given without `onChange` would trap it.
  const canGoBack = props.bind !== undefined || isControlled;
  const clearSelection = () => {
    wentBack.set(true);
    if (props.bind) props.bind.set(null);
    else if (isControlled) props.onChange(null);
  };
  const isCompact = env.sizeClass !== 'regular';
  const isCollapsible = isListCollapsible && !isCompact;
  const isCollapsed = isCollapsible && listCollapsed.value;
  useBackHandler(clearSelection, { enabled: isCompact && selected !== null && canGoBack });

  const { hinge, width: pageWidth } = contentHinge(env);
  const verticalHinge = !isCompact && !isCollapsed && hinge?.orientation === 'vertical' ? hinge : null;
  const hingeGapWidth = verticalHinge ? Math.max(0, verticalHinge.width) : 0;
  const root = useBox();
  const line = (state: 'rest' | 'hover' | 'held') => cx(r.handleLine.base, r.handleLine.state[state]);
  const resize = usePaneResize({
    isEnabled: isResizable && !isCompact && !isCollapsed && !verticalHinge,
    width: paneWidth,
    min: minPaneWidth,
    max: maxPaneWidth,
    total: root.value?.width,
    side: 'start',
    label: listLabel,
    classes: { handle: r.handle.base, line: { rest: line('rest'), hover: line('hover'), held: line('held') } },
    onWidthChange: onPaneWidthChange,
    testId: testId && `${testId}-handle`,
  });
  // The list leads: at a fold it takes the start leaf, the right one in right-to-left.
  const resolvedListWidth = verticalHinge
    ? Math.max(200, env.direction === 'rtl' ? pageWidth - verticalHinge.x - hingeGapWidth : verticalHinge.x)
    : resize.width;

  return (
    <ListDetailContext.Provider
      value={{ isCompact, selected, clearSelection, canGoBack, wentBack: wentBack.value, listLabel, paneWidth: resolvedListWidth, handle: resize.handle, hingeGapWidth, contentWidth, isCollapsible, isCollapsed, toggleList: () => listCollapsed.set(!listCollapsed.value), testId }}
    >
      <view box={root} data-testid={testId} {...dataOf(rest)} className={cx(r.root.base, isCompact ? r.root.compact : r.root.regular, className)}>
        {children}
      </view>
    </ListDetailContext.Provider>
  );
}

ListDetail.List = ListDetailList;
ListDetail.Detail = ListDetailDetail;
