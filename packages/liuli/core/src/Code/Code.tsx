import { cx, useLocal, useView, type Child } from '@lingxia/view';
import { CopyButton } from '../CopyButton/CopyButton';
import { Glyph } from '../internal/Glyph';
import { liuliText } from '../i18n/text';
import { codeRecipe as r } from './Code.recipe';
import { diffKinds, type LineKind } from './diff';
import { highlight } from './highlight';
import { codeColumn, linesOf, type Run } from './lines';
import { dataOf } from '../internal/data';

export interface CodeProps {
  /** The code: a command, a file name, a value to type exactly. */
  text: string;
  'data-testid'?: string;
}

/** A few words of code inside a sentence. It goes in a `<text>`, among its words. */
export function Code({ text, 'data-testid': testId, ...attributes }: CodeProps) {
  return <span data-testid={testId} {...dataOf(attributes)} className={r.inline.base}>{text}</span>;
}

/** Wrapped code has no line columns: numbers, signs and marks are one line high, and a wrapped line is several. */
/** Whether the code can be selected. */
export type CodeBlockUserSelect = 'text' | 'none';

export type CodeBlockDiffLayout = 'unified' | 'split';

export type CodeBlockLayout =
  | {
      /** Numbers each line in a gutter before the code. @default false */
      hasLineNumbers?: boolean;
      /** The first line's number, so an excerpt shows its lines' numbers in the file. Below 1 reads as 1. @default 1 */
      startLineNumber?: number;
      /** Lines to mark, by the numbers the gutter shows (see `startLineNumber`). A number outside the code marks nothing; in a diff an added or removed line keeps its own tint. */
      highlightLines?: readonly number[];
      /**
       * Reads the code as a unified diff: a line starting `+` is added and `-` removed, `@@` starts a hunk, and a
       * `--- `/`+++ ` pair just before one names the files. The sign sits in its own column; a copy and the
       * app's action still get the whole text, signs included. @default false
       */
      diff?: boolean;
      /**
       * In a diff, the unchanged lines kept beside each change; a longer unchanged run folds into a row that shows it
       * when pressed. A run is folded only when that hides at least three lines. @default 3
       */
      contextLines?: number;
      /**
       * A diff as one column of changes, or `split`: the old file beside the new, each numbered from the hunk
       * headers, a removed line facing the line that replaced it. Split is drawn on a wide screen; a phone shows
       * the unified diff. @default 'unified'
       */
      diffLayout?: CodeBlockDiffLayout;
      /** Long lines wrap at the block's width instead of scrolling sideways. @default false */
      wrapped?: false;
    }
  | {
      wrapped: true;
      hasLineNumbers?: never;
      startLineNumber?: never;
      highlightLines?: never;
      diff?: never;
      contextLines?: never;
      diffLayout?: never;
    };

export type CodeBlockProps = CodeBlockLayout & {
  /** The code, with its own line breaks and indentation. */
  code: string;
  /** Names the block for assistive tech: "Shell command", "Example response". */
  label: string;
  /** Shown over the code: a file name, a language. */
  title?: string;
  /**
   * Colours the code by its language's grammar: `ts`, `tsx`, `js`, `json`, `css`, `html`, `xml`, `python`, `bash`, `yaml`, `toml`,
   * `rust`, `kotlin`, `swift`, `java`, `go`, `c`, `cpp` or `sql`, by name or file extension. Any other stays plain.
   */
  language?: string;
  /** A copy button at the end of the title's line that puts the code on the clipboard, signs and all in a diff. @default true */
  hasCopyButton?: boolean;
  /** Runs after a copy, with the code: to count copies, not to copy. */
  onCopy?: (code: string) => void;
  /** At the end of the title's line, before the copy button: a Button or IconButton the app draws. */
  action?: Child;
  /** The code area's tallest height, in points; longer code scrolls inside it, under the title's line. */
  maxHeight?: number;
  /**
   * Shows only the first lines of longer code, with a button under them that shows the rest and folds it again.
   * Code at most two lines longer is shown whole: a button would hide less than it takes. Copying gets the whole code.
   */
  collapsedLines?: number;
  /** `text` lets people select and copy the code; `none` leaves it to the copy button. @default 'text' */
  userSelect?: CodeBlockUserSelect;
  className?: string;
  'data-testid'?: string;
};

const signs: Record<LineKind, string> = { context: ' ', added: '+', removed: '-', header: ' ' };

/** A row the block draws: a line by its index, or unchanged lines `from`..`to` (exclusive) folded into one. */
type Row = { line: number; from?: never; to?: never } | { line?: never; from: number; to: number };

/** A diff's rows: each unchanged run keeps `context` lines beside a change, and the rest folds unless it is opened. */
function diffRows(kinds: readonly LineKind[], context: number, opened: readonly number[]): Row[] {
  const rows: Row[] = [];
  for (let start = 0; start < kinds.length;) {
    if (kinds[start] !== 'context') { rows.push({ line: start }); start += 1; continue; }
    let end = start;
    while (end < kinds.length && kinds[end] === 'context') end += 1;
    // The diff's own start and end need no context on their outer side.
    const from = start === 0 ? 0 : Math.min(end, start + context);
    const to = end === kinds.length ? Math.max(from, end) : Math.max(from, end - context);
    const keep = (a: number, b: number) => { for (let line = a; line < b; line += 1) rows.push({ line }); };
    if (to - from >= 3 && !opened.includes(from)) { keep(start, from); rows.push({ from, to }); keep(to, end); }
    else keep(start, end);
    start = end;
  }
  return rows;
}

/** A split diff's row: a folded run, a hunk header across both sides, or a line on either side or both. */
type SplitRow = { from: number; to: number; header?: never; old?: never; new?: never } | { header: number; from?: never; to?: never; old?: never; new?: never } | { old?: number; new?: number; from?: never; to?: never; header?: never };

/** Rows side by side: an unchanged line on both; a change's removed lines facing its added ones in order, the shorter side padded. */
function splitRows(rows: readonly Row[], kinds: readonly LineKind[]): SplitRow[] {
  const out: SplitRow[] = [];
  const changed = (row: Row | undefined) => row?.line !== undefined && (kinds[row.line] === 'added' || kinds[row.line] === 'removed');
  for (let index = 0; index < rows.length;) {
    const row = rows[index];
    if (row.line === undefined) { out.push({ from: row.from, to: row.to }); index += 1; continue; }
    if (kinds[row.line] === 'header') { out.push({ header: row.line }); index += 1; continue; }
    if (kinds[row.line] === 'context') { out.push({ old: row.line, new: row.line }); index += 1; continue; }
    const removed: number[] = [], added: number[] = [];
    for (; changed(rows[index]); index += 1) (kinds[rows[index].line!] === 'removed' ? removed : added).push(rows[index].line!);
    for (let at = 0; at < Math.max(removed.length, added.length); at += 1) out.push({ old: removed[at], new: added[at] });
  }
  return out;
}

/** Each line's number in the old file and in the new, restarted by each `@@ -a +b @@`; a line missing from a side has none. */
function sideNumbers(all: readonly string[], kinds: readonly LineKind[], first: number) {
  let [old, next] = [first, first];
  const numbers = { old: [] as (number | undefined)[], new: [] as (number | undefined)[] };
  all.forEach((line, index) => {
    const hunk = kinds[index] === 'header' ? /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line) : null;
    if (hunk) [old, next] = [Number(hunk[1]), Number(hunk[2])];
    numbers.old.push(kinds[index] === 'context' || kinds[index] === 'removed' ? old++ : undefined);
    numbers.new.push(kinds[index] === 'context' || kinds[index] === 'added' ? next++ : undefined);
  });
  return numbers;
}

/**
 * Lines of code as they were written: fixed-width and scrolling sideways, or wrapped at the block's width. With
 * numbers, a diff or marked lines, each line's tint is a row behind the code, one line high, so the code stays one
 * text to select.
 */
export function CodeBlock(props: CodeBlockProps) {
  const {
    code,
    label,
    title,
    language,
    hasCopyButton = true,
    onCopy,
    action,
    maxHeight,
    collapsedLines,
    userSelect = 'text',
    className,
    'data-testid': testId, ...rest
  } = props;
  const { hasLineNumbers = false, startLineNumber = 1, highlightLines, diff = false, contextLines = 3, diffLayout = 'unified', wrapped = false, ...attributes } = rest;
  const isWide = useView().env.sizeClass === 'regular';
  const isSplit = diff && diffLayout === 'split' && isWide;
  const all = code.split('\n');
  const opened = useLocal<readonly number[]>([]);
  const allKinds = diff ? diffKinds(all) : undefined;
  const allRows: Row[] = allKinds ? diffRows(allKinds, Math.max(0, Math.floor(contextLines)), opened.value) : all.map((_, line) => ({ line }));
  const shownLines = Math.max(1, Math.floor(collapsedLines ?? Infinity));
  const isFoldable = allRows.length > shownLines + 2;
  const open = useLocal(false);
  const isFolded = isFoldable && !open.value;
  // Folded, the lines below are not drawn at all; the grammar still reads the whole code, so a fold mid-string colours right.
  const rows = isFolded ? allRows.slice(0, shownLines) : allRows;
  const first = Math.max(1, Math.floor(startLineNumber));
  const marked = new Set(highlightLines ?? []);
  // A change keeps its own tint under a mark: in some packs the accent's tint is close to the removal's.
  const isChange = (kind: LineKind) => kind === 'added' || kind === 'removed';
  // A folded run is tinted as a hunk's header is: not code.
  const kinds: LineKind[] = rows.map(row => (row.line === undefined ? 'header' : allKinds?.[row.line] ?? 'context'));
  const isMarked = (row: Row) => row.line !== undefined && marked.has(first + row.line);
  const isLined = hasLineNumbers || diff || rows.some(isMarked);
  const text = cx(r.text.base, wrapped && !isLined ? r.text.wrapped : r.text.unwrapped, userSelect === 'text' && r.text.selectable);
  // A diff's header lines are not code: they are left out of the grammar's reading and drawn quiet.
  const read = all.map((line, index) => (allKinds?.[index] === 'header' ? '' : diff ? line.slice(1) : line));
  const colored = linesOf(highlight(read.join('\n'), language), all.length);
  const codeLines: Run[][] = rows.map((row, index) => {
    const end = index < rows.length - 1 ? '\n' : '';
    if (row.line === undefined) return end === '' ? [] : [{ text: end }];
    if (kinds[index] === 'header') return [{ text: all[row.line] + end, isHeader: true }];
    const runs = colored[row.line].map(run => ({ text: run.text, token: run.kind }));
    // The last line drawn ends without its break, as the code's own last line does.
    if (end === '' && runs.length > 0 && runs[runs.length - 1].text.endsWith('\n')) runs[runs.length - 1] = { ...runs[runs.length - 1], text: runs[runs.length - 1].text.slice(0, -1) };
    return runs;
  });
  // Lines that run on under an edge fade there, so a cut line reads as more to scroll to.
  const edges = useLocal<{ start: boolean; end: boolean }>({ start: true, end: true });
  const under = !edges.value.start && !edges.value.end ? 'both' : !edges.value.start ? 'start' : !edges.value.end ? 'end' : undefined;
  const sideways = { onScrollEdge: ({ edge, at }: { edge: 'start' | 'end'; at: boolean }) => edges.set({ ...edges.value, [edge]: at }) };
  const marks = (each: (kind: LineKind, line: number) => string) =>
    rows.map((row, index) => [{ text: `${row.line === undefined ? '' : each(kinds[index], row.line)}${index < rows.length - 1 ? '\n' : ''}`, mark: kinds[index] }]);
  const unfold = (from: number, to: number) => (
    <button
      key={`${from}`}
      onClick={() => opened.set([...opened.value, from])}
      data-testid={testId && `${testId}-unfold-${first + from}`}
      className={r.run.base}
    >
      <Glyph name="more" side={16} className={r.runIcon.base} />
      <text className={r.runLabel.base}>{liuliText('@liuli.code.showUnchanged', { count: to - from })}</text>
    </button>
  );
  const split = () => {
    const pairs = splitRows(rows, allKinds!);
    const numbers = sideNumbers(all, allKinds!, first);
    const end = (index: number) => (index < pairs.length - 1 ? '\n' : '');
    // A line's runs without its own break, so it can sit on any row.
    const runsOf = (line: number): Run[] => colored[line].map(run => ({ text: run.text.replace(/\n$/, ''), token: run.kind })).filter(run => run.text !== '');
    const side = (which: 'old' | 'new') => {
      const kind = (pair: SplitRow): LineKind | 'filler' => (pair.from !== undefined || pair.header !== undefined ? 'header' : pair[which] === undefined ? 'filler' : allKinds![pair[which]!]);
      const sign = which === 'old' ? '-' : '+';
      const column = (each: (pair: SplitRow, kind: LineKind | 'filler') => string) =>
        pairs.map((pair, index) => { const k = kind(pair); return [{ text: `${each(pair, k)}${end(index)}`, mark: k === 'filler' ? 'context' as const : k }]; });
      const code: Run[][] = pairs.map((pair, index) => {
        const line = pair[which];
        if (pair.header !== undefined) return [{ text: (which === 'old' ? all[pair.header] : '') + end(index), isHeader: true }];
        const runs = line === undefined ? [] : runsOf(line);
        return end(index) === '' ? runs : [...runs, { text: '\n' }];
      });
      return (
        <scroll className={cx(r.scroll.lined, r.split.side, which === 'new' && r.split.after)} data-testid={testId && `${testId}-${which}`}>
          <view className={r.lines.base}>
            <view aria-hidden className={r.tints.base}>
              {pairs.map((pair, index) => <view key={`${index}`} className={cx(r.tint.base, r.tint[kind(pair)])} />)}
            </view>
            {codeColumn(r.gutter.base, column((pair, k) => (k === 'filler' || pair[which] === undefined ? '' : `${numbers[which][pair[which]!]}`)), true)}
            {codeColumn(cx(r.signs.base, r.signs.numbered), column((_, k) => (k === 'added' || k === 'removed' ? sign : ' ')), true)}
            {codeColumn(cx(text, r.text.lined, r.text.afterSign), code)}
            {which === 'old' && pairs.some(pair => pair.from !== undefined) && (
              <view className={r.runs.base}>
                {pairs.map((pair, index) => (pair.from === undefined ? <view key={`${index}`} className={r.runGap.base} /> : unfold(pair.from, pair.to!)))}
              </view>
            )}
          </view>
        </scroll>
      );
    };
    return <view className={r.split.base}>{side('old')}{side('new')}</view>;
  };
  const body = isSplit ? split() : isLined ? (
    <scroll className={cx(r.scroll.lined, under && r.scroll.more[under])} {...sideways}>
      <view className={r.lines.base}>
        <view aria-hidden className={r.tints.base}>
          {kinds.map((kind, index) => (
            <view key={`${index}`} className={cx(r.tint.base, isMarked(rows[index]) && !isChange(kind) ? r.tint.highlighted : r.tint[kind])} />
          ))}
        </view>
        {hasLineNumbers && codeColumn(r.gutter.base, marks((_, line) => `${first + line}`), true)}
        {diff && codeColumn(cx(r.signs.base, hasLineNumbers && r.signs.numbered), marks(kind => signs[kind]))}
        {codeColumn(cx(text, r.text.lined, diff ? r.text.afterSign : r.text.start), codeLines)}
        {rows.some(row => row.line === undefined) && (
          // Over the code, a folded run's row is the button that shows it; the other rows let presses and selection through.
          <view className={r.runs.base}>
            {rows.map((row, index) => (row.line !== undefined ? <view key={`${index}`} className={r.runGap.base} /> : unfold(row.from, row.to)))}
          </view>
        )}
      </view>
    </scroll>
  ) : wrapped ? (
    <view className={r.wrap.base}>{codeColumn(text, codeLines)}</view>
  ) : (
    <scroll className={cx(r.scroll.base, under && r.scroll.more[under])} {...sideways}>
      {codeColumn(text, codeLines)}
    </scroll>
  );
  return (
    <view role="group" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.block.base, className)}>
      {(title !== undefined || action !== undefined || hasCopyButton) && (
        <view className={r.header.base}>
          <text className={r.title.base}>{title ?? ''}</text>
          {action}
          {hasCopyButton && <CopyButton text={code} onCopy={onCopy} data-testid={testId && `${testId}-copy`} />}
        </view>
      )}
      {maxHeight === undefined ? body : (
        <scroll className={r.capped.base} style={{ maxHeight: Math.max(0, maxHeight) }}>{body}</scroll>
      )}
      {isFoldable && (
        <view className={r.fold.base}>
          <button aria-expanded={open.value} onClick={() => open.set(!open.value)} data-testid={testId && `${testId}-more`} className={r.more.base}>
            <text className={r.moreLabel.base}>{open.value ? liuliText('@liuli.showFewer') : liuliText('@liuli.code.showLines', { count: all.length })}</text>
            <Glyph name={open.value ? 'chevron-up' : 'chevron-down'} side={16} className={r.moreIcon.base} />
          </button>
        </view>
      )}
    </view>
  );
}
