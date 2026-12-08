import { cx, reveal, useId, useLocal, useRef, type Child, type Local } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import { Glyph } from '../internal/Glyph';
import { navListRecipe as r } from './NavList.recipe';
import { dataOf } from '../internal/data';

export interface NavListItem {
  /** What `value` and `onChange` carry: a page, a mailbox, a project. */
  value: string;
  /** The row's text and accessible name. */
  label: string;
  /** An icon by name from the set, or a definition, before the label; hidden from assistive tech. */
  icon?: IconRef;
  /** A short count or value at the end, such as unread messages; read after the label. */
  endText?: string;
  /** @default false */
  isDisabled?: boolean;
}

export interface NavListSection {
  /** Keys the section's open or closed state. */
  id: string;
  /** A heading that opens and closes the section; a section without one is always open. */
  title?: string;
  items: readonly NavListItem[];
}

export type NavListBinding =
  | {
      /** A View-local cell the control reads and writes; use it or `value` with `onChange`. */
      bind: Local<string | null>;
      value?: never;
      onChange?: never;
    }
  | {
      bind?: never;
      /** The current row's value, or `null` when none is current. */
      value: string | null;
      /** Runs with the value of a row chosen by a tap, a click or Enter. */
      onChange: (value: string) => void;
    };

export type NavListProps = NavListBinding & {
  /** Names the list for assistive tech: "Mailboxes", "Components". */
  label: string;
  /** The rows, in sections. */
  sections: readonly NavListSection[];
  /** The ids of the open sections, to hold them outside; pass `onOpenSectionsChange` with it. */
  openSections?: readonly string[];
  /** Runs with the open sections' ids after a heading is pressed; a section opened for the current row is among them. */
  onOpenSectionsChange?: (ids: readonly string[]) => void;
  /** Sections open at first, by id, when `openSections` is not given. @default every section */
  defaultOpenSections?: readonly string[];
  /**
   * A rail: each row is its icon alone, named by its label, which shows beside it on hover and keyboard
   * focus; a count sits on the icon and section headings become hairlines, every section open. @default false
   */
  isRail?: boolean;
  /** Above the rows, staying put while they scroll: a workspace switcher, a search. */
  header?: Child;
  /** Under the rows, staying put while they scroll: the signed-in person, settings. */
  footer?: Child;
  /** On the outermost box: the list, or the column holding the header, the rows and the footer. */
  className?: string;
  /** On the list; each row gets `<testid>-<value>`, its hint (a rail's, or a cut label's) `<testid>-<value>-hint`, each section heading `<testid>-section-<id>`. */
  'data-testid'?: string;
};

/**
 * A sidebar's list of places, read as a tree: one Tab stop, the arrows move between rows and Home and
 * End go to the ends; a section heading opens and closes its rows, and the current row sits on an
 * accent wash.
 */
export function NavList({ label, sections, bind, value: own, onChange: ownChange, openSections, onOpenSectionsChange, defaultOpenSections, isRail = false, header, footer, className, 'data-testid': testId, ...attributes }: NavListProps) {
  const value = bind ? bind.value : own;
  const onChange = (next: string) => bind ? bind.set(next) : ownChange?.(next);
  const closed = useLocal<readonly string[]>(defaultOpenSections === undefined ? [] : sections.filter(section => !defaultOpenSections.includes(section.id)).map(section => section.id));
  const baseId = useId();
  const rowId = (row: string) => `${baseId}-${row}`;
  const isHeldOpen = (section: NavListSection) => openSections ? openSections.includes(section.id) : !closed.value.includes(section.id);
  // A current row that moves into a closed section opens it, so the row is never hidden; the person can close it again.
  const seen = useRef({ value, opened: new Set<string>() });
  if (value !== seen.current.value) {
    seen.current.value = value;
    const holder = sections.find(section => section.title !== undefined && section.items.some(item => item.value === value));
    if (holder && !isHeldOpen(holder)) seen.current.opened.add(holder.id);
  }
  // A rail has no headings to open a section with, so every section shows.
  const isOpenSection = (section: NavListSection) => isRail || section.title === undefined || seen.current.opened.has(section.id) || isHeldOpen(section);
  const isShown = value !== null && sections.some(section => isOpenSection(section) && section.items.some(item => item.value === value));
  const toggle = (id: string) => {
    const titled = sections.filter(section => section.title !== undefined);
    const next = titled.filter(section => (section.id === id) !== isOpenSection(section)).map(section => section.id);
    seen.current.opened = new Set();
    if (!openSections) closed.set(titled.filter(section => !next.includes(section.id)).map(section => section.id));
    onOpenSectionsChange?.(next);
  };
  const hasSlots = header !== undefined || footer !== undefined;
  const tree = (
    <view role="tree" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, isRail && r.root.rail, !hasSlots && className)}>
      {sections.flatMap((section, index) => {
        const isOpen = isOpenSection(section);
        const level = section.title === undefined || isRail ? 1 : 2;
        if (isRail) {
          const rule = index === 0 ? [] : [<view key={`rule-${section.id}`} aria-hidden className={r.rule.base} />];
          return [...rule, ...section.items.flatMap(item => railRow(item))];
        }
        const heading = section.title === undefined ? [] : [
          <button
            key={`section-${section.id}`}
            role="treeitem"
            aria-level={1}
            aria-expanded={isOpen}
            onClick={() => toggle(section.id)}
            data-testid={testId && `${testId}-section-${section.id}`}
            className={r.group.base}
          >
            <text className={r.groupLabel.base}>{section.title}</text>
            <Glyph name="chevron-down" className={cx(r.groupChevron.base, !isOpen && r.groupChevron.closed)} />
          </button>,
        ];
        const rows = !isOpen ? [] : section.items.map(item => (
          <NavRow key={item.value} item={item} id={rowId(item.value)} level={level} isSelected={item.value === value} onChange={onChange}
            testId={testId && `${testId}-${item.value}`} />
        ));
        return [...heading, ...rows];
      })}
      {/* A new mark for each current row: its first layout is the moment to bring that row into view,
          at launch and whenever the row is chosen from outside the list. */}
      {isShown && <view key={`current-${value}`} aria-hidden onLayout={() => reveal(rowId(value))} data-testid={testId && `${testId}-reveal`} className={r.current.base} />}
    </view>
  );
  if (!hasSlots) return tree;
  return (
    <view className={cx(r.frame.base, className)}>
      {header !== undefined && <view className={cx(r.header.base, isRail && r.header.rail)}>{header}</view>}
      <scroll className={r.body.base}>{tree}</scroll>
      {footer !== undefined && <view className={cx(r.footer.base, isRail && r.footer.rail)}>{footer}</view>}
    </view>
  );

  // The row as a square mark: the icon, or the label's first letter where there is none.
  function railRow(item: NavListItem) {
    const isSelected = item.value === value;
    const id = rowId(item.value);
    return [
        <button
          key={item.value}
          role="treeitem"
          id={id}
          aria-level={1}
          aria-selected={isSelected}
          aria-current={isSelected ? 'page' : undefined}
          aria-label={item.label}
          aria-describedby={item.endText === undefined ? undefined : `${id}-end`}
          interestFor={`${id}-hint`}
          disabled={item.isDisabled}
          onClick={() => onChange(item.value)}
          data-testid={testId && `${testId}-${item.value}`}
          className={cx(r.item.base, r.item.rail, isSelected ? r.item.selected : r.item.idle)}
        >
          {item.icon !== undefined
            ? <Glyph name={item.icon} side={20} className={cx(r.icon.base, isSelected && r.icon.selected)} />
            : <text aria-hidden className={cx(r.initial.base, isSelected && r.label.selected)}>{Array.from(item.label)[0] ?? ''}</text>}
          {item.endText !== undefined && (
            <view className={r.pill.base}><text id={`${id}-end`} className={r.pill.label}>{item.endText}</text></view>
          )}
        </button>,
        <popover key={`${item.value}-hint`} id={`${id}-hint`} mode="hint" style={{ positionArea: 'inline-end' }} data-testid={testId && `${testId}-${item.value}-hint`} className={r.hint.base}>
          <text aria-hidden className={r.hint.text}>{item.label}</text>
        </popover>,
    ];
  }
}

/** A full row; a label cut short shows whole in a hint beside the row. */
function NavRow({ item, id, level, isSelected, onChange, testId }: {
  item: NavListItem; id: string; level: number; isSelected: boolean; onChange: (value: string) => void; testId?: string;
}) {
  // Only whether the label is cut: a sidebar resized by a drag re-renders no row until one flips.
  const isCut = useLocal(false);
  return <>
    <button
      role="treeitem"
      id={id}
      aria-level={level}
      aria-selected={isSelected}
      aria-current={isSelected ? 'page' : undefined}
      // The label is the row's name; the count follows it as the description.
      aria-label={item.endText === undefined ? undefined : item.label}
      aria-describedby={item.endText === undefined ? undefined : `${id}-end`}
      interestFor={isCut.value ? `${id}-hint` : undefined}
      disabled={item.isDisabled}
      onClick={() => onChange(item.value)}
      data-testid={testId}
      className={cx(r.item.base, isSelected ? r.item.selected : r.item.idle)}
    >
      {item.icon !== undefined && <Glyph name={item.icon} side={20} className={cx(r.icon.base, isSelected && r.icon.selected)} />}
      <text onLayout={size => { if (size.truncated !== isCut.value) isCut.set(size.truncated); }} className={cx(r.label.base, isSelected && r.label.selected)}>{item.label}</text>
      {item.endText !== undefined && <text id={`${id}-end`} className={r.end.base}>{item.endText}</text>}
    </button>
    {isCut.value && (
      <popover id={`${id}-hint`} mode="hint" style={{ positionArea: 'inline-end' }} data-testid={testId && `${testId}-hint`} className={r.hint.base}>
        <text aria-hidden className={r.hint.text}>{item.label}</text>
      </popover>
    )}
  </>;
}
