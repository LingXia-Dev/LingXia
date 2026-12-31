/** One change between two versions, as the diff, a suggestion and a conflict show it. */
import { cx, type Child, type JSX } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { plainText } from '../schema/helpers';
import { compareBlocks, inlineChanges, matchedIds, textWords, wordChanges, type AttributeChange, type BlockDiffEntry, type JinshuDiffMode, type TextChange, type WordDiffSegment } from '../schema/diff';
import type { Inline, JinshuBlock, ListItem, TableBlock } from '../schema/types';
import { BlockBody, withSmall, type BlockRenderContext } from '../internal/Blocks';
import { CHANGE_FRAME, clip, firstOf, isLong, lettersOf, shape, shapeOf, type Clipped, type Screen, type Shape } from '../internal/cost';
import { drawText } from '../internal/InlineRuns';
import { lineOf, runPieces } from '../internal/longText';
import type { Load } from '../internal/load';
import { sizesOf, type SmallParts } from '../internal/plan';
import { isPressed, press, type Presses } from '../internal/presses';
import { Rows } from '../internal/Rows';
import { isCut, nameWith } from '../internal/names';
import { jinshuText } from '../i18n/text';
import { jinshuDiffRecipe as r } from './JinshuDiff.recipe';

export type ChangeEntry = Exclude<BlockDiffEntry, { readonly kind: 'unchanged' }>;
type Modified = Extract<BlockDiffEntry, { kind: 'modified' }>;

/** What the two versions compared are called. */
export interface JinshuDiffLabels {
  readonly before: string;
  readonly after: string;
}

/** The page a change is drawn on. */
export interface ChangePage extends BlockRenderContext {
  readonly screen: Screen;
  /** The parts it has room for only in their small form. */
  readonly small: SmallParts | undefined;
  readonly presses: Presses;
  readonly load: Load;
}

const pages = new WeakMap<Presses, ChangePage>();
/** Stable while stepping, so unchanged blocks keep their render. */
export function changePage(presses: Presses, screen: Screen, load: Load, small: SmallParts | undefined, { onLinkClick, resolveSrc }: Pick<BlockRenderContext, 'onLinkClick' | 'resolveSrc'>): ChangePage {
  let page = pages.get(presses);
  if (page?.screen !== screen || page.onLinkClick !== onLinkClick || page.resolveSrc !== resolveSrc) {
    page = { mode: 'view', isSelectable: false, screen, small: undefined, presses, load, onLinkClick, resolveSrc };
    pages.set(presses, page);
  }
  return withSmall(page, small);
}

/** The most nodes one change takes before it shows its first part, with the rest a press away. */
const CHANGE_ROOM = 2_000;

/** One line of text takes at most 256 pieces. */
const MOST_WORDS = 240;
const knownWords = new WeakMap<Modified, { readonly mode: JinshuDiffMode; readonly words: readonly WordDiffSegment[] | null }>();
/** The words of a change, worked out once. */
function wordsOf(entry: Modified, mode: JinshuDiffMode): readonly WordDiffSegment[] | null {
  let known = knownWords.get(entry);
  if (known?.mode !== mode) {
    const words = wordChanges(entry, { mode });
    knownWords.set(entry, (known = { mode, words: mode === 'smart' && words && words.length > MOST_WORDS ? null : words }));
  }
  return known!.words;
}

/** A block's kind in words: a list by its style, a heading with its level. */
export function kindName(block: JinshuBlock): string {
  if (block.type === 'list') return jinshuText('@jinshu.blockType', { type: block.style });
  return jinshuText('@jinshu.blockType', { type: block.type.startsWith('x-') ? 'custom' : block.type, level: block.type === 'heading' ? block.level : 0 });
}

const NO_VALUE = new Set(['src', 'poster', 'cover', 'widths', 'highlightLines', 'chapters', 'subtitles', 'attributes']);

function valueText(key: string, value: unknown): string {
  if (value === undefined || value === null || value === '' || (Array.isArray(value) && value.length === 0)) {
    return key === 'defaultOpen' || key === 'headerRow' ? jinshuText('@jinshu.diff.value.flag', { on: 'no' }) : jinshuText('@jinshu.diff.value.none');
  }
  if (typeof value === 'boolean') return jinshuText('@jinshu.diff.value.flag', { on: value ? 'yes' : 'no' });
  if (key === 'tone') return jinshuText('@jinshu.calloutTone', { tone: String(value) });
  if (key === 'style') return jinshuText('@jinshu.blockType', { type: String(value) });
  if (key === 'size') return jinshuText('@jinshu.editor.block.imageSize', { size: String(value) });
  if (key === 'display') return jinshuText('@jinshu.editor.block.fileDisplay', { display: String(value) });
  if (key === 'seek') return jinshuText('@jinshu.diff.value.seek', { seek: String(value) });
  if (key === 'align' && Array.isArray(value)) return value.map(align => jinshuText('@jinshu.diff.value.align', { align })).join(', ');
  if (Array.isArray(value)) return plainText(value as readonly Inline[]);
  return String(value);
}

/** A changed attribute in words; nothing for one that only follows from another change. */
function attributeText({ key, before, after }: AttributeChange): string {
  const field = jinshuText('@jinshu.diff.field', { field: key });
  if (NO_VALUE.has(key) || (typeof after === 'object' && after !== null && !Array.isArray(after))) return jinshuText('@jinshu.diff.attribute.changed', { field });
  const was = valueText(key, before);
  const now = valueText(key, after);
  return was === now ? jinshuText('@jinshu.diff.attribute.changed', { field }) : jinshuText('@jinshu.diff.attribute', { field, before: was, after: now });
}

function itemParts({ runs, blocks, ...rest }: ListItem) {
  const children: JinshuBlock[] = [{ id: rest.id, type: 'paragraph', runs }, ...(blocks ?? [])];
  return { rest, children };
}

const narrowCache = new WeakMap<JinshuBlock, { readonly after: JinshuBlock; readonly made: readonly [JinshuBlock, JinshuBlock] }>();
/** Of two versions of a long list or table, the items or rows that differ: the rest is no part of the change. */
function narrowed(before: JinshuBlock, after: JinshuBlock): readonly [JinshuBlock, JinshuBlock] {
  let known = narrowCache.get(before);
  if (known?.after !== after) narrowCache.set(before, (known = { after, made: narrow(before, after) }));
  return known.made;
}
function narrow(before: JinshuBlock, after: JinshuBlock): readonly [JinshuBlock, JinshuBlock] {
  const differing = <T extends { readonly id: string }>(was: readonly T[], next: readonly T[], parts?: (item: T) => { rest: object }) => {
    const now = matchedIds(was, next);
    const text = (rows: readonly T[]) => new Map(rows.map(row => [row.id, JSON.stringify(row)]));
    const [a, b] = [text(was), text(now)];
    const shared = was.filter(row => b.has(row.id));
    const kept = now.filter(row => a.has(row.id));
    if (kept.some((row, i) => row.id !== shared[i].id || (parts && JSON.stringify(parts(row).rest) !== JSON.stringify(parts(shared[i]).rest)))) return [was, next] as const;
    const differs = (row: T) => a.get(row.id) !== b.get(row.id);
    return [was.filter(differs), next.filter((_, i) => differs(now[i]))] as const;
  };
  if (before.type === 'list' && after.type === 'list' && before.style !== 'ordered' && after.style !== 'ordered') {
    const [was, now] = differing(before.items, after.items, itemParts);
    if (was.length + now.length > 0) return [{ ...before, items: was }, { ...after, items: now }];
  }
  if (before.type === 'table' && after.type === 'table') {
    const [was, now] = differing(before.rows, after.rows);
    const withHead = (table: TableBlock, rows: TableBlock['rows']): TableBlock => ({
      ...table,
      rows: table.headerRow && table.rows[0] && !rows.includes(table.rows[0]) ? [table.rows[0], ...rows] : rows,
    });
    if (was.length + now.length > 0) return [withHead(before, was), withHead(after, now)];
  }
  return [before, after];
}

const innerCache = new WeakMap<Modified, readonly ChangeEntry[]>();
function innerChanges(entry: Modified): readonly ChangeEntry[] {
  let changes = innerCache.get(entry);
  if (!changes) {
    const pair = childrenOf(entry);
    changes = pair ? compareBlocks({ version: 1, blocks: pair[0] }, { version: 1, blocks: pair[1] }).entries.filter((child): child is ChangeEntry => child.kind !== 'unchanged') : [];
    innerCache.set(entry, changes);
  }
  return changes;
}

/** Flatten only when the enclosing records and each child's place survive the projection. */
function childrenOf({ before, after, attributeChanges }: Modified): readonly [readonly JinshuBlock[], readonly JinshuBlock[]] | null {
  if (before.type !== after.type) return null;
  const pair = (a: readonly JinshuBlock[], b: readonly JinshuBlock[]) => [a, matchedIds(a, b)] as const;
  if (before.type === 'audio' && after.type === 'audio') return pair(before.transcript ?? [], after.transcript ?? []);
  if (before.type === 'quote' || before.type === 'callout' || before.type === 'details') {
    // Attribute lines flatten titles and summaries to plain text.
    if (attributeChanges.some(c => (c.key === 'title' || c.key === 'summary') && [c.before, c.after].some(value =>
      Array.isArray(value) && value.some(run => !('text' in run) || Object.keys(run).length > 1)))) return null;
    if (after.type === before.type) return pair(before.blocks, after.blocks);
  }
  const grouped = <T extends { readonly id: string; readonly blocks?: readonly JinshuBlock[] }>(
    was: readonly T[], next: readonly T[], project: (group: T) => { rest: object; children: readonly JinshuBlock[] },
  ) => {
    const a = was.map(project);
    const b = matchedIds(was, next).map(project);
    if (a.length !== b.length || a.some((group, i) => group.children.length !== b[i].children.length || JSON.stringify(group.rest) !== JSON.stringify(b[i].rest))) return null;
    const sides = pair(a.flatMap(group => group.children), b.flatMap(group => group.children));
    return sides[0].every((child, i) => child.id === sides[1][i].id) ? sides : null;
  };
  if (before.type === 'columns' && after.type === 'columns') {
    return grouped(before.columns, after.columns, ({ blocks, ...rest }) => ({ rest, children: blocks }));
  }
  if (before.type === 'list' && after.type === 'list') {
    return grouped(before.items, after.items, itemParts);
  }
  return null;
}

const isEmptyBlock = (block: JinshuBlock) => (block.type === 'list' && block.items.length === 0) || (block.type === 'table' && block.rows.length === 0);

/** A change as it is read aloud, where struck and inserted words sound alike; none for one too long to be a name. */
export function spokenChange(before: string, after: string): string | undefined {
  if (before === after || before.length + after.length > 1000) return undefined;
  const reading = before.trim() === '' || after.trim() === ''
    ? jinshuText('@jinshu.editor.edit.holding', { name: jinshuText(after.trim() === '' ? '@jinshu.diff.removed' : '@jinshu.diff.added'), text: after || before })
    : jinshuText('@jinshu.diff.fromTo', { before, after });
  return isCut(reading) ? undefined : reading;
}

/** Words struck and inserted in their line; `spoken` says the change where neither can be heard. */
export function WordsText({ words, spoken, mono }: { readonly mono?: boolean; readonly words: readonly WordDiffSegment[]; readonly spoken?: string }) {
  const pieces = runPieces(words);
  if (pieces.length > 1) return <>{pieces.map((piece, index) => <WordsText key={index} words={piece} mono={mono} />)}</>;
  return (
    <text aria-label={spoken ?? spokenChange(
      words.filter(word => word.kind !== 'insert').map(word => word.text).join(''),
      words.filter(word => word.kind !== 'delete').map(word => word.text).join(''),
    )} className={cx(r.words.base, mono && r.words.code)}>
      {words.map((word, index) =>
        word.kind === 'equal' ? word.text : <span key={index} className={word.kind === 'delete' ? r.words.deleted : r.words.inserted}>{word.text}</span>,
      )}
    </text>
  );
}

/** Each piece needs a text node in addition to its runs. */
export const wordNodes = (words: readonly WordDiffSegment[]) => runPieces(words).reduce((sum, piece) => sum + piece.length + 1, 0);

const wordsIn = (entry: Modified) => {
  const lengthOf = (block: JinshuBlock) => ('runs' in block && Array.isArray(block.runs) ? plainText(block.runs as readonly Inline[]).length : block.type === 'code' ? block.code.length : block.type === 'math' ? block.latex.length : 0);
  return Math.min(MOST_WORDS, Math.ceil((lengthOf(entry.before) + lengthOf(entry.after)) / 3));
};

const shapes = new WeakMap<ChangeEntry, { readonly screen: Screen; readonly mode: JinshuDiffMode; readonly room: number; readonly shape: Shape }>();
/** What a change takes with its first part alone where it is longer than `room`; all of it where its `name` is among the `opened`. */
export function shapeOfChange(entry: ChangeEntry, screen: Screen, { mode = 'smart', room = CHANGE_ROOM, name = '', opened }: { readonly mode?: JinshuDiffMode; readonly room?: number; readonly name?: string; readonly opened?: ReadonlySet<string> } = {}): Shape {
  // Something in it is open: too rare to be kept.
  if (opened && [...opened].some(each => each.startsWith(name))) return measure(entry, screen, mode, opened.has(name) ? Infinity : room, room, name, opened);
  let known = shapes.get(entry);
  if (known?.screen !== screen || known.mode !== mode || known.room !== room) shapes.set(entry, (known = { screen, mode, room, shape: measure(entry, screen, mode, room, room, name, undefined) }));
  return known.shape;
}

/** `most` is what it shows now, `room` what those in it show at first. */
function measure(entry: ChangeEntry, screen: Screen, mode: JinshuDiffMode, most: number, room: number, name: string, opened: ReadonlySet<string> | undefined): Shape {
  const partsOf = (blocks: readonly JinshuBlock[], each: number) => {
    const rows = blocks.map(block => shapeOf(clip(block, each, screen)?.block ?? block, screen));
    const hidden = blocks.reduce((sum, block, i) => sum + shapeOf(block, screen).all.nodes - rows[i].all.nodes, 0);
    return { rows, hidden };
  };
  if (entry.kind !== 'modified') return shape(CHANGE_FRAME, partsOf([entry.block], most));
  const frame = { ...CHANGE_FRAME, nodes: CHANGE_FRAME.nodes + entry.attributeChanges.length };
  const inner = mode === 'block' ? [] : innerChanges(entry);
  if (inner.length > 0) {
    const all = inner.map(child => shapeOfChange(child, screen, { mode, room, name: innerName(name, child), opened }));
    const rows = firstOf(all, most, child => child.all.nodes);
    return shape(frame, { rows, isList: isLong(rows, row => row), hidden: all.slice(rows.length).reduce((sum, child) => sum + child.all.nodes + child.hidden, 0) });
  }
  if (mode === 'inline') {
    const words = wordsOf(entry, mode);
    if (words) {
      const length = words.reduce((sum, word) => sum + lettersOf(word.text), 0);
      return shape({ nodes: frame.nodes + wordNodes(words), px: frame.px + screen.linePx * Math.ceil(length / screen.line) });
    }
  }
  const { rows, hidden } = partsOf(narrowed(entry.before, entry.after).filter(block => !isEmptyBlock(block)), most / 2);
  // Its words are told apart in place of the two texts, if it is one.
  const words = mode !== 'smart' ? 0 : wordsIn(entry) - rows.reduce((sum, { all }) => sum + all.nodes, 0);
  return shape(frame, { rows: words > 0 ? [shape({ nodes: words, px: 0 }, { id: entry.id, small: { nodes: 0, px: 0 } }), ...rows] : rows, hidden });
}

const innerName = (name: string, { kind, id }: ChangeEntry) => `${name}/${kind}-${id}`;

/** Shows the rest of a change, or only its first part again. */
export function ShowAll({ count, unit, isOpen, onToggle }: { readonly count: number; readonly unit: Clipped['unit']; readonly isOpen: boolean; readonly onToggle: () => void }): JSX.Element {
  return (
    <button aria-expanded={isOpen} onClick={onToggle} className={r.expand.base}>
      <text className={r.expandText.base}>{isOpen ? jinshuText('@jinshu.diff.showLess') : jinshuText('@jinshu.diff.showAll', { count, unit })}</text>
    </button>
  );
}

export interface DiffChangeProps {
  readonly entry: ChangeEntry;
  /** @default 'smart' */
  readonly mode?: JinshuDiffMode;
  readonly labels?: JinshuDiffLabels;
  readonly id?: string;
  readonly isFocused?: boolean;
  /** At the end of its first line: what can be done with this one change. */
  readonly actions?: Child;
  /** Inside the card of the block that holds it. */
  readonly isInner?: boolean;
  /** The nodes it may take; a longer one shows its first part, with the rest a press away. */
  readonly room?: number;
  readonly page: ChangePage;
  /** What it is called among what the page has opened. */
  readonly name: string;
}

export function DiffChange({ entry, mode = 'smart', labels, id, isFocused = false, actions, isInner = false, room = CHANGE_ROOM, page, name }: DiffChangeProps) {
  const isOpen = isPressed(page.presses, name);
  const toggle = () => press(page.presses, name, !isOpen);
  const moved = entry.kind === 'moved' ? entry : entry.kind === 'modified' ? entry.moved : undefined;
  const block = entry.kind === 'modified' ? entry.after : entry.block;
  const details = entry.kind === 'modified' && (mode === 'block' || !innerChanges(entry).length) ? inlineChanges(entry, wordsOf(entry, mode)) : undefined;
  const attributes = entry.kind === 'modified' ? entry.attributeChanges.map(attributeText) : [];
  if (details?.links) attributes.push(attributeText({ key: 'link', ...details.links }));
  const header = !isInner || entry.kind !== 'modified' || entry.typeChanged || entry.marksChanged || moved || details?.formatting || details?.formula;
  return (
    <view id={id} className={cx(isInner && entry.kind === 'modified' ? r.change.inner : r.change.kind[entry.kind], isFocused && r.change.focused)}>
      {header && <view className={r.changeHeader.base}>
        <view className={r.changeHeader.badges}>
          {entry.kind === 'added' && <Badge label={jinshuText('@jinshu.diff.added')} tone="success" size="sm" />}
          {entry.kind === 'removed' && <Badge label={jinshuText('@jinshu.diff.removed')} tone="danger" size="sm" />}
          {entry.kind === 'modified' && <Badge label={jinshuText('@jinshu.diff.modified')} tone="accent" size="sm" />}
          {moved && <Badge label={jinshuText('@jinshu.diff.moved', { from: moved.fromIndex + 1, to: moved.toIndex + 1 })} tone="info" size="sm" />}
          <text className={r.changeKind.base}>
            {entry.kind === 'modified' && entry.typeChanged ? `${kindName(entry.before)} → ${kindName(entry.after)}` : kindName(block)}
          </text>
          {details?.formula && <Badge label={jinshuText('@jinshu.diff.formulaChanged')} tone="info" size="sm" />}
          {details?.formatting && <Badge label={jinshuText('@jinshu.diff.marksChanged')} tone="info" size="sm" />}
        </view>
        {actions}
      </view>}
      {entry.kind === 'modified' ? (
        <ModifiedBody entry={entry} mode={mode} labels={labels} isPlain={attributes.length > 0} room={room} page={page} name={name} isOpen={isOpen} onToggle={toggle} />
      ) : (
        <view className={entry.kind === 'removed' ? r.removedBlock.base : undefined}>
          <PartOfBlock block={entry.block} room={room} page={page} isOpen={isOpen} />
          <MoreOfBlock parts={[clip(entry.block, room, page.screen)]} isOpen={isOpen} onToggle={toggle} />
        </view>
      )}
      {attributes.length > 0 && (
        <view className={r.attributes.base}>
          {attributes.map((text, index) => <text key={index} className={r.attribute.base}>{lineOf(text)}</text>)}
        </view>
      )}
    </view>
  );
}

/** A change of the document's own title or front matter. */
export function TextChangeCard({ field, change, mode, labels, id, isFocused }: {
  readonly field: 'title' | 'frontMatter';
  readonly change: TextChange;
  readonly mode: JinshuDiffMode;
  readonly labels?: JinshuDiffLabels;
  readonly id: string;
  readonly isFocused: boolean;
}) {
  const { before, after } = change;
  const kind = !before ? 'added' : !after ? 'removed' : 'modified';
  const words = kind === 'modified' ? textWords(before, after, { mode }) : null;
  return (
    <view id={id} className={cx(r.change.kind[kind], isFocused && r.change.focused)}>
      <view className={r.changeHeader.base}>
        <view className={r.changeHeader.badges}>
          <Badge label={jinshuText(kind === 'added' ? '@jinshu.diff.added' : kind === 'removed' ? '@jinshu.diff.removed' : '@jinshu.diff.modified')} tone={kind === 'added' ? 'success' : kind === 'removed' ? 'danger' : 'accent'} size="sm" />
          <text className={r.changeKind.base}>{jinshuText('@jinshu.diff.field', { field })}</text>
        </view>
      </view>
      {kind !== 'modified' ? (
        drawText(before || after, r.words.base)
      ) : words && (mode === 'inline' || words.length <= MOST_WORDS) ? (
        <WordsText words={words} spoken={nameWith('@jinshu.diff.fromTo', { before, after })} />
      ) : (
        <view className={r.sides.base}>
          <view className={r.side.before}>
            <text className={r.sideLabel.before}>{labels?.before ?? jinshuText('@jinshu.diff.before')}</text>
            {drawText(before, r.words.base)}
          </view>
          <view className={r.side.after}>
            <text className={r.sideLabel.after}>{labels?.after ?? jinshuText('@jinshu.diff.after')}</text>
            {drawText(after, r.words.base)}
          </view>
        </view>
      )}
    </view>
  );
}

/** What of a changed block differs: its words, else the block before and after. */
function ModifiedBody({ entry, mode, labels, isPlain, room, page, name, isOpen, onToggle }: {
  readonly entry: Modified;
  readonly mode: JinshuDiffMode;
  readonly labels?: JinshuDiffLabels;
  readonly isPlain: boolean;
  readonly room: number;
  readonly page: ChangePage;
  readonly name: string;
  readonly isOpen: boolean;
  readonly onToggle: () => void;
}) {
  const { screen, small, presses } = page;
  const words = wordsOf(entry, mode);
  if (words) {
    const mono = [entry.before.type, entry.after.type].some(type => type === 'code' || type === 'math');
    if (isPlain && words.every(word => word.kind === 'equal') && !entry.typeChanged && entry.after.type !== 'heading') return null;
    return <WordsText mono={mono} words={mode === 'smart' && small?.has(entry.id) ? wholeWords(words) : words} />;
  }
  const inner = mode === 'block' ? [] : innerChanges(entry);
  if (inner.length > 0) {
    const shapeIn = (child: ChangeEntry) => shapeOfChange(child, screen, { mode, room, name: innerName(name, child), opened: presses.opened.current });
    const first = firstOf(inner, room, child => shapeIn(child).all.nodes);
    const shown = isOpen ? inner : first;
    const long = isLong(shown, shapeIn);
    return (
      <>
        <Rows
          isLong={long}
          items={shown}
          sizes={long ? sizesOf(shown, screen, shapeIn, small) : undefined}
          load={page.load}
          keyOf={child => `${child.kind}-${child.id}`}
          renderRow={child => <DiffChange key={`${child.kind}-${child.id}`} entry={child} mode={mode} labels={labels} room={room} page={page} name={innerName(name, child)} isInner />}
        />
        {first.length < inner.length && <ShowAll count={inner.length} unit={entry.after.type === 'list' ? 'item' : 'block'} isOpen={isOpen} onToggle={onToggle} />}
      </>
    );
  }
  const [before, after] = narrowed(entry.before, entry.after);
  const half = Math.round(room / 2);
  return (
    <view className={r.sides.base}>
      {!isEmptyBlock(before) && (
        <view className={r.side.before}>
          <text className={r.sideLabel.before}>{labels?.before ?? jinshuText('@jinshu.diff.before')}</text>
          <PartOfBlock block={before} room={half} page={page} isOpen={isOpen} />
        </view>
      )}
      {!isEmptyBlock(after) && (
        <view className={r.side.after}>
          <text className={r.sideLabel.after}>{labels?.after ?? jinshuText('@jinshu.diff.after')}</text>
          <PartOfBlock block={after} room={half} page={page} isOpen={isOpen} />
        </view>
      )}
      <MoreOfBlock parts={[clip(before, half, screen), clip(after, half, screen)]} isOpen={isOpen} onToggle={onToggle} />
    </view>
  );
}

/** The words of a change as the whole text struck and the whole text put in. */
function wholeWords(words: readonly WordDiffSegment[]): readonly WordDiffSegment[] {
  const without = (kind: 'insert' | 'delete') => words.filter(word => word.kind !== kind).map(word => word.text).join('');
  return [{ kind: 'delete', text: without('insert') }, { kind: 'insert', text: ` ${without('delete')}` }];
}

function PartOfBlock({ block, room, page, isOpen }: { readonly block: JinshuBlock; readonly room: number; readonly page: ChangePage; readonly isOpen: boolean }) {
  return <BlockBody block={isOpen ? block : clip(block, room, page.screen)?.block ?? block} ctx={page} />;
}

function MoreOfBlock({ parts, isOpen, onToggle }: { readonly parts: readonly (Clipped | null)[]; readonly isOpen: boolean; readonly onToggle: () => void }) {
  const most = parts.reduce<Clipped | null>((max, part) => (part && (!max || part.count > max.count) ? part : max), null);
  return most && <ShowAll count={most.count} unit={most.unit} isOpen={isOpen} onToggle={onToggle} />;
}
