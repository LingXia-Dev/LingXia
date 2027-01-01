import { createContext, cx, elementType, useElement, useContext, useEnv, useId, useLocal, useRef, type Child, type LinkTarget, type Local, type ClickEvent, type JSX } from '@lingxia/view';
import type { ButtonSize } from '../Button/Button';
import type { IconRef } from '../Icon/Icon';
import type { MenuAlignment, MenuCheckboxData, MenuEntry, MenuItemData, MenuItemVariant, MenuPlacement, MenuRadioData } from '../Menu/Menu';
import { menuRecipe as r } from '../Menu/Menu.recipe';
import { liuliText } from '../i18n/text';
import { Glyph } from './Glyph';
import { wired, carriesId } from './trigger';
import { warnOnce } from './warn';
import { useFloatingSheet } from './floatingSheet';

// `span-inline-end` spans from the trigger's start edge toward the inline end, so the menu's start
// edge lines up with the trigger's; logical, so it mirrors in RTL.
const areas = {
  bottom: { start: 'bottom span-inline-end', center: 'bottom', end: 'bottom span-inline-start' },
  top: { start: 'top span-inline-end', center: 'top', end: 'top span-inline-start' },
} as const satisfies Record<MenuPlacement, Record<MenuAlignment, string>>;

/** The rows' height; set by the panel that holds them. */
const MenuSize = createContext<ButtonSize | null>(null);
/** The menu stays open when a row is chosen. */
const KeepOpen = createContext(false);
const MenuGlass = createContext(false);
/** The panel is as round as a sheet, and so are its rows. */
const MenuRound = createContext(false);
/** Closes the menu: for a checkable row that does not keep it open, which the engine leaves open. */
const CloseMenu = createContext<() => void>(() => {});

/**
 * A panel's icon column: whether its rows keep an icon's width at their start, and what its rows found as they
 * drew. A row with an icon marks `found`; the panel reads it once laid out.
 */
interface Column { isShown: boolean; found: { hasIcon: boolean } }
const IconColumn = createContext<Column>({ isShown: false, found: { hasIcon: false } });
/**
 * A panel's column, from its rows: data rows are known at once; rows composed inside Liuli (a ButtonGroup's
 * overflow) tell it as they draw, and it shows one render later, on its first layout. Give `sync` to `onLayout`.
 * `seen` outlives the panel, so a reopened one knows at once.
 */
const iconColumn = (entries: readonly MenuEntry[] | undefined, seen: Local<boolean>) => {
  const found = { hasIcon: false };
  return {
    value: { isShown: hasIcons(entries) || seen.value, found } satisfies Column,
    sync: () => { if (found.hasIcon !== seen.value) seen.set(found.hasIcon); },
  };
};
/** Whether any row of these entries, in a group too, has an icon: a submenu's own rows are its own panel. */
const hasIcons = (entries: readonly MenuEntry[] | undefined): boolean =>
  entries !== undefined && entries.some(entry => {
    if (!('type' in entry)) return entry.icon !== undefined;
    if (entry.type === 'group') return hasIcons(entry.items);
    return entry.type === 'checkbox' && entry.icon !== undefined;
  });
/** A row's lead: its icon, which it tells the panel of, or the icon's space when the panel's rows have icons. */
function Lead({ icon, className }: { icon: IconRef | undefined; className: string }) {
  const column = useContext(IconColumn);
  if (icon !== undefined) {
    column.found.hasIcon = true;
    return <Glyph name={icon} className={className} />;
  }
  return column.isShown ? <view aria-hidden className={r.itemIcon.base} /> : null;
}

/** The submenus that have taken over the panel, outermost first, where there is no room to open one beside its item. */
interface DrillState {
  path: readonly DrilledTo[];
  /** How many submenus hold the rows read here: 0 in the menu itself. */
  depth: number;
  /** Shows the submenus of `path` in the panel; `[]` goes back to the menu. */
  set: (path: readonly DrilledTo[]) => void;
  isCompact: boolean;
  /** The menu's name, which the first back row names as where it goes. */
  parent: string;
}
const Drill = createContext<DrillState | null>(null);
interface DrilledTo { id: string; label: string }
/** A menu's drill state, and its name meanwhile: the submenu's, so a screen reader says where it is. */
const useDrill = (label: string, isCompact: boolean) => {
  const drilled = useLocal<readonly DrilledTo[]>([]);
  const path = drilled.value;
  return {
    state: { path, depth: 0, set: drilled.set, isCompact, parent: label } satisfies DrillState,
    name: path[path.length - 1]?.label ?? label,
    isDrilled: path.length > 0,
    reset: () => drilled.set([]),
    /** Up one level. */
    back: () => drilled.set(path.slice(0, -1)),
  };
};
/** Whether a submenu has replaced this row in the panel. */
const isReplaced = (drill: DrillState | null) => drill !== null && drill.path.length > drill.depth;

interface PanelProps {
  label: string;
  /** The rows as data, drawn only while open; or `rows` composed by the caller (a ButtonGroup's overflow). */
  entries?: readonly MenuEntry[];
  rows?: Child;
  onOpenChange?: (open: boolean) => void;
  header?: Child;
  footer?: Child;
  keepOpen?: boolean;
  glass?: boolean;
  panelClassName?: string;
  testId?: string;
  /** The `data-*` props, for the element that carries the test id. */
  data: Record<string, unknown>;
}

/** The rows' state, around a panel. */
function RowState({ size, drill, column, keepOpen, close, children }: { size: ButtonSize; drill: DrillState; column: Column; keepOpen: boolean; close: () => void; children: JSX.Element }) {
  return (
    <MenuSize.Provider value={size}>
      <KeepOpen.Provider value={keepOpen}>
        <CloseMenu.Provider value={close}>
          <Drill.Provider value={drill}>
            <IconColumn.Provider value={column}>{children}</IconColumn.Provider>
          </Drill.Provider>
        </CloseMenu.Provider>
      </KeepOpen.Provider>
    </MenuSize.Provider>
  );
}

/**
 * What a panel holds, built only while its menu is open: a docked title, the header, the rows and the footer,
 * inside the rows' state. A closed menu is its trigger and an empty popover.
 */
function MenuPanel({ size, drill, seen, title, header, footer, rows, entries, keepOpen = false, glass = false, isRound, scrolls = false, close }: {
  size: ButtonSize;
  drill: DrillState;
  seen: Local<boolean>;
  title?: string;
  header?: Child;
  footer?: Child;
  rows?: Child;
  entries?: readonly MenuEntry[];
  keepOpen?: boolean;
  glass?: boolean;
  isRound: boolean;
  /** The rows scroll when the panel is capped; an anchored popover does that by itself. */
  scrolls?: boolean;
  close: () => void;
}) {
  const column = iconColumn(entries, seen);
  const items = <view onLayout={column.sync} className={r.items.base}>{rows ?? menuRows('Menu', entries ?? [])}</view>;
  return (
    <MenuGlass.Provider value={glass}>
      <MenuRound.Provider value={isRound}>
      <>
      {title !== undefined && <text aria-hidden className={r.title.base}>{title}</text>}
      {header !== undefined && <view className={r.header.base}>{header}</view>}
      <RowState size={size} drill={drill} column={column.value} keepOpen={keepOpen} close={close}>
        {scrolls ? <scroll className={r.items.scroller}>{items}</scroll> : items}
      </RowState>
      {footer !== undefined && <view className={r.footer.base}>{footer}</view>}
      </>
      </MenuRound.Provider>
    </MenuGlass.Provider>
  );
}

/** A menu that opens from its trigger, under or over it. */
export function AnchoredMenu({ trigger, size, open, placement, alignment, label, rows, entries, onOpenChange, header, footer, keepOpen, glass, panelClassName, testId, data }: PanelProps & {
  trigger: Child;
  size: ButtonSize;
  open?: boolean;
  placement: MenuPlacement;
  alignment: MenuAlignment;
}) {
  const id = useId();
  const triggerId = `${id}-trigger`;
  const isCompact = useEnv().sizeClass === 'compact';
  const drill = useDrill(label, isCompact);
  // A header or a footer reaches the panel's edges, which would cut into rounder corners.
  const isRound = isCompact && glass === true && header === undefined && footer === undefined;
  const seen = useLocal(false);
  // Uncontrolled, the menu's own cell holds it open, so a row can close it.
  const own = useLocal(false);
  const close = () => { drill.reset(); own.set(false); onOpenChange?.(false); };
  return (
    <>
      {wired({ wiring: { popoverTarget: id, id: triggerId }, 'data-testid': testId, ...data, children: trigger })}
      <popover
        id={id}
        role="menu"
        aria-label={drill.name}
        {...(open === undefined ? { bind: own } : { open })}
        // Opened from code it has no invoker to sit against, so it names its trigger.
        anchor={open !== undefined && carriesId(trigger) ? triggerId : undefined}
        // A menu that closes forgets which submenu it was showing.
        onOpenChange={next => { if (!next) drill.reset(); onOpenChange?.(next); }}
        // Escape or back inside a submenu that took the panel goes up one level; from the top it closes the menu.
        onCloseRequest={event => { if (drill.isDrilled) { event.preventDefault(); drill.back(); } }}
        data-testid={testId && `${testId}-panel`}
        style={{ positionArea: areas[placement][alignment] }}
        className={cx(r.menu.base, r.menu.panel, glass && r.menu.glass, isRound && r.menu.round, r.menu.offset[placement], glass && r.menu.reveal, isCompact && r.menu.drill, panelClassName)}
      >
        <MenuPanel size={size} drill={drill.state} seen={seen} header={header} footer={footer} rows={rows} entries={entries} keepOpen={keepOpen} glass={glass} isRound={isRound} close={close} />
      </popover>
    </>
  );
}

type Ask = { x: number; y: number; source: 'touch' | 'mouse' | 'keyboard' };

/** A menu asked for on its target: at the point from a mouse or the keyboard, docked to the bottom edge from a finger. */
export function PointMenu({ target, disabled, className, label, entries, onOpenChange, header, footer, keepOpen, glass, panelClassName, testId, data }: Omit<PanelProps, 'rows' | 'entries'> & {
  entries: readonly MenuEntry[];
  target: Child;
  disabled: boolean;
  className?: string;
}) {
  const id = useId();
  const ask = useLocal<Ask | null>(null);
  // The last ask outlives the menu: while it closes it keeps its form and its place.
  const shown = useLocal<Ask | null>(null);
  const env = useEnv();
  const at = ask.value ?? shown.value;
  const isDocked = at?.source === 'touch';
  // From a finger the sheet has no room beside a row: a submenu takes its place.
  const inset = useFloatingSheet(isDocked && glass === true, 8);
  const drill = useDrill(label, isDocked);
  const seen = useLocal(false);
  const close = () => { ask.set(null); drill.reset(); onOpenChange?.(false); };
  // At a point: opening toward the inline end (leftward in RTL), upward in the lower part of the page, and kept
  // inside it by the menu's measured size (its 192 pt minimum width until measured).
  const box = useElement();
  const { width, height } = box.box ?? { width: 192, height: 0 };
  const isUpward = at !== null && at.y > env.viewport.height * 0.6;
  const fromStart = at === null ? 0 : env.direction === 'rtl' ? env.viewport.width - at.x : at.x;
  const place = at === null || isDocked
    ? undefined
    : {
        insetInlineStart: Math.max(8, Math.min(fromStart, env.viewport.width - width)),
        maxHeight: env.viewport.height - 16,
        [isUpward ? 'bottom' : 'top']: Math.max(8, Math.min(isUpward ? env.viewport.height - at.y : at.y, env.viewport.height - height - 8)),
      };
  return (
    <>
      <view onContextMenu={disabled ? undefined : event => { const next = { x: event.pageX, y: event.pageY, source: event.source }; if (ask.value === null) onOpenChange?.(true); shown.set(next); ask.set(next); }} data-testid={testId} {...data} className={cx(r.target.base, className)}>
        {target}
      </view>
      <popover
        id={id}
        role="menu"
        aria-label={drill.name}
        open={ask.value !== null}
        // A menu that closes forgets which submenu it was showing; Escape or back inside one goes up a level.
        onOpenChange={open => { if (!open) close(); }}
        onCloseRequest={event => { if (drill.isDrilled) { event.preventDefault(); drill.back(); } }}
        data-testid={testId && `${testId}-panel`}
        ref={box}
        style={inset ?? place}
        className={cx(r.menu.base, isDocked ? r.menu[inset ? 'inset' : 'docked'] : cx(r.menu.panel, r.menu.point, r.menu.from[isUpward ? 'above' : 'below']), glass && r.menu.glass, panelClassName)}
      >
        <MenuPanel size={isDocked ? 'lg' : 'md'} drill={drill.state} seen={seen} title={isDocked ? label : undefined} header={header} footer={footer} entries={entries} keepOpen={keepOpen} glass={glass} isRound={inset !== undefined} scrolls close={close} />
      </popover>
    </>
  );
}

/**
 * Menu entries a list makes for each item with a callback, made steady: each handler is a stand-in
 * that calls the newest one, so a row whose entries say the same is reused although an inline
 * callback made new functions. `keys` are the items shown; the others' stand-ins are forgotten.
 */
export function useSteadyEntries(keys: readonly string[]) {
  const newest = useRef(new Map<string, readonly MenuEntry[]>());
  const standIns = useRef(new Map<string, (...args: never[]) => unknown>());
  const shown = new Set(keys);
  for (const key of newest.current.keys()) if (!shown.has(key)) newest.current.delete(key);
  for (const at of standIns.current.keys()) if (!shown.has(at.slice(0, at.indexOf('\u0000')))) standIns.current.delete(at);
  const steady = (key: string, value: unknown, path: readonly (string | number)[]): unknown => {
    if (typeof value === 'function') {
      const at = `${key}\u0000${path.join('\u0000')}`;
      let call = standIns.current.get(at);
      if (!call) {
        call = (...args: never[]) => {
          let target: unknown = newest.current.get(key);
          for (const step of path) target = (target as Record<string | number, unknown> | undefined)?.[step];
          return typeof target === 'function' ? (target as (...args: never[]) => unknown)(...args) : undefined;
        };
        standIns.current.set(at, call);
      }
      return call;
    }
    if (Array.isArray(value)) return value.map((item, index) => steady(key, item, [...path, index]));
    // Plain data only: an element (a row's endContent) keeps its identity.
    if (value !== null && typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype && elementType(value as Child) === undefined)
      return Object.fromEntries(Object.entries(value).map(([field, item]) => [field, steady(key, item, [...path, field])]));
    return value;
  };
  return (key: string, entries: readonly MenuEntry[]) => {
    newest.current.set(key, entries);
    return steady(key, entries, []) as readonly MenuEntry[];
  };
}

/** A menu's rows from its entries. */
export function menuRows(owner: string, entries: readonly MenuEntry[]): Child[] {
  const keys = keysOf(owner, entries);
  return entries.map((entry, index) => entryRow(owner, entry, keys[index] ?? `#${index}`));
}

/** Each row's key: its `id`, or its place. A repeated id is told about and the repeat falls back to its place, so it never takes the first's focus. */
function keysOf(owner: string, entries: readonly MenuEntry[]): string[] {
  const seen = new Set<string>();
  return entries.map((entry, index) => {
    const id = 'id' in entry ? entry.id : undefined;
    if (id === undefined) return `#${index}`;
    if (seen.has(id)) {
      warnOnce(`${owner}: two rows have the id "${id}"; an id names one row`);
      return `#${index}`;
    }
    seen.add(id);
    return id;
  });
}

function entryRow(owner: string, entry: MenuEntry, key: string): Child {
  if (!('type' in entry)) return itemRow(owner, entry, key);
  switch (entry.type) {
    case 'divider': return <DividerRow key={key} />;
    case 'group': return <GroupRow key={key} label={entry.label}>{menuRows(owner, entry.items)}</GroupRow>;
    case 'checkbox': return <CheckboxRow key={key} {...entry} />;
    case 'radio': return <RadioRows key={key} {...entry} />;
  }
}

function itemRow(owner: string, item: MenuItemData, key: string): Child {
  if (item.items !== undefined) {
    return (
      <SubmenuRow key={key} label={item.label} icon={item.icon} disabled={item.disabled} entries={item.items} testId={item['data-testid']}>
        {menuRows(owner, item.items)}
      </SubmenuRow>
    );
  }
  const shared = { label: item.label, description: item.description, icon: item.icon, endContent: item.endContent, disabled: item.disabled, variant: item.variant, testId: item['data-testid'] };
  if (item.to !== undefined) return <ActionRow key={key} {...shared} to={item.to} />;
  return <ActionRow key={key} {...shared} onClick={item.onClick!} keepOpen={item.keepOpen} />;
}

/** Refuses a malformed row while the menu is still closed, so a wrong row fails where it is written, not when opened. */
export function checkEntries(owner: string, entries: readonly MenuEntry[]): void {
  for (const entry of entries) {
    if ('type' in entry) {
      if (entry.type === 'group') checkEntries(owner, entry.items);
      continue;
    }
    if (entry.items !== undefined) { checkEntries(owner, entry.items); continue; }
    if (entry.to !== undefined) {
      if (entry.onClick !== undefined) throw Error(`${owner}: "${entry.label}" takes onClick or to, not both`);
      if (entry.keepOpen) throw Error(`${owner}: "${entry.label}" goes to a page, which closes the menu; keepOpen is for onClick`);
    } else if (entry.onClick === undefined) throw Error(`${owner}: "${entry.label}" needs onClick, to or items`);
  }
}

/** One action row, or with `to` a way to a page. Also what a ButtonGroup's overflowed Button draws. */
export function ActionRow(props: {
  label: string;
  description?: string;
  icon?: IconRef;
  endContent?: Child;
  disabled?: boolean;
  variant?: MenuItemVariant;
  testId?: string;
  data?: Record<string, unknown>;
} & ({ to: LinkTarget; onClick?: never; keepOpen?: never } | { to?: never; onClick: (event: ClickEvent) => void; keepOpen?: boolean })) {
  const { label, description, icon, endContent, disabled = false, variant = 'default', testId, data } = props;
  const size = useContext(MenuSize);
  const isRound = useContext(MenuRound);
  const drill = useContext(Drill);
  const menuKeepsOpen = useContext(KeepOpen);
  const descriptionId = `${useId()}-description`;
  if (size === null) throw Error(`"${label}": a menu row outside a Menu`);
  if (isReplaced(drill)) return null;
  const content = (
    <>
      <Lead icon={icon} className={cx(r.itemIcon.base, r.itemIcon.variant[variant])} />
      <view className={r.itemText.base}>
        <text className={cx(r.itemLabel.base, r.itemLabel.variant[variant])}>{label}</text>
        {description !== undefined && <text id={descriptionId} className={r.itemDescription.base}>{description}</text>}
      </view>
      {endContent !== undefined && <view aria-hidden className={r.itemEnd.base}>{endContent}</view>}
    </>
  );
  const shared = {
    role: 'menuitem',
    'aria-label': label,
    'aria-describedby': description !== undefined ? descriptionId : undefined,
    disabled: disabled,
    'data-testid': testId,
    ...data,
    className: cx(r.item.base, r.item.size[size], isRound && r.item.round),
  } as const;
  // A link row takes no press of its own: the engine closes a menu when one of its items is chosen.
  if (props.to !== undefined) return <button {...shared} to={props.to}>{content}</button>;
  if (props.keepOpen ?? menuKeepsOpen) return <button {...shared} keepOpen onClick={props.onClick}>{content}</button>;
  return <button {...shared} onClick={props.onClick}>{content}</button>;
}

/** A checkbox row; also what a ButtonGroup's overflowed ToggleButton draws. */
export function CheckboxRow({ label, description, icon, value: isChecked, indeterminate = false, onChange, keepOpen = true, disabled = false, 'data-testid': testId }: MenuCheckboxData) {
  const isMixed = indeterminate && !isChecked;
  return (
    <CheckableRow role="menuitemcheckbox" label={label} description={description} icon={icon} isChecked={isChecked} isMixed={isMixed} disabled={disabled} keepOpen={keepOpen}
      onClick={() => onChange(isMixed || !isChecked)} testId={testId} />
  );
}

function RadioRows({ label, value, onChange, keepOpen = true, options }: MenuRadioData) {
  if (isReplaced(useContext(Drill))) return null;
  return (
    <view role="group" aria-label={label} className={r.radioGroup.base}>
      {options.map(option => (
        <CheckableRow key={option.value} role="menuitemradio" label={option.label} description={option.description} isChecked={value === option.value} disabled={option.disabled ?? false} keepOpen={keepOpen}
          onClick={() => { if (value !== option.value) onChange(option.value); }} testId={option['data-testid']} />
      ))}
    </view>
  );
}

/** A checkbox or radio row, checked at its end; unless `keepOpen` is off it keeps the menu open so the change can be seen. */
function CheckableRow(props: {
  role: 'menuitemcheckbox' | 'menuitemradio';
  label: string;
  description: string | undefined;
  icon?: IconRef;
  isChecked: boolean;
  isMixed?: boolean;
  disabled: boolean;
  keepOpen: boolean;
  onClick: () => void;
  testId: string | undefined;
}) {
  const size = useContext(MenuSize)!;
  const isRound = useContext(MenuRound);
  const drill = useContext(Drill);
  const close = useContext(CloseMenu);
  const descriptionId = `${useId()}-description`;
  if (isReplaced(drill)) return null;
  return (
    <button
      role={props.role}
      aria-checked={props.isMixed ? 'mixed' : props.isChecked}
      aria-label={props.label}
      aria-describedby={props.description !== undefined ? descriptionId : undefined}
      disabled={props.disabled}
      onClick={props.keepOpen ? props.onClick : () => { props.onClick(); close(); }}
      data-testid={props.testId}
      className={cx(r.item.base, r.item.size[size], isRound && r.item.round)}
    >
      <Lead icon={props.icon} className={cx(r.itemIcon.base, r.itemIcon.variant.default)} />
      <view className={r.itemText.base}>
        <text className={r.itemLabel.base}>{props.label}</text>
        {props.description !== undefined && <text id={descriptionId} className={r.itemDescription.base}>{props.description}</text>}
      </view>
      {props.isChecked && <Glyph name="check" weight={2.5} className={r.itemCheck.base} />}
      {props.isMixed && <Glyph name="remove" weight={2.5} className={r.itemDash.base} />}
    </button>
  );
}

function GroupRow({ label, children }: { label: string; children: Child }) {
  // Replaced, it keeps its box and passes its rows on: one may be the submenu that took the panel.
  const isShown = !isReplaced(useContext(Drill));
  return (
    <view role={isShown ? 'group' : undefined} aria-label={isShown ? label : undefined} className={r.group.base}>
      {isShown && <text aria-hidden className={r.groupLabel.base}>{label}</text>}
      {children}
    </view>
  );
}

/** A row that opens a second menu at its side or, with no room there, takes the panel under a row back. */
function SubmenuRow({ label, icon, children, entries, disabled = false, testId }: {
  label: string;
  icon?: IconRef;
  children: Child;
  entries: readonly MenuEntry[];
  disabled?: boolean;
  testId?: string;
}) {
  const size = useContext(MenuSize)!;
  const isRound = useContext(MenuRound);
  const drill = useContext(Drill);
  const id = useId();
  const column = iconColumn(entries, useLocal(false));
  const row = (
    <>
      <Lead icon={icon} className={cx(r.itemIcon.base, r.itemIcon.variant.default)} />
      <view className={r.itemText.base}>
        <text className={r.itemLabel.base}>{label}</text>
      </view>
      <Glyph name="chevron-end" className={r.submenuChevron.base} />
    </>
  );
  if (drill?.isCompact) {
    const { path, depth } = drill;
    const inner = { ...drill, depth: depth + 1 };
    if (path[depth]?.id === id) {
      // A submenu of this one has the panel: only its way down is drawn, in the same boxes, so the rows keep their ids.
      const isShown = path.length === depth + 1;
      const back = liuliText('@liuli.backTo', { parent: path[depth - 1]?.label ?? drill.parent });
      return (
        <>
          {isShown && (
            <button key="back" role="menuitem" keepOpen aria-label={back} aria-expanded onClick={() => drill.set(path.slice(0, depth))} data-testid={testId && `${testId}-back`} className={cx(r.item.base, r.item.size[size], isRound && r.item.round, r.back.base)}>
              <Glyph name="chevron-start" className={r.submenuChevron.base} />
              <text className={r.back.label}>{back}</text>
            </button>
          )}
          {isShown && <view key="divider" aria-hidden className={r.divider.base} />}
          <Drill.Provider key="items" value={inner}>
            <IconColumn.Provider value={column.value}>
              <view onLayout={column.sync} role={isShown ? 'group' : undefined} aria-label={isShown ? label : undefined} data-testid={testId && isShown ? `${testId}-panel` : undefined} className={r.group.base}>{children}</view>
            </IconColumn.Provider>
          </Drill.Provider>
        </>
      );
    }
    if (isReplaced(drill)) return null;
    // A menu item that keeps its menu open, so the arrow keys reach it like any other row.
    return (
      <button role="menuitem" keepOpen aria-label={label} aria-expanded={false} disabled={disabled} onClick={() => drill.set([...path.slice(0, depth), { id, label }])} data-testid={testId} className={cx(r.item.base, r.item.size[size], isRound && r.item.round)}>
        {row}
      </button>
    );
  }
  return (
    <>
      <button role="menuitem" popoverTarget={id} aria-label={label} disabled={disabled} data-testid={testId} className={cx(r.item.base, r.item.size[size], isRound && r.item.round)}>
        {row}
      </button>
      <IconColumn.Provider value={column.value}>
        <popover
        onLayout={column.sync}
        id={id}
        role="menu"
        aria-label={label}
        data-testid={testId && `${testId}-panel`}
        // Beside the item, tops lined up; it flips to the other side, or drops below, for room.
        style={{ positionArea: 'inline-end span-block-end' }}
        className={cx(r.menu.base, r.menu.panel, useContext(MenuGlass) && r.menu.glass, r.menu.side)}
      >
          {children}
        </popover>
      </IconColumn.Provider>
    </>
  );
}

/** A hairline between groups of rows; hidden from assistive tech. */
export function DividerRow() {
  if (isReplaced(useContext(Drill))) return null;
  return <view aria-hidden className={r.divider.base} />;
}
