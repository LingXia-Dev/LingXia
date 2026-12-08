import { childrenToArray, createContext, cx, haptic, useElement, useContext, useId, useLocal, type Child, type ReorderEvent } from '@lingxia/view';
import { useDensity, type Density } from '../density';
import type { IconRef } from '../Icon/Icon';
import { describedBy } from '../internal/describedBy';
import { Glyph, useTextGrowth } from '../internal/Glyph';
import { FirstLine } from '../internal/firstLine';
import { LayerContext } from '../internal/layer';
import { itemRecipe as r } from './Item.recipe';
import { dataOf } from '../internal/data';
import { dataDirection } from '../internal/direction';
import { IconButton } from '../IconButton/IconButton';
import { holdsControl } from '../internal/trigger';
import { useLargeText } from '../internal/largeText';
import { ItemStatusContext } from '../internal/itemStatus';
import { StatusRegion } from '../internal/StatusRegion';
import { warnOnce } from '../internal/warn';
import type { Press } from '../internal/press';
import { ReorderGrip, useReorder } from '../internal/reorder';
import { liuliText } from '../i18n/text';

/** What a pressable row does: an action, or a place to go. */
export type ItemPress = Press<{
  /** Makes the whole row one button. Its `endContent` is then drawn only, never pressed. */
  onClick: () => void;
}>;

/** A row is pressable (`onClick` or `to`) or holds its own controls in `endContent`, never both; a pressable row may add one `endAction`. */
export type ItemAction =
  | (ItemPress & {
      /** A chevron at the end, for a row that opens another page. @default false */
      hasChevron?: boolean;
      /** @default false */
      isDisabled?: boolean;
      /** Shown in place of `description` while disabled. */
      disabledMessage?: string;
      /**
       * The current choice among rows that select, such as a sidebar's open page: an accent wash and a
       * heavier label, read as selected. Pass `false` on the other rows so they read as not selected.
       */
      isSelected?: boolean;
    })
  | { onClick?: never; to?: never; hasChevron?: never; isDisabled?: never; disabledMessage?: never; isSelected?: never };

/** A row's kind: `destructive` for a row that deletes or ends something. */
export type ItemVariant = 'default' | 'destructive';
/** `compact` is for long lists read with a mouse: rows 40 px tall. */
export type ItemSwipeVariant = 'default' | 'accent' | 'destructive';

/**
 * One button at the row's end, its own control beside the row's press: a remove × on a row that
 * opens its record. One, by its shape: more actions belong in `swipeActions` or a menu.
 */
export type ItemEndAction = Press<{ onClick: () => void }> & {
  /** The accessible name: what pressing it does, naming the row ("Remove Lena's tablet"). */
  label: string;
  icon: IconRef;
  /** `destructive` for an action that destroys or ends something at once, as a menu row's. @default 'default' */
  variant?: ItemVariant;
  /** Shown but not pressable, so the row does not move; say why in `disabledMessage`. @default false */
  isDisabled?: boolean;
  /** Why it is disabled: read as its description while disabled; not drawn. */
  disabledMessage?: string;
  'data-testid'?: string;
};

export interface ItemSwipeAction {
  /** Identifies the action: its test id is `<row id>-<key>`. */
  key: string;
  /** Drawn under the icon, and what a screen reader offers as the row's action. */
  label: string;
  icon?: IconRef;
  /** @default 'default' */
  variant?: ItemSwipeVariant;
  /** Runs after the row has closed. */
  onClick: () => void;
}

/** The density an ItemList gives its rows. */
export const ItemDensityContext = createContext<Density | undefined>(undefined);

export type ItemProps = ItemAction & {
  /** The row's main text, and its accessible name when it is pressable. */
  label: string;
  /** `destructive` draws the label in the danger role, for a row that deletes or ends something. @default 'default' */
  variant?: ItemVariant;
  /**
   * Under the label; read as the row's description when it is pressable. A string wraps; for several facts pass
   * one `<text>` per fact in a fragment: each wraps within itself, 4 pt from the next.
   */
  description?: string | Child;
  /** Cuts a string `description` to this many lines, ending in an ellipsis. A node's texts set their own. */
  descriptionLines?: number;
  /** Before the text: an icon or an avatar. Hidden from assistive tech on a pressable row. */
  startContent?: Child;
  /** An icon before the text, by name or as a definition, in a quiet tinted square: for rows that name a place or a kind. Not read. */
  startIcon?: IconRef;
  /** On the label's line, after it: a status Badge beside a name. The name truncates first; this is never squeezed. On a pressable row its text is read after the name, before the second line. */
  labelEnd?: Child;
  /** One icon button after `endContent`, a control of its own: pressing it never presses the row, and it is reached on its own by keyboard and screen reader. */
  endAction?: ItemEndAction;
  /** After the text: a value, a badge, or, on a row without `onClick`, a control such as a Button. On a pressable row its text is read after the second line, as the row's description. */
  endContent?: Child;
  /** The row's height and padding. By default the ItemList's, else `comfortable`. */
  density?: Density;
  /**
   * Up to three actions behind the row's end, shown by dragging the row toward its start. A
   * screen reader offers them as the row's actions; with a keyboard the arrow keys open the row.
   */
  swipeActions?: readonly ItemSwipeAction[];
  className?: string;
  'data-testid'?: string;
};

const maxSwipeActions = 3;
// Each action's width in points; the row opens by the sum.
const swipeActionWidth = 72;

/** One row of a list: a label, an optional second line, and content at either end. */
/** The icon tile keeps company with larger text as an avatar does, up to this. */
const tileGrowth = 1.3;

export function Item(props: ItemProps) {
  const { label, variant = 'default', description, startContent, startIcon, labelEnd, endContent, endAction, swipeActions, className, 'data-testid': testId } = props;
  const listDensity = useContext(ItemDensityContext);
  const screenDensity = useDensity();
  const density = props.density ?? listDensity ?? screenDensity;
  const layer = useContext(LayerContext);
  const baseId = useId();
  const open = useLocal(0);
  // A label-hidden control's failure, drawn under the row's words; the control reads it itself.
  const status = useLocal<string | null>(null);
  const report = (message: string | null) => status.set(message);
  const descriptionId = `${baseId}-description`;
  const valueId = `${baseId}-value`;
  const besideId = `${baseId}-beside`;
  const isDisabled = props.isDisabled ?? false;
  const help = isDisabled && props.disabledMessage !== undefined ? props.disabledMessage : description;
  const pressable = props.onClick !== undefined || props.to !== undefined;
  if (pressable && (holdsControl(labelEnd) || holdsControl(endContent))) warnOnce(`Item "${typeof label === 'string' ? label : ''}": a control in labelEnd or endContent of a pressable row cannot be reached; use endAction for one button, or make the row not pressable`);
  const isSelected = props.isSelected ?? false;
  // labelEnd stays beside a name that fits whole, or that keeps at least half the line; a name left less is cut to a few letters, so labelEnd goes under it.
  const labelLine = useElement();
  const labelEndBox = useElement();
  const nameBox = useElement();
  const room = labelLine.box !== null && labelEndBox.box !== null ? labelLine.box.width - labelEndBox.box.width - 8 : null;
  const stacked = room !== null && nameBox.box !== null && nameBox.box.maxContentWidth > room && room < labelLine.box!.width / 2;
  const name = <text dir={dataDirection(label)} ref={labelEnd !== undefined ? nameBox : undefined} className={cx(r.label.base, r.label.variant[variant], isSelected && r.label.selected, labelEnd !== undefined && r.label.beside, stacked && r.label.stacked)}>{label}</text>;
  const tile = useTextGrowth(32, tileGrowth);
  // Leading content centres on a row of one or two lines, and on the first line of a taller one; the chevron stays centred.
  const line = useElement();
  const textBox = useElement();
  const tall = line.box !== null && textBox.box !== null && textBox.box.height > line.box.height * 2 + 1;
  const strut = cx(r.label.base, r.label.variant[variant]);
  // At large text a trailing detail squeezes the name and description: it goes under them; a control stays at the end.
  const isLarge = useLargeText();
  const isEndUnder = isLarge && endContent !== undefined && !holdsControl(endContent);
  const end = endContent !== undefined && <view id={pressable ? valueId : undefined} aria-hidden={pressable || undefined} className={isEndUnder ? r.end.under : r.end.base}>{endContent}</view>;
  const content = (
    <>
      {startIcon !== undefined && (
        <FirstLine strut={strut} box={line} isCentred={!tall} aria-hidden>
          <view style={tile} className={r.iconTile.base}><Glyph name={startIcon} side={18} cap={tileGrowth} className={r.iconTile.icon} /></view>
        </FirstLine>
      )}
      {startContent !== undefined && (
        <FirstLine strut={strut} box={startIcon === undefined ? line : undefined} isCentred={!tall} aria-hidden={pressable || undefined}>
          <view className={r.start.base}>{startContent}</view>
        </FirstLine>
      )}
      <view ref={textBox} className={r.text.base}>
        {labelEnd === undefined ? name : (
          <view ref={labelLine} className={cx(r.labelLine.base, stacked && r.labelLine.stacked)}>
            {name}
            <view ref={labelEndBox} id={pressable ? besideId : undefined} aria-hidden={pressable || undefined} className={r.labelEnd.base}>{labelEnd}</view>
          </view>
        )}
        {help !== undefined && (typeof help === 'string'
          ? <text dir={dataDirection(help)} id={pressable ? descriptionId : undefined} className={r.description.base} style={props.descriptionLines !== undefined ? { lineClamp: props.descriptionLines } : undefined}>{help}</text>
          : <view id={pressable ? descriptionId : undefined} className={r.description.node}>{help}</view>)}
        {status.value !== null && <StatusRegion isQuiet status={{ type: 'error', message: status.value }} className={r.status.base} />}
        {isEndUnder && end}
      </view>
      {!isEndUnder && end}
      {props.hasChevron && <Glyph name="chevron-end" className={cx(r.chevron.base, isSelected && r.chevron.selected)} />}
      {/* Outermost: the chevron belongs to the row's press, the action is a control of its own at the edge. */}
      {endAction !== undefined && (
        <IconButton
          label={endAction.label}
          icon={endAction.icon}
          size="sm"
          edge="end"
          // A hint cannot sit inside the row's press; the name is read with the action.
          hasTooltip={false}
          {...(endAction.to !== undefined ? { to: endAction.to } : { onClick: endAction.onClick })}
          isDisabled={endAction.isDisabled}
          disabledMessage={endAction.disabledMessage}
          data-testid={endAction['data-testid']}
          className={cx(r.endAction.base, r.endAction.variant[endAction.variant ?? 'default'])}
        />
      )}
    </>
  );
  const root = cx(r.root.base, r.root.density[density]);
  const actions = swipeActions?.slice(0, maxSwipeActions) ?? [];
  const pressedClasses = cx(root, r.root.pressable, isSelected ? r.root.selected : r.root.idle, actions.length === 0 && className);
  const row = !pressable ? <view data-testid={testId} {...dataOf(props)} className={cx(root, actions.length === 0 && className)}>{content}</view> : props.to !== undefined ? (
    <button
      to={props.to}
      aria-label={label}
      aria-describedby={describedBy(labelEnd !== undefined && besideId, help !== undefined && descriptionId, endContent !== undefined && valueId)}
      aria-selected={props.isSelected}
      disabled={isDisabled}
      data-testid={testId} {...dataOf(props)}
      className={pressedClasses}
    >
      {content}
    </button>
  ) : (
    <button
      aria-label={label}
      aria-describedby={describedBy(labelEnd !== undefined && besideId, help !== undefined && descriptionId, endContent !== undefined && valueId)}
      aria-selected={props.isSelected}
      disabled={isDisabled}
      onClick={props.onClick}
      data-testid={testId} {...dataOf(props)}
      className={pressedClasses}
    >
      {content}
    </button>
  );
  if (actions.length === 0) return <ItemStatusContext.Provider value={report}>{row}</ItemStatusContext.Provider>;
  const actionId = (action: ItemSwipeAction) => `${baseId}-${action.key}`;
  return (
    <view className={cx(r.swipe.base, className)}>
      <view className={r.actions.base}>
        {actions.map(action => (
          <button
            key={action.key}
            id={actionId(action)}
            onClick={() => { open.set(0); action.onClick(); }}
            data-testid={testId === undefined ? undefined : `${testId}-${action.key}`}
            className={cx(r.action.base, r.action.variant[action.variant ?? 'default'])}
          >
            {action.icon !== undefined && <Glyph name={action.icon} className={r.actionIcon.base} />}
            <text className={r.actionLabel.base}>{action.label}</text>
          </button>
        ))}
      </view>
      {/* The row slides as a whole over its actions, so it carries the list's surface: a pressed row's wash is see-through. */}
      <view
        drag="x"
        dragSnapPoints={[0, -swipeActionWidth * actions.length]}
        snapIndex={open.value}
        onSnapChange={index => {
          haptic();
          open.set(index);
        }}
        aria-label={label}
        aria-actions={actions.map(actionId).join(' ')}
        data-testid={testId === undefined ? undefined : `${testId}-swipe`}
        className={cx(r.slide.base, r.slide.layer[layer])}
      >
        <ItemStatusContext.Provider value={report}>{row}</ItemStatusContext.Provider>
      </view>
    </view>
  );
}

export interface ItemListProps {
  /** Rows: Items, or row variants of Switch and Slider. */
  children: Child;
  /** Names the list for assistive input, when neither `title` nor a heading above it does. */
  label?: string;
  /** A heading over the list, in the quiet type of a settings group; it names the list. */
  title?: string;
  /** A line under the list that explains the group. */
  description?: string;
  /** The rows' height and padding; a row's own `density` wins. @default the screen's density, 'comfortable' unless a DensityProvider says otherwise */
  density?: Density;
  /** Rows on the pane's own surface, with no border, corners or fill of the list's: for a list that fills a bordered pane. @default false */
  isFlush?: boolean;
  /**
   * Makes the rows reorderable: a long press lifts a row on touch, its grip drags it with a mouse,
   * and arrows on the grip or a reader's move actions move it one place. Apply the move to your data
   * and render the rows in the new order, with `rowKeys` in that order too.
   */
  onReorder?: (event: ReorderEvent) => void;
  /** Each row's key, in the rows' order: a reorderable list needs them, so a moved row keeps its state and focus. */
  rowKeys?: readonly string[];
  /** Names a row's grip for assistive input. @default "Reorder item n" */
  reorderLabel?: (index: number) => string;
  className?: string;
  'data-testid'?: string;
}

/** Rows in one bordered list, read as a list: each row reports its position. */
export function ItemList({ children, label, title, description, density, isFlush = false, onReorder: ownReorder, rowKeys, reorderLabel, className, 'data-testid': testId, ...attributes }: ItemListProps) {
  const layer = useContext(LayerContext);
  const hasFrame = title !== undefined || description !== undefined;
  const all = childrenToArray(children);
  if (ownReorder && rowKeys?.length !== all.length) warnOnce('ItemList onReorder needs one rowKeys entry per row, in order, or a moved row takes its neighbour\'s state.');
  const { onReorder, status } = useReorder(all.length, ownReorder);
  const isWrapped = hasFrame || status !== null;
  const gripLabel = (index: number) => reorderLabel?.(index) ?? liuliText('@liuli.reorderItem', { number: index + 1 });
  // A button keeps its own role, so each row sits in a listitem that carries the position.
  const list = (
    <view role="list" aria-label={label ?? title} onReorder={onReorder} data-testid={testId} {...dataOf(attributes)} className={cx(r.list.base, !isFlush && cx(r.list.framed, r.list.layer[layer]), !isWrapped && className)}>
      {all.map((row, index) => {
        const key = rowKeys?.[index] ?? String(index);
        return onReorder
          ? (
            <view key={key} role="listitem" className={cx(r.listitem.base, r.listitem.reorderable)}>
              <view className={r.reorderRow.base}>{row}</view>
              <ReorderGrip label={gripLabel(index)} data-testid={testId && `${testId}-grip-${key}`} />
            </view>
          )
          : <view key={key} role="listitem" className={r.listitem.base}>{row}</view>;
      })}
    </view>
  );
  const rows = density === undefined ? list : <ItemDensityContext.Provider value={density}>{list}</ItemDensityContext.Provider>;
  if (!isWrapped) return rows;
  return (
    <view className={cx(r.group.base, className)}>
      {/* The list is named by the same words, so the heading is not read twice. */}
      {title !== undefined && <text aria-hidden={label === undefined || undefined} className={r.title.base}>{title}</text>}
      {rows}
      {description !== undefined && <text className={r.note.base}>{description}</text>}
      {status}
    </view>
  );
}
