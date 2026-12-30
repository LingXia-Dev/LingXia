import { cx, type Child, type RunChild } from '@lingxia/view';
import { inlineKind } from '../schema/helpers';
import type { SourceMarks } from '../schema/inlineMarkdown';
import type { Inline, InlineAtom, InlineMath, InlineRun } from '../schema/types';
import { tellOnce } from './customBlocks';
import { textPieces } from './longText';
import { formatInlineLatex } from './mathParse';
import { isCurrentMark } from './textTools';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';

import type { InlineAtomRenderer } from '../renderers';

export type { InlineAtomRenderer };

/** `text` in as many `<text>` as it takes. */
export function drawText(text: string, className: string, isHidden?: true): Child {
  const pieces = textPieces(text);
  return pieces.length === 1 ? <text aria-hidden={isHidden} className={className}>{text}</text> : pieces.map((piece, index) => <text key={index} aria-hidden={isHidden} className={className}>{piece}</text>);
}

export interface InlineRunsOptions {
  readonly blockId: string;
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  readonly onInPageLink?: (targetBlockId: string) => void;
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  readonly unreadable?: readonly string[];
}

function runMarksClass(run: InlineRun): string {
  const hl = run.highlight ? r.run.highlight[run.highlight] : false;
  return cx(
    run.bold && r.run.bold,
    run.italic && r.run.italic,
    run.underline && r.run.underline,
    run.strike && r.run.strike,
    run.code && r.run.code,
    run.script === 'sub' && r.run.sub,
    run.script === 'super' && r.run.super,
    hl,
  );
}

/** A drawn stretch of an open field: its text, whether it is shorthand, and its read-view classes. */
interface Leaf {
  readonly text: string;
  readonly shorthand: boolean;
  readonly cls: string;
}

/** A mark's wrapper: what it holds, in order. */
interface Group {
  readonly end: number;
  readonly children: (Leaf | Group)[];
}

/**
 * An open field's runs over its shorthand, from `sourceMarks`: each stretch styled with the read
 * view's classes, and each mark one class-less `<span>` holding its shorthand runs, so the caret
 * anywhere in a mark shows both its ends. Their text is exactly the source. None past the cap a
 * block renders, so a very marked block edits plain.
 */
export function renderEditorRuns(source: SourceMarks, options?: { readonly inHeading?: boolean }): RunChild[] {
  if (source.segments.length > 240) return [];
  const cuts = new Set(source.groups.flatMap(group => [group.start, group.end]));
  const leaves: { leaf: Leaf; start: number }[] = [];
  let at = 0;
  for (const segment of source.segments) {
    // A heading keeps no bold or script, as its read form drops them.
    const { bold, script, ...rest } = segment.marks;
    const marks = options?.inHeading ? rest : segment.marks;
    const cls = cx(
      runMarksClass({ text: '', ...marks } as InlineRun),
      marks.link !== undefined && r.run.link,
      marks.math && r.run.math,
      marks.atom && r.run.atom,
    );
    for (const part of segment.parts) {
      // Cut where a mark starts or ends, so each wrapper holds whole runs.
      let from = 0;
      for (let i = 1; i <= part.text.length; i++) {
        if (i < part.text.length && !cuts.has(at + i)) continue;
        leaves.push({ leaf: { text: part.text.slice(from, i), shorthand: Boolean(part.shorthand), cls }, start: at + from });
        from = i;
      }
      at += part.text.length;
    }
  }
  const root: Group = { end: Infinity, children: [] };
  const open: Group[] = [root];
  let next = 0;
  for (const { leaf, start } of leaves) {
    while (open.length > 1 && open[open.length - 1].end <= start) open.pop();
    for (; next < source.groups.length && source.groups[next].start <= start; next++) {
      const group = source.groups[next];
      // A mark that would cross the one it opens in is drawn without a wrapper.
      if (group.start < start || group.end > open[open.length - 1].end || group.end <= group.start) continue;
      const wrapper: Group = { end: group.end, children: [] };
      open[open.length - 1].children.push(wrapper);
      open.push(wrapper);
    }
    open[open.length - 1].children.push(leaf);
  }
  // A path key: a mark's wrapper is flattened into the field's runs, so an index alone repeats.
  const draw = (node: Leaf | Group, key: string): RunChild =>
    'end' in node ? (
      <span key={key}>{node.children.map((child, i) => draw(child, `${key}.${i}`))}</span>
    ) : node.shorthand ? (
      <span key={key} shorthand className={cx(node.cls, r.run.syntax)}>{node.text}</span>
    ) : node.cls ? (
      <span key={key} className={node.cls}>{node.text}</span>
    ) : (
      node.text
    );
  return root.children.map((child, i) => draw(child, String(i)));
}

/**
 * The `splitInlinesAt` offset for UTF-16 offset `shown` into the text `renderInlineRuns` shows:
 * a formula or atom counts as one there but shows at full length, so a point inside it rounds
 * to its nearer edge.
 */
export function shownToInlineOffset(inlines: readonly Inline[], shown: number): number {
  let seen = 0;
  let at = 0;
  for (const item of inlines.slice(0, 240)) {
    const kind = inlineKind(item);
    const text = kind === 'text' ? (item as InlineRun).text : null;
    const length = text !== null ? text.length
      : kind === 'math' ? formatInlineLatex((item as InlineMath).math).length
      : kind === 'atom' ? (item as InlineAtom).fallback.length
      : 1;
    if (shown <= seen + length) {
      const within = shown - seen;
      return text !== null ? at + within : at + (within * 2 >= length && within > 0 ? 1 : 0);
    }
    seen += length;
    at += text !== null ? text.length : 1;
  }
  return at;
}

const plainCache = new WeakMap<readonly Inline[], readonly Inline[]>();
/** `runs` as they read, without marks or links: one run, but for the current match in it. */
export function plainRuns(runs: readonly Inline[]): readonly Inline[] {
  let plain = plainCache.get(runs);
  if (!plain) {
    const out: InlineRun[] = [];
    for (const item of runs) {
      const kind = inlineKind(item);
      const text = kind === 'text' ? (item as InlineRun).text : kind === 'math' ? formatInlineLatex((item as InlineMath).math) : kind === 'atom' ? (item as InlineAtom).fallback : '\n';
      const last = out[out.length - 1];
      if (isCurrentMark(item)) out.push({ text, highlight: 'accent' });
      else if (last && !last.highlight) out[out.length - 1] = { text: last.text + text };
      else out.push({ text });
    }
    plainCache.set(runs, (plain = out));
  }
  return plain;
}

/**
 * Renders `Inline[]` into `<text>` children (`RunChild[]`), grouping consecutive
 * runs sharing the same `link` href into a single `<link>` node.
 */
export function renderInlineRuns(inlines: readonly Inline[], opts: InlineRunsOptions): RunChild[] {
  const out: RunChild[] = [];
  // Respect LingXia's <= 256 runs per <text> hard limit
  const safeSlice = inlines.length > 240 ? inlines.slice(0, 240) : inlines;

  for (let i = 0; i < safeSlice.length; ) {
    const item = safeSlice[i];
    const kind = inlineKind(item);

    if (kind === 'break') {
      out.push('\n');
      i += 1;
      continue;
    }

    if (kind === 'math') {
      const math = item as InlineMath;
      out.push(
        <span key={`math-${i}`} className={r.run.math}>
          {formatInlineLatex(math.math)}
        </span>,
      );
      i += 1;
      continue;
    }

    if (kind === 'atom') {
      const atom = item as InlineAtom;
      const custom = opts.unreadable?.includes(atom.id) ? undefined : opts.customInlines?.[atom.inline];
      if (custom) {
        out.push(custom({ atom }));
      } else {
        out.push(
          <span key={`atom-${i}`} className={r.run.atom}>
            {atom.fallback}
          </span>,
        );
      }
      i += 1;
      continue;
    }

    if (kind === 'text') {
      const href = (item as InlineRun).link;
      let end = i + 1;
      while (href !== undefined && end < safeSlice.length) {
        const next = safeSlice[end];
        if (inlineKind(next) === 'text' && (next as InlineRun).link === href) end += 1;
        else break;
      }

      const spans = safeSlice.slice(i, end).map((sub, idx) => {
        const subRun = sub as InlineRun;
        const cls = runMarksClass(subRun);
        return cls === '' ? (
          subRun.text
        ) : (
          <span key={`r-${i + idx}`} className={cls}>
            {subRun.text}
          </span>
        );
      });

      // An address inside the document is no business of `onLinkClick`.
      const inPage = href?.startsWith('#');
      const open = inPage ? opts.onInPageLink : opts.onLinkClick;
      if (href !== undefined && !inPage && !open) tellOnce('link', 'onLinkClick', 'a document has links, drawn as plain text: give the component an `onLinkClick`, which calls `lx.openExternal` in Logic.');
      if (href !== undefined && open) {
        const handleClick = () => {
          if (inPage) opts.onInPageLink?.(href.slice(1));
          else opts.onLinkClick?.(href, { blockId: opts.blockId });
        };
        out.push(
          <link key={`link-${i}`} onClick={handleClick} className={r.run.link}>
            {spans}
          </link>,
        );
      } else {
        out.push(...spans);
      }
      i = end;
      continue;
    }

    i += 1;
  }

  if (inlines.length > 240) {
    out.push('…');
  }

  return out;
}
