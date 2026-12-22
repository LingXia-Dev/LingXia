import { cx, useEditor, useEnv, useLocal, useRef, type JSX, type PasteEvent } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { TextInput } from '@liulidesign/core/TextInput';
import { Icon } from '@liulidesign/core/Icon';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { IconButton } from '@liulidesign/core/IconButton';
import { inlineLength, newBlockId, paragraph, plainText, tableColumnCount } from '../schema/helpers';
import { formatAllows } from '../schema/index';
import { normalizeInlines } from '../schema/validate';
import type {
  AnyJinshuOp,
  AudioBlock,
  CalloutBlock,
  CalloutTone,
  CodeBlock,
  ColumnsBlock,
  DetailsBlock,
  FileBlock,
  ImageBlock,
  ImageSize,
  Inline,
  InlineAtom,
  JinshuBlock,
  JinshuFormat,
  ListBlock,
  ListItem,
  ListStyle,
  MathBlock,
  ParagraphBlock,
  QuoteBlock,
  TableAlign,
  TableBlock,
  VideoBlock,
} from '../schema/types';
import { renderEditorRuns, renderInlineRuns } from '../internal/InlineRuns';
import { CodeFrame, CodeLineNumbers, TableFrame, tableColumnFlex } from '../internal/Blocks';
import { MathFormulaView } from '../internal/MathView';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import { jinshuText } from '../i18n/text';
import { blockElementId } from '../nav';
import { blockEditorsRecipe as b } from './BlockEditors.recipe';
import { jinshuEditorRecipe } from './JinshuEditor.recipe';
import {
  SHORTHAND_MARKS,
  atomsIn,
  changedSpan,
  markSpanAt,
  sourceMarks,
  splitAt,
  toggleMarkAt,
  inlinesToShorthand as toShorthand,
  shorthandToInlines as fromShorthand,
  type TextRange,
} from './inlineMarkdown';

const m = jinshuEditorRecipe.mathEditor;
const sel = jinshuEditorRecipe.selectionBar;

const TICK_PATH = [
  { d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' },
] as const;

export interface InlineFieldHandle {
  readonly id: string;
  readonly inHeading: boolean;
  readonly text: () => string;
  readonly range: () => TextRange;
  readonly place: (text: string, range: TextRange) => void;
  readonly focus: () => void;
}

export interface BlockEditorCallbacks {
  /** Scopes block element IDs so in-page `#id` links and `nav.scrollTo` find edited blocks. */
  readonly idScope?: string;
  /** The editor's test id, under which the block editors' own test ids hang. */
  readonly testScope?: string;
  /** The document's file format: fields it cannot hold are not offered, and shorthand follows its dialect. */
  readonly format?: JinshuFormat;
  /** `base` is the revision the edit was made against; the latest when absent. */
  readonly dispatchOps: (ops: readonly AnyJinshuOp[], base?: number) => string | false | undefined | void;
  /** The document revision this render shows: an editor opening a field keeps it as the base of what it writes. */
  readonly revision?: number;
  /** Reads the latest document revision on demand without breaking `cb` object memoisation across edits. */
  readonly getRevision?: () => number | undefined;
  readonly onFocusBlock: (blockId: string) => void;
  readonly onBlurBlock: (blockId?: string) => void;
  /** Opens paragraph `blockId`, once a batch has made it, holding `text` (empty by default) with the caret at `caret` (its start). */
  readonly onEditParagraph?: (blockId: string, text?: string, caret?: number) => void;
  /** A block a line-start rule just made from the paragraph being typed: its editor opens holding `text`, a list at `item` (its first by default). */
  readonly opening?: { readonly id: string; readonly text: string; readonly item?: string };
  /** An editor holding a field open hands over how to save and close it, and `null` once closed: a toolbar insert closes it first. */
  readonly holdOpen?: (blockId: string, close: (() => void) | null, save?: () => void) => void;
  /** A columns block hands over how to open one of its text children, for Enter on the selected block; `null` once gone. */
  readonly holdEntry?: (blockId: string, enter: ((childId: string) => void) | null) => void;
  /**
   * On a phone, a columns block hands over its bar for the open child while one is open, and `null`
   * otherwise: it rides in the keyboard bar instead of over the block, where it would cover the block above.
   */
  readonly holdDockBar?: (blockId: string, bar: (() => JSX.Element | null) | null) => void;
  /** Registers an open inline text field inside a nested block (e.g. columns) so the bottom format bar can act on it. */
  readonly holdInline?: (handle: InlineFieldHandle | null) => void;
  /** Updates caret marks in the bottom format bar when a nested inline text field moves its selection. */
  readonly onInlineSelection?: (id: string, text: string, range: TextRange) => void;
  /** Opens the link popover for the active nested inline text field (e.g. `Mod+K` inside a column). */
  readonly onOpenLink?: () => void;
  /** Handles rich HTML or multi-block Markdown paste inside a column's open text field. */
  readonly onPasteInColumn?: (
    child: JinshuBlock,
    currentText: string,
    event: PasteEvent,
    handlers: {
      readonly place: (text: string, range: TextRange) => void;
      readonly open: (id: string, text: string, caret: number) => void;
      readonly close: () => void;
    },
  ) => void;
  /** The person typed in a field whose text is not in the document yet. */
  readonly onTyping?: () => void;
  /** Selects a block, nested or not, as a tap on media does: its bar shows. */
  readonly onSelectBlock?: (blockId: string) => void;
}

const isMediaKind = (type: string): type is 'image' | 'video' | 'audio' | 'file' => type === 'image' || type === 'video' || type === 'audio' || type === 'file';

/** One level of a nested block's selection: the selected one has no `onSelect`. */
export interface SelectionLevel {
  readonly type: string;
  readonly onSelect?: () => void;
}

/** A nested block's bar leads with its two levels, the block around it and the block itself; the one not selected switches to it. */
export function SelectionPath({ levels }: { readonly levels: readonly SelectionLevel[] }) {
  return (
    <view role="list" aria-label={jinshuText('@jinshu.editor.selection.level')} className={sel.path}>
      {levels.map((level, index) => {
        const name = jinshuText('@jinshu.blockType', { type: level.type });
        return (
          <view key={level.type + index} role="listitem" className={sel.path}>
            {index > 0 && <Icon name="chevron-end" size="sm" className={sel.pathSep} />}
            {level.onSelect ? (
              <button aria-label={jinshuText('@jinshu.editor.selection.selectLevel', { type: name })} onClick={level.onSelect} className={sel.pathWay}>
                <text className={sel.pathName}>{name}</text>
              </button>
            ) : (
              <text aria-current="location" className={sel.pathCurrent}>{name}</text>
            )}
          </view>
        );
      })}
    </view>
  );
}

const elemId = (cb: BlockEditorCallbacks, id: string): string | undefined => (cb.idScope ? blockElementId(cb.idScope, id) : undefined);
const currentRevision = (cb: BlockEditorCallbacks): number | undefined => (cb.getRevision ? cb.getRevision() : cb.revision);

/** The text a just-made block opens with, when `block` is it. */
const openingText = (cb: BlockEditorCallbacks, id: string): string | undefined => (cb.opening?.id === id ? cb.opening.text : undefined);

const dialectOf = (format: JinshuFormat | undefined) => ({ dialect: format === 'markdown' ? 'markdown' : 'jinshu' } as const);

/** Shorthand in the dialect of the document's format. */
function inlinesToShorthand(runs: readonly Inline[], format: JinshuFormat | undefined): string {
  return toShorthand(runs, dialectOf(format));
}

function shorthandToInlines(
  text: string,
  format: JinshuFormat | undefined,
  options: { readonly inHeading?: boolean; readonly existingAtoms?: readonly InlineAtom[] },
): Inline[] {
  return fromShorthand(text, { ...options, ...dialectOf(format) });
}

/** An open field's marks in the read view's classes, each mark's shorthand shown while the caret touches it. */
const fieldRuns = (text: string, cb: BlockEditorCallbacks, runs: readonly Inline[] | undefined, inHeading = false) =>
  renderEditorRuns(sourceMarks(text, dialectOf(cb.format).dialect, { existingAtoms: atomsIn(runs) }), { inHeading });

/** Whether the document's format holds `field` on a block of `type`. */
const holds = (cb: BlockEditorCallbacks, type: string, field: string) => formatAllows(cb.format ?? 'json', { block: type, field });

// ---------------------------------------------------------------------------
// Container bodies: every paragraph child is editable, blank line = new paragraph
// ---------------------------------------------------------------------------

function isTextChild(b: JinshuBlock): b is ParagraphBlock {
  return b.type === 'paragraph';
}

/** Paragraph children joined by blank lines; non-paragraph children are kept as-is and counted. */
function containerBodyText(blocks: readonly JinshuBlock[], format: JinshuFormat | undefined): { text: string; kept: number } {
  const paras = blocks.filter(isTextChild);
  return { text: paras.map(p => inlinesToShorthand(p.runs, format)).join('\n\n'), kept: blocks.length - paras.length };
}

/** Rebuilds container children: paragraphs from blank-line-separated text (ids reused in order), other children kept in place. */
function rebuildContainerBody(blocks: readonly JinshuBlock[], text: string, format: JinshuFormat | undefined): JinshuBlock[] {
  const parts = text
    .replace(/\r\n?/g, '\n')
    .split(/\n{2,}/)
    .map(s => s.replace(/^\n+|\n+$/g, ''))
    .filter(s => s.length > 0);
  const oldParas = blocks.filter(isTextChild);
  const existingAtoms = oldParas.flatMap(p => atomsIn(p.runs));
  const effectiveParts = parts.length > 0 ? parts : oldParas.length < blocks.length ? [] : [''];
  const newParas: JinshuBlock[] = effectiveParts.map((part, idx) =>
    paragraph(shorthandToInlines(part, format, { existingAtoms }), { id: oldParas[idx]?.id ?? newBlockId('p') }),
  );
  // Paragraphs take the slots of the old paragraphs; extra ones follow the last slot; others keep their order.
  const out: JinshuBlock[] = [];
  let used = 0;
  let lastParaSlot = -1;
  blocks.forEach(b => {
    if (isTextChild(b)) {
      if (used < newParas.length) out.push(newParas[used++]);
      lastParaSlot = out.length;
    } else {
      out.push(b);
    }
  });
  if (used < newParas.length) {
    const rest = newParas.slice(used);
    if (lastParaSlot < 0) out.unshift(...rest);
    else out.splice(lastParaSlot, 0, ...rest);
  }
  return out;
}

function KeptChildrenNote({ count }: { readonly count: number }) {
  if (count === 0) return null;
  return <text className={b.keptNote}>{jinshuText('@jinshu.editor.block.keptChildren', { count })}</text>;
}

// ---------------------------------------------------------------------------
// Caret
// ---------------------------------------------------------------------------

/** Where the caret is in an open field: its offsets and, while the field is on screen, its laid-out line. */
export interface FieldCaret {
  readonly id: string;
  readonly start: number;
  readonly end: number;
  readonly line?: number;
  readonly lineCount?: number;
}

/** Whether ArrowUp (`up`) or ArrowDown leaves the field: from its first or last line, or from anywhere when the line is unknown. */
export function leavesField(caret: { readonly line?: number; readonly lineCount?: number } | null | undefined, up: boolean): boolean {
  if (caret?.line === undefined || caret.lineCount === undefined) return true;
  return up ? caret.line <= 0 : caret.line >= caret.lineCount - 1;
}

/** Where the caret goes in `joined`, the shorthand of a block another was merged onto: just past `head`, the text it had. */
export function joinOffset(head: string, joined: string): number {
  let at = 0;
  while (at < head.length && head[at] === joined[at]) at += 1;
  return at;
}

// ---------------------------------------------------------------------------
// List
// ---------------------------------------------------------------------------

/** An item as the editor lays it out: its depth, the (sub)list that holds it at `index`, and the row of the item it is nested in. */
interface ListRow {
  readonly item: ListItem;
  readonly depth: number;
  readonly list: ListBlock;
  readonly index: number;
  readonly up: ListRow | null;
}

/** Every item of `list` and of the lists nested in its items, in reading order. */
function listRows(list: ListBlock, depth = 0, up: ListRow | null = null, out: ListRow[] = []): ListRow[] {
  list.items.forEach((item, index) => {
    const row: ListRow = { item, depth, list, index, up };
    out.push(row);
    for (const child of item.blocks ?? []) if (child.type === 'list') listRows(child, depth + 1, row, out);
  });
  return out;
}

/** The item a list ends on as it reads: its last, or the last of the list nested last in that. */
export function lastListItem(list: ListBlock): ListItem | undefined {
  const last = list.items[list.items.length - 1];
  const inner = last?.blocks?.[last.blocks.length - 1];
  return inner?.type === 'list' ? (lastListItem(inner) ?? last) : last;
}

const withChildren = (item: ListItem, blocks: readonly JinshuBlock[]): ListItem => {
  const { blocks: _blocks, ...rest } = item;
  return blocks.length > 0 ? { ...rest, blocks } : rest;
};

/** An item as a list of `style` holds it: only a task keeps its box. */
const asStyle = (item: ListItem, style: ListStyle): ListItem => {
  if (style === 'task' || item.checked === undefined) return item;
  const { checked: _checked, ...rest } = item;
  return rest;
};

/** `root` with every item passed through `f`, nested ones included. */
function mapItems(root: ListBlock, f: (item: ListItem) => ListItem): ListBlock {
  return {
    ...root,
    items: root.items.map(item => {
      const next = f(item);
      return next.blocks ? { ...next, blocks: next.blocks.map(child => (child.type === 'list' ? mapItems(child, f) : child)) } : next;
    }),
  };
}

/** `root` with its (sub)list `id` replaced by what `f` makes of it; a sublist left empty leaves its item. */
function editList(root: ListBlock, id: string, f: (list: ListBlock) => ListBlock): ListBlock {
  if (root.id === id) return f(root);
  return {
    ...root,
    items: root.items.map(item =>
      item.blocks
        ? withChildren(item, item.blocks.flatMap((child): JinshuBlock[] => {
            if (child.type !== 'list') return [child];
            const next = editList(child, id, f);
            return next.items.length > 0 ? [next] : [];
          }))
        : item,
    ),
  };
}

/** Appends `items` to the last nested list of `item`, or to a new one of `style`. */
function nestInto(item: ListItem, items: readonly ListItem[], style: ListStyle): ListItem {
  const own = item.blocks ?? [];
  const last = own[own.length - 1];
  if (last?.type === 'list') return withChildren(item, [...own.slice(0, -1), { ...last, items: [...last.items, ...items.map(it => asStyle(it, last.style))] }]);
  return withChildren(item, [...own, { id: newBlockId('l'), type: 'list', style, items: items.map(it => asStyle(it, style)) }]);
}

/** Item `index` of sublist `listId` moved under the item above it. */
function indentItem(root: ListBlock, listId: string, index: number): ListBlock {
  return editList(root, listId, l => ({
    ...l,
    items: [...l.items.slice(0, index - 1), nestInto(l.items[index - 1], [l.items[index]], l.style), ...l.items.slice(index + 1)],
  }));
}

/** Item `index` of sublist `listId` moved out to follow the item it was nested in; the items below it become its own. */
function outdentItem(root: ListBlock, listId: string, index: number, up: ListRow): ListBlock {
  return editList(root, up.list.id, g => {
    const parent = g.items[up.index];
    const kids = parent.blocks ?? [];
    const k = kids.findIndex(child => child.id === listId);
    const l = kids[k] as ListBlock;
    const below = l.items.slice(index + 1);
    const item = below.length > 0 ? nestInto(l.items[index], below, l.style) : l.items[index];
    const above = l.items.slice(0, index);
    const left = above.length > 0 ? kids.map((child, j) => (j === k ? { ...l, items: above } : child)) : kids.filter((_, j) => j !== k);
    return { ...g, items: [...g.items.slice(0, up.index), withChildren(parent, left), asStyle(item, g.style), ...g.items.slice(up.index + 1)] };
  });
}

const listMarkerOf = (list: ListBlock, index: number) => (list.style === 'ordered' ? `${(list.start ?? 1) + index}.` : '•');

/** Direct-manipulation editor for bullet / ordered / task lists, nested ones included. */
export function ListBlockEditor({
  block,
  cb,
  renderFallback,
}: {
  readonly block: ListBlock;
  readonly cb: BlockEditorCallbacks;
  readonly renderFallback?: (block: JinshuBlock) => JSX.Element;
}) {
  const opening = openingText(cb, block.id);
  const initialOpen = opening !== undefined ? (cb.opening?.item ?? block.items[0]?.id ?? null) : null;
  const pickedItemId = useLocal<string | null>(initialOpen);
  const targetItemId = pickedItemId.value ?? initialOpen;

  if (targetItemId !== null) {
    return (
      <ActiveListBlockEditor
        block={block}
        cb={cb}
        renderFallback={renderFallback}
        initialItemId={targetItemId}
        initialOpening={opening}
        onClose={() => pickedItemId.set(null)}
      />
    );
  }

  let rowCounter = 0;
  const renderIdleList = (list: ListBlock): JSX.Element => (
    <view id={elemId(cb, list.id)} className={r.list.base}>
      {list.items.map((item, idx) => {
        const itemNumber = ++rowCounter;
        const childBlocks = item.blocks ?? [];
        return (
          <view key={item.id} id={elemId(cb, item.id)} className={b.list.item}>
            {list.style === 'task' ? (
              <button
                role="menuitemcheckbox"
                aria-checked={item.checked === true}
                aria-label={plainText(item.runs) || jinshuText('@jinshu.editor.block.taskItem')}
                onClick={() => cb.dispatchOps([{ op: 'update', id: item.id, attributes: { checked: !(item.checked === true) }, noteWord: { key: '@jinshu.note.taskToggle' } }])}
                className={cx(r.list.checkbox, item.checked ? r.list.checkboxDone : r.list.checkboxOpen)}
              >
                {item.checked && <vector aria-hidden paths={TICK_PATH} viewBox={[0, 0, 16, 16]} className={b.list.tick} />}
              </button>
            ) : (
              <text aria-hidden className={r.list.marker}>
                {listMarkerOf(list, idx)}
              </text>
            )}
            <view className={b.list.body}>
              <button
                aria-label={jinshuText('@jinshu.editor.block.editItem', { index: itemNumber })}
                onClick={() => {
                  cb.onFocusBlock(block.id);
                  pickedItemId.set(item.id);
                }}
                className={b.list.itemButton}
              >
                {/* Inline marks (bold, code, math) stay visible outside editing. */}
                <text className={cx(r.paragraph.base, item.checked && b.list.checked, item.runs.length === 0 && b.list.empty)}>
                  {item.runs.length > 0 ? renderInlineRuns(item.runs, { blockId: item.id }) : jinshuText('@jinshu.editor.block.emptyItem')}
                </text>
              </button>
              {childBlocks.map(child => (
                <view key={child.id} className={b.list.nested}>
                  {child.type === 'list' ? renderIdleList(child) : renderFallback ? renderFallback(child) : null}
                </view>
              ))}
            </view>
          </view>
        );
      })}
    </view>
  );

  return <view className={b.list.root}>{renderIdleList(block)}</view>;
}

function ActiveListBlockEditor({
  block,
  cb,
  renderFallback,
  initialItemId,
  initialOpening,
  onClose,
}: {
  readonly block: ListBlock;
  readonly cb: BlockEditorCallbacks;
  readonly renderFallback?: (block: JinshuBlock) => JSX.Element;
  readonly initialItemId: string;
  readonly initialOpening: string | undefined;
  readonly onClose: () => void;
}) {
  const startedEmpty = useLocal(initialOpening !== undefined && initialOpening.trim() === '');
  const rows = listRows(block);
  const rowIndexById = new Map<string, number>();
  for (let i = 0; i < rows.length; i++) rowIndexById.set(rows[i].item.id, i);
  const initialRow = rows[rowIndexById.get(initialItemId) ?? -1];
  const initialSeed = initialRow ? inlinesToShorthand(initialRow.item.runs, cb.format) : (initialOpening ?? '');
  const activeItemId = useLocal<string | null>(initialItemId);
  const itemSeed = useLocal<string>(initialSeed);
  const itemDraft = useLocal<string>(initialOpening ?? initialSeed);
  const itemEditor = useEditor();
  // What the open item was opened from: a change someone else made since then refuses the write, never lost under it.
  const draftBase = useLocal<number>(currentRevision(cb) ?? 0);
  const openedText = useRef<string | null>(initialSeed);
  const caret = useRef<FieldCaret | null>(null);
  const activeRow = activeItemId.value !== null ? rows[rowIndexById.get(activeItemId.value) ?? -1] : undefined;
  const currentItemText = activeRow ? inlinesToShorthand(activeRow.item.runs, cb.format) : '';
  const itemEdited = activeItemId.value !== null && itemDraft.value !== itemSeed.value;
  const shownItemDraft = activeItemId.value === null ? '' : itemEdited ? itemDraft.value : currentItemText;
  const activeItemBase = itemEdited && draftBase.value > 0 ? draftBase.value : undefined;
  const shapeBase = () => {
    const row = activeItemId.value !== null ? rows[rowIndexById.get(activeItemId.value) ?? -1] : undefined;
    return itemEdited && row && openedText.current !== null && inlinesToShorthand(row.item.runs, cb.format) !== openedText.current
      ? draftBase.value || undefined
      : currentRevision(cb);
  };

  const closeListEditor = () => {
    activeItemId.set(null);
    cb.holdOpen?.(block.id, null);
    onClose();
  };

  // Left with one empty item on a newly started list, it goes; an existing list cleared by hand keeps its empty item.
  const isAbandoned = () => startedEmpty.value && rows.length === 1 && shownItemDraft.trim() === '' && !block.items[0].blocks?.length;
  const drop = () => cb.dispatchOps([{ op: 'delete', id: block.id, noteWord: { key: '@jinshu.note.delete' } }]);
  const runsOf = (item: ListItem, text: string) => shorthandToInlines(text, cb.format, { existingAtoms: atomsIn(item.runs) });
  /** The list with `text` written into item `itemId`. */
  const withText = (itemId: string, text: string) => mapItems(block, it => (it.id === itemId ? { ...it, runs: runsOf(it, text) } : it));
  // The item alone: a change elsewhere in the list is no conflict.
  const commitItem = (itemId: string, text: string) => {
    const row = rows[rowIndexById.get(itemId) ?? -1];
    if (!row || inlinesToShorthand(row.item.runs, cb.format) === text) return;
    const ok = cb.dispatchOps(
      [{ op: 'text', target: { blockId: itemId }, from: 0, to: inlineLength(row.item.runs), insert: runsOf(row.item, text) }],
      activeItemBase,
    );
    if (ok !== false && activeItemId.value === itemId) {
      itemSeed.set(text);
      itemDraft.set(text);
      draftBase.set(currentRevision(cb) ?? 0);
      openedText.current = text;
    }
  };

  cb.holdOpen?.(
    block.id,
    activeItemId.value === null
      ? null
      : () => {
          if (isAbandoned()) drop();
          else if (activeItemId.value !== null) commitItem(activeItemId.value, shownItemDraft);
          closeListEditor();
          cb.onBlurBlock(block.id);
        },
    () => {
      if (activeItemId.value !== null) commitItem(activeItemId.value, shownItemDraft);
    },
  );

  /** Opens item `itemId` holding `text`, the caret at `at` (where it lands by itself when absent). */
  const openItem = (itemId: string, text: string, at?: { readonly start: number; readonly end: number }) => {
    startedEmpty.set(false);
    activeItemId.set(itemId);
    itemSeed.set(text);
    itemDraft.set(text);
    draftBase.set(currentRevision(cb) ?? 0);
    openedText.current = text;
    if (at) itemEditor.setSelection(Math.min(at.start, text.length), Math.min(at.end, text.length));
  };
  const focusRow = (row: ListRow | undefined) => {
    if (row) openItem(row.item.id, inlinesToShorthand(row.item.runs, cb.format));
  };
  /** A change to the list's shape, in one step, with the open item's text written in. */
  const reshape = (next: ListBlock, noteKey: '@jinshu.note.listIndent' | '@jinshu.note.listOutdent' | '@jinshu.note.merge' | null) =>
    cb.dispatchOps([{ op: 'replace', id: block.id, blocks: [next], ...(noteKey ? { noteWord: { key: noteKey } } : {}) }], shapeBase());
  /** The caret's offsets in the open item, kept across a move that lays the item out somewhere else. */
  const caretIn = (itemId: string) => (caret.current?.id === itemId ? caret.current : { start: shownItemDraft.length, end: shownItemDraft.length });

  /** A top-level item leaves the list as a paragraph in its place, with what it holds; items after it form a new list. */
  const leaveList = (row: ListRow, text: string, at: number) => {
    const before = block.items.slice(0, row.index);
    const after = block.items.slice(row.index + 1);
    const exitId = before.length > 0 ? newBlockId('p') : block.id;
    const { start: _start, ...rest } = block;
    const blocks: JinshuBlock[] = [
      ...(before.length > 0 ? [{ ...block, items: before }] : []),
      paragraph(runsOf(row.item, text), { id: exitId }),
      ...(after.length > 0 ? [{ ...rest, id: newBlockId('l'), items: after }] : []),
    ];
    cb.dispatchOps([{ op: 'replace', id: block.id, blocks, noteWord: { key: '@jinshu.note.listExit' } }], shapeBase());
    closeListEditor();
    cb.onEditParagraph?.(exitId, text, at);
  };
  const outdent = (row: ListRow) => {
    if (!row.up) return;
    const at = caretIn(row.item.id);
    const cur = shownItemDraft;
    reshape(outdentItem(withText(row.item.id, cur), row.list.id, row.index, row.up), '@jinshu.note.listOutdent');
    openItem(row.item.id, cur, at);
  };
  /** An empty item, or the first of its list, comes out a level: out of a nested list, or out of the list into a paragraph. */
  const liftOut = (row: ListRow): boolean => {
    if (row.up) {
      outdent(row);
      return true;
    }
    if (row.item.blocks?.length) return false;
    leaveList(row, shownItemDraft, 0);
    return true;
  };

  const renderList = (list: ListBlock): JSX.Element => (
    <view id={elemId(cb, list.id)} className={r.list.base}>
      {list.items.map((item, idx) => {
        const isEditing = activeItemId.value === item.id;
        const rowIdx = rowIndexById.get(item.id) ?? 0;
        const row = rows[rowIdx];
        const childBlocks = item.blocks ?? [];
        return (
          <view key={item.id} id={elemId(cb, item.id)} className={b.list.item}>
            {list.style === 'task' ? (
              <button
                role="menuitemcheckbox"
                aria-checked={item.checked === true}
                aria-label={plainText(item.runs) || jinshuText('@jinshu.editor.block.taskItem')}
                onClick={() => cb.dispatchOps([{ op: 'update', id: item.id, attributes: { checked: !(item.checked === true) }, noteWord: { key: '@jinshu.note.taskToggle' } }])}
                className={cx(r.list.checkbox, item.checked ? r.list.checkboxDone : r.list.checkboxOpen)}
              >
                {item.checked && <vector aria-hidden paths={TICK_PATH} viewBox={[0, 0, 16, 16]} className={b.list.tick} />}
              </button>
            ) : (
              <text aria-hidden className={r.list.marker}>
                {listMarkerOf(list, idx)}
              </text>
            )}

            <view className={b.list.body}>
              {isEditing ? (
                // One row that grows with its text, so the open item keeps the line height it is read at.
                <textarea
                  aria-label={jinshuText('@jinshu.editor.block.editItem', { index: rowIdx + 1 })}
                  value={shownItemDraft}
                  ref={itemEditor}
                  autoFocus
                  rows={1}
                  maxRows={8}
                  placeholder={jinshuText('@jinshu.editor.block.itemPlaceholder')}
                  onChange={v => {
                    // `- [ ] ` typed key by key is a bullet at `- `; the box that follows makes it a task list.
                    const box = list === block && block.style === 'bullet' && rows.length === 1 ? /^\[( |x|X)\] (.*)$/.exec(v) : null;
                    if (box) {
                      const checked = box[1] !== ' ';
                      cb.dispatchOps([{ op: 'replace', id: block.id, blocks: [{ ...block, style: 'task', items: [{ ...item, checked, runs: runsOf(item, box[2]) }] }], noteWord: { key: '@jinshu.note.listStyle' } }], shapeBase());
                      itemSeed.set(box[2]);
                      itemDraft.set(box[2]);
                      draftBase.set(currentRevision(cb) ?? 0);
                      openedText.current = box[2];
                      return;
                    }
                    const itemText = inlinesToShorthand(item.runs, cb.format);
                    if (!itemEdited) {
                      itemSeed.set(itemText);
                      draftBase.set(currentRevision(cb) ?? 0);
                      openedText.current = itemText;
                    }
                    itemDraft.set(v);
                    cb.onTyping?.();
                  }}
                  onSelectionChange={sel => { caret.current = { id: item.id, start: sel.start, end: sel.end, line: sel.line, lineCount: sel.lineCount }; }}
                  onBlur={() => {
                    // A key that moved the caret elsewhere already saved the item.
                    if (activeItemId.value !== item.id) return;
                    if (isAbandoned()) drop();
                    else commitItem(item.id, shownItemDraft);
                    closeListEditor();
                    cb.onBlurBlock(block.id);
                  }}
                  keys={{
                    Enter: event => {
                      // An empty item comes out a level: a nested one to its parent's list, a top one ends the list there.
                      if (shownItemDraft.trim() === '' && !item.blocks?.length) {
                        if (row.up) outdent(row);
                        else leaveList(row, '', 0);
                        event.preventDefault();
                        return;
                      }
                      const [before, after] = splitAt(shownItemDraft, caretIn(item.id), SHORTHAND_MARKS);
                      const newId = newBlockId('li');
                      const afterRuns = after ? runsOf(item, after) : [];
                      const next = editList(withText(item.id, before), list.id, l => {
                        const items = [...l.items];
                        items.splice(idx + 1, 0, l.style === 'task' ? { id: newId, runs: afterRuns, checked: false } : { id: newId, runs: afterRuns });
                        return { ...l, items };
                      });
                      reshape(next, null);
                      openItem(newId, after, { start: 0, end: 0 });
                      caret.current = { id: newId, start: 0, end: 0 };
                      event.preventDefault();
                    },
                    // Only at the start of the item, with nothing selected.
                    Backspace: event => {
                      if (shownItemDraft.trim() === '' || idx === 0) {
                        if (liftOut(row)) event.preventDefault();
                        return;
                      }
                      const prev = list.items[idx - 1];
                      if (prev.blocks?.length) return;
                      const typed = withText(item.id, shownItemDraft);
                      let joined: ListItem | undefined;
                      const next = editList(typed, list.id, l => {
                        const cur = l.items[idx];
                        joined = { ...prev, runs: normalizeInlines([...prev.runs, ...cur.runs]), ...(cur.blocks ? { blocks: cur.blocks } : {}) };
                        return { ...l, items: [...l.items.slice(0, idx - 1), joined, ...l.items.slice(idx + 1)] };
                      });
                      reshape(next, '@jinshu.note.merge');
                      const text = inlinesToShorthand(joined!.runs, cb.format);
                      const at = joinOffset(inlinesToShorthand(prev.runs, cb.format), text);
                      openItem(prev.id, text, { start: at, end: at });
                      event.preventDefault();
                    },
                    Tab: event => {
                      // The first item of a list has no item above to go under; the key stays here either way.
                      if (idx === 0) { event.preventDefault(); return; }
                      const at = caretIn(item.id);
                      const cur = shownItemDraft;
                      reshape(indentItem(withText(item.id, cur), list.id, idx), '@jinshu.note.listIndent');
                      openItem(item.id, cur, at);
                      event.preventDefault();
                    },
                    'Shift+Tab': event => {
                      if (row.up) outdent(row);
                      event.preventDefault();
                    },
                    ArrowUp: event => {
                      if (rowIdx === 0 || !leavesField(caret.current?.id === item.id ? caret.current : null, true)) return;
                      commitItem(item.id, shownItemDraft);
                      focusRow(rows[rowIdx - 1]);
                      event.preventDefault();
                    },
                    ArrowDown: event => {
                      if (rowIdx >= rows.length - 1 || !leavesField(caret.current?.id === item.id ? caret.current : null, false)) return;
                      commitItem(item.id, shownItemDraft);
                      focusRow(rows[rowIdx + 1]);
                      event.preventDefault();
                    },
                    Escape: event => {
                      commitItem(item.id, shownItemDraft);
                      closeListEditor();
                      cb.onBlurBlock(block.id);
                      event.preventDefault();
                    },
                  }}
                  className={cx(b.list.input, r.paragraph.base)}
                >
                  {fieldRuns(shownItemDraft, cb, item.runs)}
                </textarea>
              ) : (
                <button
                  aria-label={jinshuText('@jinshu.editor.block.editItem', { index: rowIdx + 1 })}
                  onClick={() => {
                    cb.onFocusBlock(block.id);
                    focusRow(row);
                  }}
                  className={b.list.itemButton}
                >
                  {/* Inline marks (bold, code, math) stay visible outside editing. */}
                  <text className={cx(r.paragraph.base, item.checked && b.list.checked, item.runs.length === 0 && b.list.empty)}>
                    {item.runs.length > 0 ? renderInlineRuns(item.runs, { blockId: item.id }) : jinshuText('@jinshu.editor.block.emptyItem')}
                  </text>
                </button>
              )}
              {childBlocks.map(child => (
                <view key={child.id} className={b.list.nested}>
                  {child.type === 'list' ? renderList(child) : renderFallback ? renderFallback(child) : null}
                </view>
              ))}
            </view>

            {isEditing && rows.length > 1 && (
              <view className={b.list.remove}>
                <Button
                  label={jinshuText('@jinshu.editor.block.removeItem')}
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    cb.dispatchOps([{ op: 'delete', id: item.id, noteWord: { key: '@jinshu.note.listItemDelete' } }]);
                    closeListEditor();
                  }}
                />
              </view>
            )}
          </view>
        );
      })}
    </view>
  );

  return (
    <view className={b.list.root}>
      {activeItemId.value !== null && (
        <view className={b.list.styleBar}>
          {(['bullet', 'ordered', 'task'] as ListStyle[]).map(st => (
            <Button
              key={st}
              label={jinshuText('@jinshu.editor.block.listStyle', { style: st })}
              size="sm"
              variant={block.style === st ? 'tonal' : 'ghost'}
              onClick={() => cb.dispatchOps([{ op: 'update', id: block.id, attributes: { style: st }, noteWord: { key: '@jinshu.note.listStyle' } }])}
            />
          ))}
          <text className={b.list.styleHint}>{jinshuText('@jinshu.editor.block.listHint')}</text>
        </view>
      )}
      {renderList(block)}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Callout / Quote / Details
// ---------------------------------------------------------------------------

function ContainerPreview({ blocks, muted }: { readonly blocks: readonly JinshuBlock[]; readonly muted?: boolean }) {
  return (
    <view className={b.container.preview}>
      {blocks.map(child =>
        child.type === 'paragraph' || child.type === 'heading' ? (
          <text key={child.id} className={cx(r.paragraph.base, muted && b.container.muted, child.type === 'heading' && b.container.heading)}>
            {child.runs.length > 0 ? renderInlineRuns(child.runs, { blockId: child.id }) : '\u200B'}
          </text>
        ) : (
          <text key={child.id} className={b.container.other}>{`[${child.type}]`}</text>
        ),
      )}
    </view>
  );
}

/** Direct-manipulation editor for Callout blocks (title, every body paragraph, tone). */
export function CalloutBlockEditor({ block, cb }: { readonly block: CalloutBlock; readonly cb: BlockEditorCallbacks }) {
  const opening = openingText(cb, block.id);
  const editing = useLocal(opening !== undefined);
  const isEditing = editing.value || opening !== undefined;

  if (!isEditing) {
    return (
      <view id={elemId(cb, block.id)} className={cx(r.callout.base, r.callout.tone[block.tone], b.callout.preview)}>
        {/* As in the reader: without a title the tone names itself. */}
        <text className={r.callout.title[block.tone]}>
          {block.title && block.title.length > 0 ? renderInlineRuns(block.title, { blockId: block.id }) : jinshuText('@jinshu.calloutTone', { tone: block.tone })}
        </text>
        <ContainerPreview blocks={block.blocks} />
        <button
          aria-label={jinshuText('@jinshu.editor.block.editCallout', { id: block.id })}
          onClick={() => {
            cb.onFocusBlock(block.id);
            editing.set(true);
          }}
          className={b.callout.previewButton}
        />
      </view>
    );
  }

  return <ActiveCalloutBlockEditor block={block} cb={cb} initialOpening={opening} onClose={() => editing.set(false)} />;
}

function ActiveCalloutBlockEditor({
  block,
  cb,
  initialOpening,
  onClose,
}: {
  readonly block: CalloutBlock;
  readonly cb: BlockEditorCallbacks;
  readonly initialOpening: string | undefined;
  readonly onClose: () => void;
}) {
  const startedEmpty = useLocal(initialOpening !== undefined && initialOpening.trim() === '');
  const rev = () => currentRevision(cb);
  const curTitle = block.title ? inlinesToShorthand(block.title, cb.format) : '';
  const body = containerBodyText(block.blocks, cb.format);
  const titleDraft = useFieldDraft(`ed-cal-t-${block.id}`, curTitle, rev);
  const bodyDraft = useFieldDraft(`ed-cal-b-${block.id}`, body.text, rev, initialOpening ?? body.text);

  const save = () => {
    const trimmedTitle = titleDraft.value.trim();
    const nextTitle = trimmedTitle ? shorthandToInlines(titleDraft.value, cb.format, { existingAtoms: atomsIn(block.title) }) : undefined;
    const sameTitle = curTitle === trimmedTitle;
    if (!sameTitle || bodyDraft.value !== body.text) {
      const next: Record<string, unknown> = { ...block, blocks: rebuildContainerBody(block.blocks, bodyDraft.value, cb.format) };
      if (nextTitle) next.title = nextTitle;
      else delete next.title;
      const ok = cb.dispatchOps(
        [{ op: 'replace', id: block.id, blocks: [next as unknown as CalloutBlock], noteWord: { key: '@jinshu.note.editCallout' } }],
        bodyDraft.base ?? titleDraft.base,
      );
      if (ok !== false) {
        titleDraft.settle(trimmedTitle);
        bodyDraft.settle(bodyDraft.value);
      }
    }
  };
  const commit = () => {
    if (startedEmpty.value && body.kept === 0 && !titleDraft.value.trim() && !bodyDraft.value.trim()) {
      cb.dispatchOps([{ op: 'delete', id: block.id, noteWord: { key: '@jinshu.note.delete' } }]);
    } else save();
    cb.holdOpen?.(block.id, null);
    onClose();
    cb.onBlurBlock(block.id);
  };
  cb.holdOpen?.(block.id, commit, save);

  return (
    <view id={elemId(cb, block.id)} className={cx(r.callout.base, r.callout.tone[block.tone], b.callout.editing)}>
      <view className={b.callout.header}>
        {holds(cb, 'callout', 'title') ? (
          <input
            aria-label={jinshuText('@jinshu.editor.block.calloutTitle')}
            value={titleDraft.value}
            placeholder={jinshuText('@jinshu.calloutTone', { tone: block.tone })}
            onChange={v => { titleDraft.set(v); cb.onTyping?.(); }}
            className={cx(b.callout.titleInput, b.callout.titleField, r.callout.title[block.tone])}
          >
            {fieldRuns(titleDraft.value, cb, block.title)}
          </input>
        ) : (
          <text className={cx(b.callout.titleInput, r.callout.title[block.tone])}>{jinshuText('@jinshu.calloutTone', { tone: block.tone })}</text>
        )}
        <view className={b.callout.tones}>
          {(['info', 'tip', 'warning', 'danger'] as CalloutTone[]).map(tone => (
            <Button
              key={tone}
              label={jinshuText('@jinshu.calloutTone', { tone })}
              size="sm"
              variant={block.tone === tone ? 'tonal' : 'ghost'}
              onClick={() => cb.dispatchOps([{ op: 'update', id: block.id, attributes: { tone } }])}
            />
          ))}
        </view>
      </view>
      <textarea
        aria-label={jinshuText('@jinshu.editor.block.calloutBody')}
        value={bodyDraft.value}
        autoFocus
        rows={2}
        maxRows={18}
        placeholder={jinshuText('@jinshu.editor.block.calloutBodyPlaceholder')}
        onChange={v => { bodyDraft.set(v); cb.onTyping?.(); }}
        keys={{ Escape: event => { event.preventDefault(); commit(); } }}
        className={cx(b.callout.body, r.paragraph.base)}
      />
      <view className={b.callout.footer}>
        <KeptChildrenNote count={body.kept} />
        <Button label={jinshuText('@jinshu.editor.block.done')} size="sm" variant="tonal" onClick={commit} />
      </view>
    </view>
  );
}

/** Direct-manipulation editor for Quote blocks (every paragraph). */
export function QuoteBlockEditor({ block, cb }: { readonly block: QuoteBlock; readonly cb: BlockEditorCallbacks }) {
  const opening = openingText(cb, block.id);
  const editing = useLocal(opening !== undefined);
  const isEditing = editing.value || opening !== undefined;

  if (!isEditing) {
    return (
      <view id={elemId(cb, block.id)} className={cx(r.quote.base, b.quote.preview)}>
        <ContainerPreview blocks={block.blocks} muted />
        <button
          aria-label={jinshuText('@jinshu.editor.block.editQuote', { id: block.id })}
          onClick={() => {
            cb.onFocusBlock(block.id);
            editing.set(true);
          }}
          className={b.quote.previewButton}
        />
      </view>
    );
  }

  return <ActiveQuoteBlockEditor block={block} cb={cb} initialOpening={opening} onClose={() => editing.set(false)} />;
}

function ActiveQuoteBlockEditor({
  block,
  cb,
  initialOpening,
  onClose,
}: {
  readonly block: QuoteBlock;
  readonly cb: BlockEditorCallbacks;
  readonly initialOpening: string | undefined;
  readonly onClose: () => void;
}) {
  const startedEmpty = useLocal(initialOpening !== undefined && initialOpening.trim() === '');
  const closedRef = useRef(false);
  const body = containerBodyText(block.blocks, cb.format);
  const draft = useFieldDraft(`ed-quo-${block.id}`, body.text, () => currentRevision(cb), initialOpening ?? body.text);

  const save = () => {
    if (draft.value !== body.text) {
      const ok = cb.dispatchOps(
        [{ op: 'replace', id: block.id, blocks: [{ ...block, blocks: rebuildContainerBody(block.blocks, draft.value, cb.format) }], noteWord: { key: '@jinshu.note.editQuote' } }],
        draft.base,
      );
      if (ok !== false) draft.settle(draft.value);
    }
  };
  const commit = () => {
    if (closedRef.current) return;
    closedRef.current = true;
    if (startedEmpty.value && body.kept === 0 && !draft.value.trim()) {
      cb.dispatchOps([{ op: 'delete', id: block.id, noteWord: { key: '@jinshu.note.delete' } }]);
    } else save();
    cb.holdOpen?.(block.id, null);
    onClose();
    cb.onBlurBlock(block.id);
  };
  cb.holdOpen?.(block.id, commit, save);

  return (
    <view id={elemId(cb, block.id)} className={cx(r.quote.base, b.quote.editing)}>
      <textarea
        aria-label={jinshuText('@jinshu.editor.block.quoteBody')}
        value={draft.value}
        autoFocus
        rows={1}
        maxRows={18}
        placeholder={jinshuText('@jinshu.editor.block.quoteBodyPlaceholder')}
        onChange={v => { draft.set(v); cb.onTyping?.(); }}
        onBlur={commit}
        keys={{
          Escape: event => { event.preventDefault(); commit(); },
          // At the start of the quote, it turns back into text: a paragraph for each it held, the caret in the first.
          Backspace: event => {
            closedRef.current = true;
            const blocks = rebuildContainerBody(block.blocks, draft.value, cb.format).map((child, i) => (i === 0 ? { ...child, id: block.id } : child));
            cb.holdOpen?.(block.id, null);
            onClose();
            cb.dispatchOps([{ op: 'replace', id: block.id, blocks, noteWord: { key: '@jinshu.note.turnInto', args: { kind: 'paragraph' } } }]);
            const first = blocks[0];
            if (first?.type === 'paragraph') cb.onEditParagraph?.(first.id, inlinesToShorthand(first.runs, cb.format), 0);
            else cb.onBlurBlock(block.id);
            event.preventDefault();
          },
        }}
        className={cx(b.quote.body, r.paragraph.base, b.quote.bodyText)}
      />
      <KeptChildrenNote count={body.kept} />
    </view>
  );
}

/** Direct-manipulation editor for Details blocks (summary + every body paragraph). */
export function DetailsBlockEditor({ block, cb }: { readonly block: DetailsBlock; readonly cb: BlockEditorCallbacks }) {
  const open = useLocal(block.defaultOpen === true);
  const rev = () => currentRevision(cb);
  const summary = inlinesToShorthand(block.summary, cb.format);
  const body = containerBodyText(block.blocks, cb.format);
  const summaryDraft = useFieldDraft(`ed-det-s-${block.id}`, summary, rev);
  const bodyDraft = useFieldDraft(`ed-det-b-${block.id}`, body.text, rev);

  const commit = () => {
    if (summaryDraft.value !== summary || bodyDraft.value !== body.text) {
      const ok = cb.dispatchOps(
        [
          {
            op: 'replace',
            id: block.id,
            blocks: [{ ...block, summary: shorthandToInlines(summaryDraft.value, cb.format, { existingAtoms: atomsIn(block.summary) }), blocks: rebuildContainerBody(block.blocks, bodyDraft.value, cb.format) }],
            noteWord: { key: '@jinshu.note.editDetails' },
          },
        ],
        summaryDraft.base ?? bodyDraft.base,
      );
      if (ok === false) return;
    }
    summaryDraft.settle();
    bodyDraft.settle();
  };
  // Its fields are always open, but only typed text is the person's: untouched, they follow the document.
  cb.holdOpen?.(block.id, summaryDraft.edited || bodyDraft.edited ? commit : null, commit);

  // The reader's geometry: the summary row with its chevron at the end; whether it starts open is a block-menu choice.
  return (
    <view id={elemId(cb, block.id)}>
      <view className={b.details.header}>
        <input
          aria-label={jinshuText('@jinshu.editor.block.detailsSummary')}
          value={summaryDraft.value}
          placeholder={jinshuText('@jinshu.editor.block.detailsSummaryPlaceholder')}
          onChange={v => { summaryDraft.set(v); cb.onTyping?.(); }}
          onFocus={() => cb.onFocusBlock(block.id)}
          onBlur={() => { commit(); cb.onBlurBlock(block.id); }}
          className={b.details.summary}
        />
        <button
          aria-label={jinshuText('@jinshu.editor.block.detailsToggle')}
          aria-expanded={open.value}
          onClick={() => open.set(!open.value)}
          className={b.details.toggle}
        >
          <Icon name="chevron-down" className={cx(b.details.chevron.base, open.value && b.details.chevron.open)} />
        </button>
      </view>
      {open.value && (
        <view className={b.details.body}>
          <textarea
            aria-label={jinshuText('@jinshu.editor.block.detailsBody')}
            value={bodyDraft.value}
            rows={2}
            maxRows={18}
            placeholder={jinshuText('@jinshu.editor.block.detailsBodyPlaceholder')}
            onChange={v => { bodyDraft.set(v); cb.onTyping?.(); }}
            onFocus={() => cb.onFocusBlock(block.id)}
            onBlur={() => { commit(); cb.onBlurBlock(block.id); }}
            className={cx(b.details.bodyInput, r.paragraph.base)}
          />
          <KeptChildrenNote count={body.kept} />
        </view>
      )}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Code
// ---------------------------------------------------------------------------

/** Direct-manipulation editor for Code blocks (language, filename, multiline code). */
export function CodeBlockEditor({ block, cb }: { readonly block: CodeBlock; readonly cb: BlockEditorCallbacks }) {
  const opening = openingText(cb, block.id);
  const editing = useLocal(opening !== undefined);
  const isEditing = editing.value || opening !== undefined;

  if (!isEditing) {
    return (
      <CodeFrame
        block={block}
        id={elemId(cb, block.id)}
        testId={cb.testScope && `${cb.testScope}-block-${block.id}`}
        action={
          <Button
            label={jinshuText('@jinshu.editor.block.codeEdit')}
            startIcon="edit"
            variant="ghost"
            size="sm"
            onClick={() => {
              cb.onFocusBlock(block.id);
              editing.set(true);
            }}
          />
        }
      />
    );
  }

  return <ActiveCodeBlockEditor block={block} cb={cb} initialOpening={opening} onClose={() => editing.set(false)} />;
}

function ActiveCodeBlockEditor({
  block,
  cb,
  initialOpening,
  onClose,
}: {
  readonly block: CodeBlock;
  readonly cb: BlockEditorCallbacks;
  readonly initialOpening: string | undefined;
  readonly onClose: () => void;
}) {
  const startedEmpty = useLocal(initialOpening !== undefined && initialOpening.trim() === '');
  const rev = () => currentRevision(cb);
  const curFile = block.filename ?? '';
  const langDraft = useFieldDraft(`ed-code-l-${block.id}`, block.language, rev);
  const fileDraft = useFieldDraft(`ed-code-f-${block.id}`, curFile, rev);
  const codeDraft = useFieldDraft(`ed-code-c-${block.id}`, block.code, rev, initialOpening ?? block.code);

  const save = () => {
    const nextLang = langDraft.value.trim() || 'text';
    const nextFile = fileDraft.value.trim();
    if (langDraft.value.trim() === block.language && codeDraft.value === block.code && nextFile === curFile) return;
    const ok = cb.dispatchOps(
      [
        {
          op: 'update',
          id: block.id,
          attributes: {
            language: nextLang,
            ...(holds(cb, 'code', 'filename') ? { filename: nextFile || null } : {}),
            code: codeDraft.value,
          },
          noteWord: { key: '@jinshu.note.editCode' },
        },
      ],
      codeDraft.base ?? langDraft.base ?? fileDraft.base,
    );
    if (ok !== false) {
      langDraft.settle(nextLang);
      fileDraft.settle(nextFile);
      codeDraft.settle(codeDraft.value);
    }
  };
  const commit = () => {
    if (startedEmpty.value && !codeDraft.value.trim() && !fileDraft.value.trim()) {
      cb.dispatchOps([{ op: 'delete', id: block.id, noteWord: { key: '@jinshu.note.delete' } }]);
    } else save();
    cb.holdOpen?.(block.id, null);
    onClose();
    cb.onBlurBlock(block.id);
  };
  cb.holdOpen?.(block.id, commit, save);

  return (
    <view id={elemId(cb, block.id)} className={cx(r.code.root, b.code.editing)}>
      <view className={r.code.header}>
        <view className={b.code.fields}>
          {holds(cb, 'code', 'filename') && (
            <>
              <input
                aria-label={jinshuText('@jinshu.editor.block.codeFilename')}
                value={fileDraft.value}
                placeholder={jinshuText('@jinshu.editor.block.codeFilenamePlaceholder')}
                onChange={v => { fileDraft.set(v); cb.onTyping?.(); }}
                className={b.code.filename}
              />
              <text aria-hidden className={r.code.lang}>·</text>
            </>
          )}
          <input
            aria-label={jinshuText('@jinshu.editor.block.codeLanguage')}
            value={langDraft.value}
            placeholder={jinshuText('@jinshu.editor.block.codeLanguagePlaceholder')}
            onChange={v => { langDraft.set(v); cb.onTyping?.(); }}
            className={b.code.language}
          />
        </view>
        <Button label={jinshuText('@jinshu.editor.block.done')} startIcon="check" size="sm" variant="ghost" onClick={commit} />
      </view>
      <view className={b.code.body}>
        <view className={b.code.lines}>
          <CodeLineNumbers count={codeDraft.value.split('\n').length} testId={cb.testScope && `${cb.testScope}-block-${block.id}-numbers`} />
          <textarea
            aria-label={jinshuText('@jinshu.editor.block.codeBody')}
            value={codeDraft.value}
            autoFocus
            rows={3}
            maxRows={24}
            onChange={v => { codeDraft.set(v); cb.onTyping?.(); }}
            keys={{ Escape: event => { event.preventDefault(); commit(); } }}
            className={b.code.input}
          />
        </view>
      </view>
    </view>
  );
}

// ---------------------------------------------------------------------------
// Table
// ---------------------------------------------------------------------------

type TableSel = { readonly kind: 'row' | 'col'; readonly index: number } | null;
type CellPos = { readonly row: number; readonly col: number } | null;

const ALIGN_ICON = {
  start: 'align-start',
  center: 'align-center',
  end: 'align-end',
} as const;

/**
 * Table editor on the reader's frame and grid:
 * - A handle over each column and beside each row (on hover, or always on touch) selects that line.
 * - A selected line, or an active cell, gets a compact toolbar floating above the table; hovering Delete tints the doomed cells.
 * - Multi-line cells edit in place (`rows={1} maxRows={6}`) and keep inline formatting; ↑ ↓ move rows, Enter goes down.
 */
export function TableBlockEditor({ block, cb }: { readonly block: TableBlock; readonly cb: BlockEditorCallbacks }) {
  const env = useEnv();
  const activePos = useLocal<CellPos>(null);
  const sel = useLocal<TableSel>(null);
  const hovered = useLocal(false);
  const dangerHover = useLocal(false);
  const cellSeed = useLocal<string>('');
  const cellDraft = useLocal<string>('');
  const cellBase = useLocal<number>(currentRevision(cb) ?? 0);
  const cellCaret = useRef<FieldCaret | null>(null);

  const pos = activePos.value;
  const selection = sel.value;
  const isDanger = dangerHover.value && selection !== null;
  // The editor indexes body rows from 0 and the header row as -1; ops address rows by id.
  const headerRow = block.headerRow ? block.rows[0] : undefined;
  const bodyRows = headerRow ? block.rows.slice(1) : block.rows;
  const nCols = tableColumnCount(block);
  const nRows = bodyRows.length;
  // Worded here, in render: the column is inserted from a handler, where `jinshuText` cannot run.
  const newColumnHeader = jinshuText('@jinshu.editor.seed.column', { column: nCols + 1 });

  const rowAt = (row: number) => (row === -1 ? headerRow : bodyRows[row]);
  const touch = env.pointer === 'coarse';
  const chrome = touch || hovered.value || pos !== null || selection !== null;

  const cellRuns = (row: number, col: number): readonly Inline[] => rowAt(row)?.cells[col]?.runs ?? [];
  const cellText = (row: number, col: number) => inlinesToShorthand(cellRuns(row, col), cb.format);
  const currentCellText = pos ? cellText(pos.row, pos.col) : '';
  const cellEdited = pos !== null && cellDraft.value !== cellSeed.value;
  const shownCellDraft = pos === null ? '' : cellEdited ? cellDraft.value : currentCellText;
  const activeCellBase = cellEdited && cellBase.value > 0 ? cellBase.value : undefined;

  const focusCell = (row: number, col: number) => {
    cb.onFocusBlock(block.id);
    sel.set(null);
    dangerHover.set(false);
    const text = cellText(row, col);
    activePos.set({ row, col });
    cellSeed.set(text);
    cellDraft.set(text);
    cellBase.set(currentRevision(cb) ?? 0);
  };

  const commitCell = (row: number, col: number, text: string) => {
    const clean = cb.format === 'markdown' ? text.replace(/\r?\n+/g, ' ') : text;
    if (clean !== text && activePos.value?.row === row && activePos.value?.col === col) cellDraft.set(clean);
    if (clean === cellText(row, col)) return;
    const target = rowAt(row);
    if (!target) return;
    const runs = shorthandToInlines(clean, cb.format, { existingAtoms: atomsIn(cellRuns(row, col)) });
    const rows = block.rows.map(r => (r.id === target.id ? { ...r, cells: r.cells.map((c, i) => (i === col ? { ...c, runs } : c)) } : r));
    const ok = cb.dispatchOps(
      [{ op: 'replace', id: block.id, blocks: [{ ...block, rows }], noteWord: { key: row === -1 ? '@jinshu.note.tableHeader' : '@jinshu.note.tableCell' } }],
      activeCellBase,
    );
    if (ok !== false && activePos.value?.row === row && activePos.value?.col === col) {
      cellSeed.set(clean);
      cellDraft.set(clean);
      cellBase.set(currentRevision(cb) ?? 0);
    }
  };

  cb.holdOpen?.(
    block.id,
    pos === null
      ? null
      : () => {
          if (activePos.value) commitCell(activePos.value.row, activePos.value.col, shownCellDraft);
          activePos.set(null);
        },
    () => {
      if (activePos.value) commitCell(activePos.value.row, activePos.value.col, shownCellDraft);
    },
  );

  const selectLine = (kind: 'row' | 'col', index: number) => {
    if (pos) commitCell(pos.row, pos.col, shownCellDraft);
    activePos.set(null);
    dangerHover.set(false);
    cb.onFocusBlock(block.id);
    sel.set(selection && selection.kind === kind && selection.index === index ? null : { kind, index });
  };

  const setColAlign = (col: number, alignVal: TableAlign) => {
    const nextAlign: TableAlign[] = Array.from({ length: nCols }, (_, i) => block.align?.[i] ?? 'start');
    nextAlign[col] = alignVal;
    cb.dispatchOps([{ op: 'update', id: block.id, attributes: { align: nextAlign }, noteWord: { key: '@jinshu.note.columnAlign' } }]);
  };

  const insertCol = (index: number) => {
    cb.dispatchOps([{ op: 'table-column', id: block.id, action: 'insert', index, header: [{ text: newColumnHeader }], noteWord: { key: '@jinshu.note.columnInsert' } }]);
  };
  const insertRow = (index: number) => {
    const anchor = bodyRows[index];
    cb.dispatchOps([{ op: 'table-row', id: block.id, action: 'insert', ...(anchor ? { before: anchor.id } : {}), noteWord: { key: '@jinshu.note.rowInsert' } }]);
  };

  const lineToolbar =
    selection === null ? (
      !touch && pos === null ? null : (
        <scroll className={b.table.toolbar}>
          <view className={b.table.toolbarRow}>
            <Button label={jinshuText('@jinshu.editor.block.addRowButton')} startIcon="add" size="sm" variant="ghost" keepFocus onClick={() => { if (pos) commitCell(pos.row, pos.col, shownCellDraft); insertRow(nRows); }} />
            <Button label={jinshuText('@jinshu.editor.block.addColumnButton')} startIcon="add" size="sm" variant="ghost" keepFocus onClick={() => { if (pos) commitCell(pos.row, pos.col, shownCellDraft); insertCol(nCols); }} />
          </view>
        </scroll>
      )
    ) : selection.kind === 'col' ? (
      <scroll className={b.table.toolbar}>
        <view className={b.table.toolbarRow}>
          <text className={b.table.toolbarLabel}>{jinshuText('@jinshu.editor.block.column', { index: selection.index + 1 })}</text>
          {(['start', 'center', 'end'] as TableAlign[]).map(al => (
            <Tooltip key={al} content={jinshuText('@jinshu.editor.block.align', { align: al })} placement="bottom"><IconButton
              label={jinshuText('@jinshu.editor.block.align', { align: al })}
              icon={ALIGN_ICON[al]}
              size="sm"
              variant={(block.align?.[selection.index] ?? 'start') === al ? 'tonal' : 'ghost'}
              onClick={() => setColAlign(selection.index, al)}
            /></Tooltip>
          ))}
          <view aria-hidden className={b.table.toolbarSeparator} />
          <Button label={jinshuText('@jinshu.editor.block.insertLeft')} size="sm" variant="ghost" onClick={() => { insertCol(selection.index); sel.set({ kind: 'col', index: selection.index + 1 }); }} />
          <Button label={jinshuText('@jinshu.editor.block.insertRight')} size="sm" variant="ghost" onClick={() => insertCol(selection.index + 1)} />
          {selection.index > 0 && (
            <Button
              label={jinshuText('@jinshu.editor.block.moveLeft')}
              size="sm"
              variant="ghost"
              onClick={() => {
                cb.dispatchOps([{ op: 'table-column', id: block.id, action: 'move', index: selection.index, toIndex: selection.index - 1, noteWord: { key: '@jinshu.note.columnBack' } }]);
                sel.set({ kind: 'col', index: selection.index - 1 });
              }}
            />
          )}
          {selection.index < nCols - 1 && (
            <Button
              label={jinshuText('@jinshu.editor.block.moveRight')}
              size="sm"
              variant="ghost"
              onClick={() => {
                cb.dispatchOps([{ op: 'table-column', id: block.id, action: 'move', index: selection.index, toIndex: selection.index + 1, noteWord: { key: '@jinshu.note.columnForward' } }]);
                sel.set({ kind: 'col', index: selection.index + 1 });
              }}
            />
          )}
          {nCols > 1 && (
            <>
              <view aria-hidden className={b.table.toolbarSeparator} />
              <view onPointerEnter={() => dangerHover.set(true)} onPointerLeave={() => dangerHover.set(false)}>
                <Button
                  label={jinshuText('@jinshu.editor.block.deleteColumn')}
                  startIcon="delete"
                  size="sm"
                  variant={isDanger ? 'destructive' : 'ghost'}
                  onClick={() => {
                    dangerHover.set(false);
                    cb.dispatchOps([{ op: 'table-column', id: block.id, action: 'delete', index: selection.index, noteWord: { key: '@jinshu.note.columnDelete' } }]);
                    sel.set(null);
                  }}
                />
              </view>
            </>
          )}
        </view>
      </scroll>
    ) : (
      <scroll className={b.table.toolbar}>
        <view className={b.table.toolbarRow}>
          <text className={b.table.toolbarLabel}>{selection.index === -1 ? jinshuText('@jinshu.editor.block.headerRow') : jinshuText('@jinshu.editor.block.row', { index: selection.index + 1 })}</text>
          {selection.index >= 0 && (
            <Button label={jinshuText('@jinshu.editor.block.insertAbove')} size="sm" variant="ghost" onClick={() => { insertRow(selection.index); sel.set({ kind: 'row', index: selection.index + 1 }); }} />
          )}
          <Button label={jinshuText('@jinshu.editor.block.insertBelow')} size="sm" variant="ghost" onClick={() => insertRow(selection.index + 1)} />
          {selection.index > 0 && (
            <Button
              label={jinshuText('@jinshu.editor.block.moveUp')}
              size="sm"
              variant="ghost"
              onClick={() => {
                cb.dispatchOps([{ op: 'table-row', id: block.id, action: 'move', rowId: bodyRows[selection.index].id, before: bodyRows[selection.index - 1].id, noteWord: { key: '@jinshu.note.rowUp' } }]);
                sel.set({ kind: 'row', index: selection.index - 1 });
              }}
            />
          )}
          {selection.index >= 0 && selection.index < nRows - 1 && (
            <Button
              label={jinshuText('@jinshu.editor.block.moveDown')}
              size="sm"
              variant="ghost"
              onClick={() => {
                cb.dispatchOps([{ op: 'table-row', id: block.id, action: 'move', rowId: bodyRows[selection.index].id, after: bodyRows[selection.index + 1].id, noteWord: { key: '@jinshu.note.rowDown' } }]);
                sel.set({ kind: 'row', index: selection.index + 1 });
              }}
            />
          )}
          {selection.index >= 0 && nRows > 1 && (
            <>
              <view aria-hidden className={b.table.toolbarSeparator} />
              <view onPointerEnter={() => dangerHover.set(true)} onPointerLeave={() => dangerHover.set(false)}>
                <Button
                  label={jinshuText('@jinshu.editor.block.deleteRow')}
                  startIcon="delete"
                  size="sm"
                  variant={isDanger ? 'destructive' : 'ghost'}
                  onClick={() => {
                    dangerHover.set(false);
                    cb.dispatchOps([{ op: 'table-row', id: block.id, action: 'delete', rowId: bodyRows[selection.index].id, noteWord: { key: '@jinshu.note.rowDelete' } }]);
                    sel.set(null);
                  }}
                />
              </view>
            </>
          )}
        </view>
      </scroll>
    );

  const firstRow = headerRow ? -1 : 0;

  /** Tab and Shift+Tab: the next or previous cell, row by row; Tab past the last cell adds a row. */
  const stepCell = (row: number, col: number, step: 1 | -1) => {
    commitCell(row, col, shownCellDraft);
    const at = (row - firstRow) * nCols + col + step;
    if (at < 0) return;
    if (at >= (nRows - firstRow) * nCols) {
      insertRow(nRows);
      cb.onFocusBlock(block.id);
      activePos.set({ row: nRows, col: 0 });
      cellSeed.set('');
      cellDraft.set('');
      cellBase.set(currentRevision(cb) ?? 0);
      return;
    }
    focusCell(firstRow + Math.floor(at / nCols), at % nCols);
  };
  const cellLine = (row: number, col: number) => (cellCaret.current?.id === `${row}:${col}` ? cellCaret.current : null);

  // The reader's cell, with the editor's handles laid over its padding so nothing moves.
  const renderCell = (row: number, col: number) => {
    const isHeader = row === -1;
    const isEd = pos?.row === row && pos?.col === col;
    const inSel = selection !== null && ((selection.kind === 'col' && selection.index === col) || (selection.kind === 'row' && selection.index === row));
    const al = block.align?.[col];
    const runs = cellRuns(row, col);
    const textClass = isHeader ? r.table.cell.header : r.table.cell.text;
    return (
      <view
        key={`c-${row}-${col}`}
        style={tableColumnFlex(block, col)}
        className={cx(r.table.cell.box, inSel && (isDanger ? b.table.cell.doomed : b.table.cell.selected), isEd && b.table.cell.editing)}
      >
        {isEd ? (
          <textarea
            aria-label={isHeader ? jinshuText('@jinshu.editor.block.headerCell', { column: col + 1 }) : jinshuText('@jinshu.editor.block.cell', { row: row + 1, column: col + 1 })}
            value={shownCellDraft}
            autoFocus
            rows={1}
            maxRows={6}
            onChange={v => {
              if (!cellEdited) {
                cellSeed.set(currentCellText);
                cellBase.set(currentRevision(cb) ?? 0);
              }
              cellDraft.set(v);
              cb.onTyping?.();
            }}
            onSelectionChange={sel => { cellCaret.current = { id: `${row}:${col}`, start: sel.start, end: sel.end, line: sel.line, lineCount: sel.lineCount }; }}
            onBlur={() => {
              commitCell(row, col, shownCellDraft);
              if (activePos.value?.row === row && activePos.value?.col === col) {
                activePos.set(null);
                cb.onBlurBlock(block.id);
              }
            }}
            keys={{
              Enter: event => {
                commitCell(row, col, shownCellDraft);
                if (row + 1 < nRows) focusCell(row + 1, col);
                else {
                  insertRow(nRows);
                  cb.onFocusBlock(block.id);
                  activePos.set({ row: nRows, col });
                  cellSeed.set('');
                  cellDraft.set('');
                  cellBase.set(currentRevision(cb) ?? 0);
                }
                event.preventDefault();
              },
              ArrowUp: event => {
                if (row === firstRow || !leavesField(cellLine(row, col), true)) return;
                commitCell(row, col, shownCellDraft);
                focusCell(row - 1, col);
                event.preventDefault();
              },
              ArrowDown: event => {
                if (row + 1 >= nRows || !leavesField(cellLine(row, col), false)) return;
                commitCell(row, col, shownCellDraft);
                focusCell(row + 1, col);
                event.preventDefault();
              },
              Tab: event => {
                stepCell(row, col, 1);
                event.preventDefault();
              },
              'Shift+Tab': event => {
                stepCell(row, col, -1);
                event.preventDefault();
              },
              Escape: event => {
                commitCell(row, col, shownCellDraft);
                activePos.set(null);
                cb.onBlurBlock(block.id);
                event.preventDefault();
              },
            }}
            className={isHeader ? b.table.input.header : b.table.input.text}
          >
            {fieldRuns(shownCellDraft, cb, cellRuns(row, col))}
          </textarea>
        ) : (
          <button aria-label={isHeader ? jinshuText('@jinshu.editor.block.editHeaderCell', { column: col + 1 }) : jinshuText('@jinshu.editor.block.editCell', { row: row + 1, column: col + 1 })} onClick={() => focusCell(row, col)} className={b.table.cellButton}>
            <text className={cx(textClass, runs.length === 0 && b.table.cellEmpty)} style={al ? { textAlign: al } : undefined}>
              {runs.length > 0 ? renderInlineRuns(runs, { blockId: block.id }) : isHeader ? jinshuText('@jinshu.editor.block.headerPlaceholder') : '\u200B'}
            </text>
          </button>
        )}
        {row === firstRow && (
          <button aria-label={jinshuText('@jinshu.editor.block.selectColumn', { index: col + 1 })} onClick={() => selectLine('col', col)} className={b.table.colHandle}>
            <view className={cx(b.table.handle.base, b.table.handle.col, selection?.kind === 'col' && selection.index === col ? (isDanger ? b.table.handle.doomed : b.table.handle.selected) : chrome ? b.table.handle.idle : b.table.handle.hidden)} />
          </button>
        )}
        {col === 0 && (
          <button
            aria-label={isHeader ? jinshuText('@jinshu.editor.block.selectHeaderRow') : jinshuText('@jinshu.editor.block.selectRow', { index: row + 1 })}
            onClick={() => selectLine('row', row)}
            className={b.table.rowHandle}
          >
            <view className={cx(b.table.handle.base, b.table.handle.row, selection?.kind === 'row' && selection.index === row ? (isDanger ? b.table.handle.doomed : b.table.handle.selected) : chrome ? b.table.handle.idle : b.table.handle.hidden)} />
          </button>
        )}
      </view>
    );
  };

  return (
    <view
      className={b.table.root}
      onPointerEnter={touch ? undefined : () => hovered.set(true)}
      onPointerLeave={touch ? undefined : () => hovered.set(false)}
    >
      {lineToolbar && <view className={b.table.toolbarDock}>{lineToolbar}</view>}
      <TableFrame table={block} id={elemId(cb, block.id)} testId={cb.testScope && `${cb.testScope}-table-editor-${block.id}`}>
        {headerRow && <view id={elemId(cb, headerRow.id)} className={r.table.headerRow}>{headerRow.cells.map((_, cIdx) => renderCell(-1, cIdx))}</view>}
        {bodyRows.map((row, rIdx) => (
          <view key={`r-${row.id}`} id={elemId(cb, row.id)} className={r.table.row}>
            {row.cells.map((_, cIdx) => renderCell(rIdx, cIdx))}
          </view>
        ))}
      </TableFrame>
    </view>
  );
}

// ---------------------------------------------------------------------------
// Columns
// ---------------------------------------------------------------------------

// Where the caret is in a column's open field, by its draft cell; read on Enter.
const columnCarets = new WeakMap<object, TextRange & { readonly id: string }>();

/** The column made wider than the rest, or null when they are equal (or widened some other way). */
export function wideColumnIndex(block: ColumnsBlock): number | null {
  const w = block.widths;
  if (!w || w.length !== block.columns.length) return null;
  const max = Math.max(...w);
  return w.filter(x => x === max).length === 1 && w.some(x => x !== max) ? w.indexOf(max) : null;
}

/** `block` with `count` columns; going down to two, the third column's blocks join the second, so nothing is lost. */
export function columnCountOps(block: ColumnsBlock, count: number): AnyJinshuOp[] {
  if (count === block.columns.length) return [];
  const cols =
    count > block.columns.length
      ? [...block.columns, { id: newBlockId('col'), blocks: [paragraph('')] }]
      : [block.columns[0], { ...block.columns[1], blocks: [...block.columns[1].blocks, ...block.columns.slice(2).flatMap(col => col.blocks)] }];
  const { widths: _widths, ...rest } = block;
  return [{ op: 'replace', id: block.id, blocks: [{ ...rest, columns: cols }], noteWord: { key: '@jinshu.note.columnCount', args: { count } } }];
}

/** Column `index` twice as wide as the others, or all equal for null. */
export function columnWidthOps(block: ColumnsBlock, index: number | null): AnyJinshuOp[] {
  return [{ op: 'update', id: block.id, attributes: { widths: index === null ? null : block.columns.map((_, i) => (i === index ? 2 : 1)) }, noteWord: { key: '@jinshu.note.columnWidths' } }];
}

/**
 * `columns` with every child in its own editor: a paragraph or heading opens in place and Enter starts a
 * paragraph below it, with a bar over the block that moves, inserts or removes it. Media children are
 * drawn by `renderObject`, which selects them as the editor selects any block; the layout is the
 * columns block's own bar's, once it is selected.
 */
export function ColumnsBlockEditor({
  block,
  cb,
  renderFallback,
  renderObject,
  selectedChildId = null,
}: {
  readonly block: ColumnsBlock;
  readonly cb: BlockEditorCallbacks;
  readonly renderFallback: (child: JinshuBlock) => JSX.Element;
  readonly renderObject?: (child: JinshuBlock) => JSX.Element;
  /** The selected media child, if any: the text child's bar steps aside for its own. */
  readonly selectedChildId?: string | null;
}) {
  const env = useEnv();
  const activeChildId = useLocal<string | null>(null);
  const childSeed = useLocal<string>('');
  const childDraft = useLocal<string>('');
  const childBase = useLocal<number>(currentRevision(cb) ?? 0);
  const childEditor = useEditor();
  // The child last touched, which the bar's block actions apply to.
  const focusedId = useLocal<string | null>(null);
  const hovered = useLocal(false);
  const shouldStack = env.sizeClass === 'compact' || env.textScale >= 1.35;
  const touch = env.pointer === 'coarse';

  const located = (id: string | null) => {
    if (id === null) return null;
    for (const col of block.columns) {
      const index = col.blocks.findIndex(child => child.id === id);
      if (index >= 0) return { col, index, child: col.blocks[index] };
    }
    return null;
  };
  const focused = located(focusedId.value);
  const activeLocated = located(activeChildId.value);
  const currentChildText =
    activeLocated && (activeLocated.child.type === 'paragraph' || activeLocated.child.type === 'heading')
      ? inlinesToShorthand(activeLocated.child.runs, cb.format)
      : '';
  const childEdited = activeChildId.value !== null && childDraft.value !== childSeed.value;
  const shownChildDraft = activeChildId.value === null ? '' : childEdited ? childDraft.value : currentChildText;
  const activeChildBase = childEdited && childBase.value > 0 ? childBase.value : undefined;
  // Only for a touched text child: a phone shows it once one is touched, so it never sits over the text above.
  const showBar =
    focused !== null && !isMediaKind(focused.child.type) && selectedChildId === null && (activeChildId.value !== null || touch || hovered.value);

  const inlineOps = (child: JinshuBlock, text: string): AnyJinshuOp[] => {
    if (child.type !== 'paragraph' && child.type !== 'heading') return [];
    if (inlinesToShorthand(child.runs, cb.format) === text) return [];
    const runs = shorthandToInlines(text, cb.format, { inHeading: child.type === 'heading', existingAtoms: atomsIn(child.runs) });
    return [{ op: 'replace', id: child.id, blocks: [child.type === 'heading' ? { id: child.id, type: 'heading', level: child.level, runs } : { id: child.id, type: 'paragraph', runs }] }];
  };
  const saveChild = () => {
    const at = located(activeChildId.value);
    if (!at) return;
    const text = shownChildDraft;
    const ops = inlineOps(at.child, text);
    if (ops.length > 0) {
      const ok = cb.dispatchOps(ops, activeChildBase);
      if (ok !== false && activeChildId.value === at.child.id) {
        childSeed.set(text);
        childDraft.set(text);
        childBase.set(currentRevision(cb) ?? 0);
      }
    }
  };
  const childRange = (): TextRange => {
    const held = columnCarets.get(childDraft);
    const len = shownChildDraft.length;
    return held && held.id === activeChildId.value && held.end <= len ? { start: held.start, end: held.end } : { start: len, end: len };
  };
  const placeChildDraft = (child: JinshuBlock, text: string, range: TextRange) => {
    const prev = shownChildDraft;
    const span = changedSpan(prev, text);
    if (span.start < span.end || span.text) childEditor.replaceRange(span.start, span.end, span.text);
    childEditor.setSelection(range.start, range.end);
    columnCarets.set(childDraft, { id: child.id, start: range.start, end: range.end });
    cb.onInlineSelection?.(child.id, text, range);
    const ops = inlineOps(child, text);
    const ok = ops.length > 0 ? cb.dispatchOps(ops, activeChildBase) : undefined;
    if (ok !== false) {
      childSeed.set(text);
      childDraft.set(text);
      childBase.set(currentRevision(cb) ?? 0);
    } else {
      if (!childEdited) {
        childSeed.set(currentChildText);
        childBase.set(currentRevision(cb) ?? 0);
      }
      childDraft.set(text);
    }
  };
  const closeChild = () => {
    saveChild();
    cb.holdInline?.(null);
    activeChildId.set(null);
    cb.onBlurBlock(block.id);
  };
  cb.holdOpen?.(block.id, activeChildId.value === null ? null : closeChild, saveChild);
  cb.holdInline?.(
    activeLocated && (activeLocated.child.type === 'paragraph' || activeLocated.child.type === 'heading')
      ? {
          id: activeLocated.child.id,
          inHeading: activeLocated.child.type === 'heading',
          text: () => shownChildDraft,
          range: childRange,
          place: (text, range) => placeChildDraft(activeLocated.child, text, range),
          focus: () => childEditor.focus(),
        }
      : null,
  );

  const touchChild = (id: string) => {
    focusedId.set(id);
    cb.onFocusBlock(id);
  };
  const openParagraph = (id: string, text: string) => {
    touchChild(id);
    activeChildId.set(id);
    childSeed.set(text);
    childDraft.set(text);
    childBase.set(currentRevision(cb) ?? 0);
  };
  cb.holdEntry?.(block.id, childId => {
    const child = located(childId)?.child;
    if (child && (child.type === 'paragraph' || child.type === 'heading')) openParagraph(child.id, inlinesToShorthand(child.runs, cb.format));
  });
  // Child editors report focus through here, so the bar knows which block it acts on.
  const childCb: BlockEditorCallbacks = {
    ...cb,
    onFocusBlock: touchChild,
    onEditParagraph: (id, text = '', at = 0) => {
      openParagraph(id, text);
      const caret = Math.min(at, text.length);
      childEditor.setSelection(caret, caret);
      columnCarets.set(childDraft, { id, start: caret, end: caret });
    },
  };

  const splitChild = (child: JinshuBlock) => {
    const text = shownChildDraft;
    const held = columnCarets.get(childDraft);
    const range = held && held.id === child.id && held.end <= text.length ? held : { start: text.length, end: text.length };
    const [before, after] = splitAt(text, range, SHORTHAND_MARKS);
    const next = paragraph(after ? shorthandToInlines(after, cb.format, { existingAtoms: 'runs' in child ? atomsIn(child.runs) : [] }) : '');
    cb.dispatchOps([...inlineOps(child, before), { op: 'insert', at: { after: child.id }, blocks: [next] }], activeChildBase);
    openParagraph(next.id, after);
    childEditor.setSelection(0, 0);
    columnCarets.set(childDraft, { id: next.id, start: 0, end: 0 });
  };
  const insertBelow = (afterId: string) => {
    saveChild();
    const next = paragraph('');
    cb.dispatchOps([{ op: 'insert', at: { after: afterId }, blocks: [next], noteWord: { key: '@jinshu.note.insert', args: { kind: 'paragraph' } } }]);
    openParagraph(next.id, '');
  };
  const removeChild = (id: string) => {
    if (activeChildId.value === id) {
      cb.holdInline?.(null);
      activeChildId.set(null);
    }
    focusedId.set(null);
    cb.dispatchOps([{ op: 'delete', id, noteWord: { key: '@jinshu.note.delete' } }]);
    cb.onBlurBlock(block.id);
  };
  const moveChild = (id: string, to: { readonly before: string } | { readonly after: string }, noteKey: '@jinshu.note.moveUp' | '@jinshu.note.moveDown') => {
    saveChild();
    cb.dispatchOps([{ op: 'move', id, to, noteWord: { key: noteKey } }]);
  };
  const renderChild = (child: JinshuBlock): JSX.Element => {
    switch (child.type) {
      case 'list': return <ListBlockEditor block={child} cb={childCb} renderFallback={renderFallback} />;
      case 'callout': return <CalloutBlockEditor block={child} cb={childCb} />;
      case 'quote': return <QuoteBlockEditor block={child} cb={childCb} />;
      case 'details': return <DetailsBlockEditor block={child} cb={childCb} />;
      case 'code': return <CodeBlockEditor block={child} cb={childCb} />;
      case 'table': return <TableBlockEditor block={child} cb={childCb} />;
      case 'math': return <MathBlockEditor block={child} cb={childCb} preview={renderFallback(child)} />;
      case 'paragraph':
      case 'heading':
        if (activeChildId.value === child.id) {
          return (
            <textarea
              aria-label={jinshuText('@jinshu.editor.block.editInColumn', { type: child.type })}
              value={shownChildDraft}
              ref={childEditor}
              autoFocus
              rows={1}
              maxRows={18}
              onChange={v => {
                if (!childEdited) {
                  childSeed.set(currentChildText);
                  childBase.set(currentRevision(cb) ?? 0);
                }
                childDraft.set(v);
                cb.onTyping?.();
              }}
              onPaste={event =>
                cb.onPasteInColumn?.(child, shownChildDraft, event, {
                  place: (text, range) => placeChildDraft(child, text, range),
                  open: (id, text, caret) => {
                    openParagraph(id, text);
                    childEditor.setSelection(caret, caret);
                    columnCarets.set(childDraft, { id, start: caret, end: caret });
                    cb.onInlineSelection?.(id, text, { start: caret, end: caret });
                  },
                  close: () => {
                    cb.holdInline?.(null);
                    activeChildId.set(null);
                  },
                })
              }
              onSelectionChange={sel => {
                columnCarets.set(childDraft, { id: child.id, start: sel.start, end: sel.end });
                cb.onInlineSelection?.(child.id, shownChildDraft, sel);
              }}
              onBlur={() => {
                if (activeChildId.value !== child.id) return;
                closeChild();
              }}
              keys={{
                Enter: event => {
                  splitChild(child);
                  event.preventDefault();
                },
                'Mod+B': event => {
                  event.preventDefault();
                  if (child.type !== 'heading' && formatAllows(cb.format ?? 'json', { mark: 'bold' })) {
                    const next = toggleMarkAt(shownChildDraft, childRange(), '**', jinshuText('@jinshu.editor.seed.text'));
                    placeChildDraft(child, next.text, next);
                  }
                },
                'Mod+I': event => {
                  event.preventDefault();
                  if (formatAllows(cb.format ?? 'json', { mark: 'italic' })) {
                    const next = toggleMarkAt(shownChildDraft, childRange(), '*', jinshuText('@jinshu.editor.seed.text'));
                    placeChildDraft(child, next.text, next);
                  }
                },
                'Mod+K': event => {
                  event.preventDefault();
                  cb.onOpenLink?.();
                },
                Escape: event => {
                  closeChild();
                  event.preventDefault();
                },
              }}
              className={child.type === 'heading' ? cx(b.columns.input, b.columns.text, r.heading.base, r.heading.level[child.level]) : cx(b.columns.input, b.columns.text, r.paragraph.base)}
            >
              {fieldRuns(shownChildDraft, cb, child.runs, child.type === 'heading')}
            </textarea>
          );
        }
        return (
          <view className={cx(b.columns.child, b.columns.text)}>
            {child.type === 'paragraph' && child.runs.length === 0 ? (
              <text className={b.columns.placeholder}>{jinshuText('@jinshu.editor.block.columnPlaceholder')}</text>
            ) : (
              renderFallback(child)
            )}
            <button
              aria-label={jinshuText('@jinshu.editor.block.editColumnBlock', { id: child.id })}
              onClick={() => openParagraph(child.id, inlinesToShorthand(child.runs, cb.format))}
              className={b.columns.childButton}
            />
          </view>
        );
      case 'image':
      case 'video':
      case 'audio':
      case 'file':
        return renderObject ? renderObject(child) : renderFallback(child);
      default:
        return renderFallback(child);
    }
  };

  // The bar's presses run this render's actions even from a dock drawn by an older editor render.
  const act = useRef<{
    readonly select: () => void;
    readonly insertBelow: () => void;
    readonly moveUp: () => void;
    readonly moveDown: () => void;
    readonly remove: () => void;
  } | null>(null);
  act.current = focused && {
    select: () => {
      closeChild();
      cb.onSelectBlock?.(block.id);
    },
    insertBelow: () => insertBelow(focused.child.id),
    moveUp: () => {
      if (focused.index > 0) moveChild(focused.child.id, { before: focused.col.blocks[focused.index - 1].id }, '@jinshu.note.moveUp');
    },
    moveDown: () => {
      if (focused.index < focused.col.blocks.length - 1) moveChild(focused.child.id, { after: focused.col.blocks[focused.index + 1].id }, '@jinshu.note.moveDown');
    },
    remove: () => {
      if (focused.col.blocks.length > 1) removeChild(focused.child.id);
    },
  };
  const barBody = (place: 'float' | 'dock', focused: NonNullable<ReturnType<typeof located>> | null) => (
    // Floating, the path sits on its own row above the actions, as the selection bar shows it; docked, both share one row.
    <view role="toolbar" aria-label={jinshuText('@jinshu.blockType', { type: 'columns' })} className={place === 'dock' ? b.columns.dockBar : b.columns.toolbar}>
      {cb.onSelectBlock && (
        <view className={place === 'dock' ? b.columns.dockPath : b.columns.toolbarPath}>
          <SelectionPath levels={[{ type: 'columns', onSelect: () => act.current?.select() }, { type: focused?.child.type ?? 'paragraph' }]} />
        </view>
      )}
      <scroll className={place === 'dock' ? b.columns.dockScroll : b.columns.toolbarScroll}>
        <view className={b.table.toolbarRow}>
          {focused && (
            <>
              <Button label={jinshuText('@jinshu.editor.block.insertBelow')} startIcon="add" size="sm" variant="ghost" onClick={() => act.current?.insertBelow()} />
              {focused.index > 0 && <Button label={jinshuText('@jinshu.editor.block.moveUp')} size="sm" variant="ghost" onClick={() => act.current?.moveUp()} />}
              {focused.index < focused.col.blocks.length - 1 && (
                <Button label={jinshuText('@jinshu.editor.block.moveDown')} size="sm" variant="ghost" onClick={() => act.current?.moveDown()} />
              )}
              {/* A column keeps at least one block. */}
              {focused.col.blocks.length > 1 && (
                <Button label={jinshuText('@jinshu.editor.block.removeItem')} startIcon="delete" size="sm" variant="ghost" onClick={() => act.current?.remove()} />
              )}
            </>
          )}
        </view>
      </scroll>
    </view>
  );
  // A phone docks it in the keyboard bar while a child is open, and shows none otherwise. The editor
  // draws the dock before this editor renders again, so the bar reads the open child when drawn.
  const docks = touch && cb.holdDockBar !== undefined;
  if (docks) {
    cb.holdDockBar?.(block.id, () => {
      const open = activeChildId.value === null ? null : located(focusedId.value);
      return open && !isMediaKind(open.child.type) ? barBody('dock', open) : null;
    });
  }
  const bar = showBar && !docks && <view className={b.table.toolbarDock}>{barBody('float', focused)}</view>;

  return (
    <view
      id={elemId(cb, block.id)}
      className={b.columns.root}
      onPointerEnter={touch ? undefined : () => hovered.set(true)}
      onPointerLeave={touch ? undefined : () => hovered.set(false)}
    >
      {bar}
      <view className={shouldStack ? b.columns.stacked : b.columns.side}>
        {block.columns.map((col, colIdx) => (
          <view key={col.id} id={elemId(cb, col.id)} className={b.columns.column} style={shouldStack ? undefined : { flexGrow: block.widths?.[colIdx] ?? 1, flexBasis: 0 }}>
            {col.blocks.map(child => (
              <view key={child.id} id={activeChildId.value === child.id ? elemId(cb, child.id) : undefined} className={cx(b.columns.slot, showBar && focused?.child.id === child.id && b.columns.slotFocused)}>
                {renderChild(child)}
              </view>
            ))}
          </view>
        ))}
      </view>
    </view>
  );
}

/** A formula in a column: the reader's formula until pressed, then its LaTeX under a live preview. */
export function MathBlockEditor({ block, cb, preview }: { readonly block: MathBlock; readonly cb: BlockEditorCallbacks; readonly preview: JSX.Element }) {
  const editing = useLocal(false);
  const rev = () => currentRevision(cb);
  const draft = useFieldDraft(`ed-math-${block.id}`, block.latex, rev);
  const save = () => {
    if (draft.value !== block.latex) {
      const ok = cb.dispatchOps([{ op: 'update', id: block.id, attributes: { latex: draft.value } }], draft.base);
      if (ok !== false) draft.settle(draft.value);
    }
  };
  const commit = () => {
    save();
    editing.set(false);
    cb.onBlurBlock(block.id);
  };
  cb.holdOpen?.(block.id, editing.value ? commit : null, save);

  if (!editing.value) {
    return (
      <view className={b.columns.child}>
        {preview}
        <button
          aria-label={jinshuText('@jinshu.editor.block.editColumnBlock', { id: block.id })}
          onClick={() => {
            cb.onFocusBlock(block.id);
            draft.reset(block.latex, currentRevision(cb));
            editing.set(true);
          }}
          className={b.columns.childButton}
        />
      </view>
    );
  }
  return (
    <view id={elemId(cb, block.id)} className={m.base}>
      <scroll className={m.scroll}>
        <view className={m.preview}>
          <MathFormulaView latex={draft.value || block.latex} />
        </view>
      </scroll>
      <view className={m.source}>
        <textarea
          aria-label={jinshuText('@jinshu.editor.edit.source', { type: 'math' })}
          value={draft.value}
          autoFocus
          rows={1}
          maxRows={6}
          onChange={v => { draft.set(v); cb.onTyping?.(); }}
          onBlur={save}
          keys={{ Escape: event => { event.preventDefault(); commit(); } }}
          className={m.field}
        />
        <view className={m.footer}>
          <text className={m.hint}>{jinshuText('@jinshu.editor.math.hint')}</text>
          <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={commit} />
        </view>
      </view>
    </view>
  );
}

// ---------------------------------------------------------------------------
// Inspectors
// ---------------------------------------------------------------------------

/**
 * A field's draft that follows the block until the person types: a change made elsewhere meanwhile
 * shows, and leaving the field does not write the old text back over it.
 */
function useFieldDraft(
  _name: string,
  current: string,
  revision?: number | (() => number | undefined),
  initialText = current,
): {
  readonly value: string;
  readonly edited: boolean;
  readonly base: number | undefined;
  set(next: string): void;
  settle(nextSeed?: string): void;
  reset(nextSeed: string, nextRevision?: number): void;
} {
  const readRevision = () => (typeof revision === 'function' ? revision() : revision) ?? 0;
  const draft = useLocal({ seed: current, text: initialText, base: readRevision() });
  const { seed, text, base } = draft.value;
  const edited = text !== seed;
  const shown = edited ? text : current;
  return {
    value: shown,
    edited,
    base: edited && base > 0 ? base : undefined,
    set: next => {
      const curRev = readRevision();
      const baseSeed = edited ? seed : current;
      draft.set({
        seed: baseSeed,
        text: next,
        base: next === baseSeed ? curRev : edited ? base : curRev,
      });
    },
    // Once its text is sent, the field follows the document again.
    settle: (nextSeed = shown) => draft.set({ seed: nextSeed, text: nextSeed, base: readRevision() }),
    reset: (nextSeed, nextRevision) => draft.set({ seed: nextSeed, text: nextSeed, base: nextRevision ?? readRevision() }),
  };
}

/** The field selected media edits in place: its caption, or an image's alt text where the format holds no caption. */
export function inPlaceField(block: JinshuBlock, format: JinshuFormat | undefined): 'caption' | 'alt' | null {
  if (block.type !== 'image' && block.type !== 'video') return null;
  if (formatAllows(format ?? 'json', { block: block.type, field: 'caption' })) return 'caption';
  return block.type === 'image' ? 'alt' : null;
}

/**
 * Under selected media, its caption (or alt text) edited in place: the text as the reader shows it, or
 * a faint prompt while empty, a field once pressed. Enter and Escape keep the edit and hand back.
 */
export function MediaCaptionSlot({
  block,
  cb,
  editing,
  onEdit,
  onDone,
}: {
  readonly block: ImageBlock | VideoBlock;
  readonly cb: BlockEditorCallbacks;
  readonly editing: boolean;
  readonly onEdit: () => void;
  readonly onDone: () => void;
}) {
  const field = inPlaceField(block, cb.format);
  const current = field === 'caption' ? (block.caption ? inlinesToShorthand(block.caption, cb.format) : '') : block.type === 'image' ? block.alt ?? '' : '';
  const draft = useFieldDraft(`ed-cap-${block.id}`, current, () => currentRevision(cb));
  if (!field) return null;
  const commit = () => {
    if (draft.value === current) return;
    const text = draft.value.trim();
    const attributes =
      field === 'caption'
        ? { caption: text ? shorthandToInlines(draft.value, cb.format, { existingAtoms: atomsIn(block.caption) }) : null }
        // An empty alt reads back as none in Markdown, so none it is.
        : { alt: text || null };
    const ok = cb.dispatchOps([{ op: 'update', id: block.id, attributes, noteWord: { key: block.type === 'image' ? '@jinshu.note.imageProps' : '@jinshu.note.mediaProps' } }], draft.base);
    if (ok !== false) draft.settle();
  };
  const finish = () => {
    commit();
    onDone();
  };
  const prompt = jinshuText(field === 'caption' ? '@jinshu.editor.media.addCaption' : '@jinshu.editor.media.addAlt');
  if (editing) {
    return (
      <input
        aria-label={jinshuText(field === 'caption' ? '@jinshu.editor.media.caption' : '@jinshu.editor.block.imageAlt')}
        value={draft.value}
        placeholder={prompt}
        autoFocus
        onChange={v => { draft.set(v); cb.onTyping?.(); }}
        onBlur={finish}
        keys={{
          Enter: event => { event.preventDefault(); finish(); },
          Escape: event => { event.preventDefault(); finish(); },
        }}
        className={b.caption.field}
      >
        {field === 'caption' && fieldRuns(draft.value, cb, block.caption)}
      </input>
    );
  }
  return (
    <button aria-label={current ? undefined : prompt} onClick={onEdit} className={b.caption.button}>
      {current === '' ? (
        <text className={b.caption.prompt}>{prompt}</text>
      ) : field === 'caption' && block.caption ? (
        <text className={r.media.caption}>{renderInlineRuns(block.caption, { blockId: block.id })}</text>
      ) : (
        <text className={r.media.caption}>{current}</text>
      )}
    </button>
  );
}

/**
 * The text a media block holds besides its caption, each field labeled: an image's alt text with what
 * it is for, audio's title, a file's name and description. Closing keeps what was typed.
 */
export function MediaTextDialog({ block, cb, onClose }: { readonly block: ImageBlock | AudioBlock | FileBlock; readonly cb: BlockEditorCallbacks; readonly onClose: () => void }) {
  const first = block.type === 'image' ? block.alt ?? '' : block.type === 'audio' ? block.title ?? '' : block.name;
  const second = block.type === 'file' ? block.description ?? '' : '';
  const drafts = useLocal({ first, second });
  const close = () => {
    const { first: a, second: d } = drafts.value;
    if (a !== first || d !== second) {
      const attributes: Record<string, unknown> =
        block.type === 'image'
          ? { alt: a.trim() || null }
          : block.type === 'audio'
            ? { title: a.trim() || null }
            : { name: a.trim() || block.name, description: d.trim() || null };
      cb.dispatchOps([{ op: 'update', id: block.id, attributes, noteWord: { key: block.type === 'image' ? '@jinshu.note.imageProps' : '@jinshu.note.mediaProps' } }]);
    }
    onClose();
  };
  return (
    <Dialog
      open
      label={block.type === 'image' ? jinshuText('@jinshu.editor.block.imageAlt') : jinshuText('@jinshu.editor.media.info', { kind: block.type })}
      onOpenChange={open => { if (!open) close(); }}
      actions={<Button label={jinshuText('@jinshu.editor.done')} onClick={close} />}
    >
      <view className={b.mediaText.fields}>
        <TextInput
          label={jinshuText(block.type === 'image' ? '@jinshu.editor.block.imageAlt' : block.type === 'audio' ? '@jinshu.editor.media.title' : '@jinshu.editor.media.fileName')}
          description={block.type === 'image' ? jinshuText('@jinshu.editor.media.altHint') : undefined}
          value={drafts.value.first}
          autoFocus
          onChange={v => drafts.set({ ...drafts.value, first: v })}
        />
        {block.type === 'file' && (
          <TextInput
            label={jinshuText('@jinshu.editor.block.fileDescription')}
            placeholder={jinshuText('@jinshu.editor.block.fileDescriptionPlaceholder')}
            value={drafts.value.second}
            onChange={v => drafts.set({ ...drafts.value, second: v })}
          />
        )}
      </view>
    </Dialog>
  );
}
