import { cx, useLocal, useRef, type Child } from '@lingxia/view';
import { CodeBlock } from '../Code/Code';
import { liuliText } from '../i18n/text';
import { Table, type TableColumn } from '../Table/Table';
import { markdownRecipe as r } from './Markdown.recipe';
import { parseMarkdown, plainText, type MarkdownBlock, type MarkdownRun } from './parse';
import { dataOf } from '../internal/data';
import { isTightTitle, titleRecipe } from '../internal/title';

export type MarkdownSize = 'sm' | 'md';
/** Whether the text can be selected. */
export type MarkdownUserSelect = 'text' | 'none';

export interface MarkdownProps {
  /** The Markdown text: headings, paragraphs, emphasis, links, lists with tasks, quotes, code, rules, tables and footnotes. */
  source: string;
  /** Runs with a pressed link's address; the app opens it. Without it links are drawn as plain text. */
  onLinkClick?: (href: string) => void;
  /** The heading level a `#` gets, so the text fits under the page's own headings. @default 2 */
  topHeadingLevel?: 1 | 2 | 3 | 4 | 5 | 6;
  /** What a screen reader hears for a ticked task's mark. Defaults to "Done" in the page's language. */
  taskDoneLabel?: string;
  /** What a screen reader hears for an empty task's mark. Defaults to "Not done" in the page's language. */
  taskOpenLabel?: string;
  /** `text` lets people select and copy the text; `none` for text that is pressed, not read. @default 'text' */
  userSelect?: MarkdownUserSelect;
  /** A copy button on each code block, as CodeBlock draws it, under a header with the fence's language. @default true */
  hasCodeCopyButton?: boolean;
  /** `sm` for a comment or a card. @default 'md' */
  size?: MarkdownSize;
  /** Still being written: its last block fills its lines as the words come, and divides them well once the next one starts or it is done. @default false */
  streaming?: boolean;
  className?: string;
  'data-testid'?: string;
}

const superscript = '⁰¹²³⁴⁵⁶⁷⁸⁹';
// A note's number raised, in the digits fonts draw raised, since a run cannot leave the line's baseline.
const raised = (number: number) => [...String(number)].map(digit => superscript[Number(digit)]).join('');

const tick = [{ d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' }] as const;

/** Markdown drawn as Liuli text: for a message, a note, a help page. It shows text; it does not edit it. */
export function Markdown({
  source, onLinkClick, topHeadingLevel = 2, taskDoneLabel = liuliText('@liuli.markdown.taskDone'), taskOpenLabel = liuliText('@liuli.markdown.taskOpen'), userSelect = 'text', hasCodeCopyButton = true, size = 'md', streaming = false, className, 'data-testid': testId, ...attributes
}: MarkdownProps) {
  // Parsed once per source, so a render that leaves the text alone skips the parse.
  const parsed = useRef<{ source: string; result: ReturnType<typeof parseMarkdown> } | null>(null);
  const { blocks, notes } = (parsed.current?.source === source ? parsed.current : (parsed.current = { source, result: parseMarkdown(source) })).result;
  const marks = (run: MarkdownRun) => cx(run.isStrong && r.run.strong, run.isEmphasis && r.run.emphasis, run.isStruck && r.run.struck, run.isCode && r.run.code);
  // Runs of one link are gathered into it: a link is one target with one name, and links do not nest.
  const inline = (runs: readonly MarkdownRun[]): Child[] => {
    const out: Child[] = [];
    for (let at = 0; at < runs.length;) {
      const href = runs[at].href;
      let end = at + 1;
      while (href !== undefined && end < runs.length && runs[end].href === href) end += 1;
      const spans = runs.slice(at, end).map((run, index) => {
        if (run.note !== undefined) return <span key={String(at + index)} className={r.reference.base}>{raised(run.note)}</span>;
        const classes = marks(run);
        return classes === '' ? run.text : <span key={String(at + index)} className={classes}>{run.text}</span>;
      });
      if (href !== undefined && onLinkClick) out.push(<link key={`link-${at}`} onClick={() => onLinkClick(href)} className={r.link.base}>{spans}</link>);
      else out.push(...spans);
      at = end;
    }
    return out;
  };

  const column = (blocks: readonly MarkdownBlock[], isGrowing: boolean) => blocks.map((each, index) => block(each, String(index), index === 0, index === blocks.length - 1, isGrowing && index === blocks.length - 1));
  // `isGrowing`: words may still be added to it, so those already read must not move.
  const block = (each: MarkdownBlock, key: string, isFirst: boolean, isLast: boolean, isGrowing: boolean): Child => {
    if (each.type === 'heading') {
      const level = Math.min(6, topHeadingLevel + each.level - 1) as 1 | 2 | 3 | 4 | 5 | 6;
      const step = Math.min(4, each.level) as 1 | 2 | 3 | 4;
      return <text key={key} dir="auto" role="heading" aria-level={level} className={cx(r.heading.base, isGrowing ? r.growing.base : r.heading.whole, isTightTitle(plainText(each.runs)) && titleRecipe.tight, r.heading.level[step], !isFirst && r.heading.above[size][step], !isLast && r.heading.below[size])}>{inline(each.runs)}</text>;
    }
    // Each block reads in its own text's direction: an English agreement on a Hebrew
    // page keeps its full stops at the end, as the Web's `dir="auto"` does.
    if (each.type === 'paragraph') return <text key={key} dir="auto" className={cx(r.paragraph.base, r.paragraph.size[size], isGrowing && r.growing.base)}>{inline(each.runs)}</text>;
    if (each.type === 'image') return <MarkdownImage key={key} src={each.src} alt={each.alt} className={cx(r.paragraph.base, r.paragraph.size[size])} />;
    if (each.type === 'rule') return <view key={key} aria-hidden className={r.rule.base} />;
    // A quote's bar stands on the side its own text starts, like a list's markers.
    if (each.type === 'quote') return <view key={key} dir="auto" className={r.quote.base}>{column(each.blocks, isGrowing)}</view>;
    if (each.type === 'code') {
      const language = each.language || undefined;
      return (
        <CodeBlock
          key={key}
          code={each.text}
          language={language}
          title={language}
          label={language ?? liuliText('@liuli.code')}
          hasCopyButton={hasCodeCopyButton}
          userSelect={userSelect}
          data-testid={testId && `${testId}-code-${key}`}
        />
      );
    }
    if (each.type === 'list') {
      return (
        // A list reads in its text's direction like any block, so its markers sit on
        // the side that text starts from.
        <view key={key} role="list" dir="auto" className={r.list.base}>
          {each.items.map((item, index) => (
            <view key={String(index)} role="listitem" className={r.item.base}>
              {item.isDone === undefined
                ? <text aria-hidden className={cx(r.marker.base, r.paragraph.size[size])}>{each.isOrdered ? `${each.start + index}.` : '•'}</text>
                : (
                  <view role="img" aria-label={item.isDone ? taskDoneLabel : taskOpenLabel} className={cx(r.taskSlot.base, r.taskSlot.size[size])}>
                    <text aria-hidden className={cx(r.taskGhost.base, r.paragraph.size[size])}>{'\u200B'}</text>
                    <view className={cx(r.task.base, r.task.size[size], item.isDone ? r.task.done : r.task.open)}>
                      {item.isDone && <vector aria-hidden paths={tick} viewBox={[0, 0, 16, 16]} className={r.task.tick[size]} />}
                    </view>
                  </view>
                )}
              <view className={r.itemBody.base}>{column(item.blocks, isGrowing && index === each.items.length - 1)}</view>
            </view>
          ))}
        </view>
      );
    }
    // A table: its cells keep their marks and links, and are read as their plain text.
    const columns: TableColumn[] = each.header.map((cell, column) => ({
      field: `c${column}`,
      header: plainText(cell),
      align: each.align[column] === 'end' ? 'end' : 'start',
      renderCell: row => <text dir="auto" className={cx(r.paragraph.base, r.cell.base, isGrowing && row.row === each.rows.length - 1 && r.growing.base)}>{inline(each.rows[Number(row.row)]?.[column] ?? [])}</text>,
    }));
    const rows = each.rows.map((row, index) => ({ row: index, ...Object.fromEntries(each.header.map((_, column) => [`c${column}`, plainText(row[column] ?? [])])) }));
    return <Table key={key} label={columns.map(column => column.header).join(', ')} columns={columns} rows={rows} keyField="row" density="compact" />;
  };

  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.size[size], userSelect === 'text' && r.root.selectable, className)}>
      {column(blocks, streaming)}
      {notes.length > 0 && (
        // The notes close the text, after a short hairline, numbered as their references are.
        <view role="list" aria-label={liuliText('@liuli.markdown.notes')} data-testid={testId && `${testId}-notes`} className={r.notes.base}>
          {notes.map((note, index) => (
            <view key={note.id} role="listitem" dir="auto" className={r.item.base}>
              <text aria-hidden className={cx(r.marker.base, r.note.base)}>{`${note.number}.`}</text>
              <text dir="auto" className={cx(r.paragraph.base, r.note.base, r.note.body, streaming && index === notes.length - 1 && r.growing.base)}>{inline(note.runs)}</text>
            </view>
          ))}
        </view>
      )}
    </view>
  );
}

/** A picture that fails to load reads as its alternative text, as before it was drawn. */
function MarkdownImage({ src, alt, className }: { src: string; alt: string; className: string }) {
  // The source that failed, so a new one is tried.
  const failed = useLocal('');
  if (failed.value === src) return alt === '' ? null : <text dir="auto" className={className}>{alt}</text>;
  return <image src={src} alt={alt} onError={() => failed.set(src)} className={r.image.base} />;
}
