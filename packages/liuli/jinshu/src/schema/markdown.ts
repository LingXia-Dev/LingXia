/**
 * Markdown as a storage encoding of a Jinshu document. There is one model; a Markdown file holds the
 * subset Markdown can say (see `profile.ts`) in ordinary CommonMark + GFM syntax, `$math$`, `$$` blocks
 * and alert-syntax callouts, with no syntax of Jinshu's own.
 *
 * Markdown has no ids, so reading derives them from content and, given the previous document, keeps the
 * ids of blocks that are unchanged or stand in the same place.
 */
import { blockAsText } from './asText.ts';
import { bodyOf, fileLosses } from './fileCheck.ts';
import { MAX_LIST_DEPTH, MAX_QUOTE_DEPTH, blockFields } from './fields.ts';
import { codeBlock, hashString, inlineKind, inlineLength, newBlockId, paragraph, plainText, walkBlocks } from './helpers.ts';
import {
  cellSource,
  fitInlines,
  headingSource,
  normalizeLabel,
  paragraphSource,
  parseInlineNodes,
  scanDestination,
  scanLabel,
  scanTitle,
  trimLineEdges,
  unescapeMarkdown,
  writeDestination,
  inlineUnits,
  writeInlines,
  type InlineContext,
  type InlineDialect,
  type InlineImage,
  type InlineWriteOptions,
  type LinkReference,
} from './inlineMarkdown.ts';
import { editInlines, endAfter, lettersIn, type CookedText, type KeptLetters } from './inlineEdit.ts';
import { blockThat, fileWith, isSameBytes, latestOf, NO_MEMORY, shortKey, withBlocks, withFile, type BlockBytes, type SourceMemory } from './earlier.ts';
import { equalInOrder } from './inOrder.ts';
import { moveLinks } from './newIds.ts';
import { inlinePlainProjection, splitInlinesAt } from './ops.ts';
import { CALLOUT_ALERTS, checkMarkdownProfile } from './profile.ts';
import { emptyRegistry } from './registry.ts';
import type {
  CalloutBlock,
  CalloutTone,
  CodeBlock,
  FormatRule,
  Inline,
  InlineAtom,
  InlineRun,
  JinshuBlock,
  JinshuDocument,
  JinshuFormat,
  JinshuRegistry,
  ListBlock,
  ListItem,
  Problem,
  QuoteBlock,
  TableAlign,
  TableBlock,
  TableCell,
  TableRow,
  TextTarget,
} from './types.ts';
import { JINSHU_DOC_VERSION } from './types.ts';
import { checkDocument, normalizeDocument, normalizeHeading, normalizeInlines } from './validate.ts';
import { visitBlocks } from './visit.ts';

// ============================================================================
// Block parser (CommonMark container/leaf algorithm, plus GFM tables and `$$` math)
// ============================================================================

type MdType =
  | 'document'
  | 'block_quote'
  | 'list'
  | 'item'
  | 'paragraph'
  | 'heading'
  | 'thematic_break'
  | 'code_block'
  | 'html_block'
  | 'math_block'
  | 'table'
  | 'definitions';

interface ListData {
  readonly type: 'bullet' | 'ordered';
  readonly bulletChar: string;
  readonly start: number;
  readonly delimiter: string;
  padding: number;
  readonly markerOffset: number;
}

interface MdNode {
  type: MdType;
  parent: MdNode | null;
  children: MdNode[];
  open: boolean;
  line: number;
  content: string;
  level?: number;
  fenced?: boolean;
  fenceChar?: string;
  fenceLength?: number;
  fenceOffset?: number;
  info?: string;
  /** Its fence says `math` in plain letters. Code of that language spells it with an entity, as a formula and code are two things. */
  isFormula?: boolean;
  list?: ListData;
  htmlType?: number;
  align?: (TableAlign | null)[];
  rows?: string[][];
  extraCells?: boolean;
  empty?: boolean;
}

const CODE_INDENT = 4;
const MAYBE_SPECIAL_RE = /^[#`~*+_=<>0-9$|:-]/;
const ATX_RE = /^#{1,6}(?:[ \t]+|$)/;
const FENCE_RE = /^`{3,}(?!.*`)|^~{3,}/;
const CLOSING_FENCE_RE = /^(?:`{3,}|~{3,})(?=[ \t]*$)/;
const SETEXT_RE = /^(?:=+|-+)[ \t]*$/;
const THEMATIC_RE = /^(?:\*[ \t]*){3,}$|^(?:_[ \t]*){3,}$|^(?:-[ \t]*){3,}$/;
const BULLET_RE = /^[*+-]/;
const ORDERED_RE = /^(\d{1,9})([.)])/;
const MATH_FENCE_RE = /^\$\$[ \t]*$/;
const MATH_ONE_LINE_RE = /^\$\$(.*\S.*)\$\$[ \t]*$/;
const DELIM_ROW_RE = /^\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;
const ATTR = `(?:\\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\\s*=\\s*(?:[^"'=<>\`\\x00-\\x20]+|'[^']*'|"[^"]*"))?)`;
const HTML_OPEN: readonly RegExp[] = [
  /./,
  /^<(?:script|pre|textarea|style)(?:\s|>|$)/i,
  /^<!--/,
  /^<[?]/,
  /^<![A-Za-z]/,
  /^<!\[CDATA\[/,
  /^<[/]?(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[123456]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?:\s|[/]?[>]|$)/i,
  new RegExp(`^(?:<[A-Za-z][A-Za-z0-9-]*${ATTR}*\\s*/?>|</[A-Za-z][A-Za-z0-9-]*\\s*>)\\s*$`, 'i'),
];
const HTML_CLOSE: readonly RegExp[] = [/./, /<\/(?:script|pre|textarea|style)>/i, /-->/, /\?>/, />/, /\]\]>/];

const acceptsLines = (t: MdType) => t === 'paragraph' || t === 'code_block' || t === 'html_block' || t === 'math_block';
const canContain = (parent: MdType, child: MdType) =>
  parent === 'document' || parent === 'block_quote' || parent === 'item' ? child !== 'item' : parent === 'list' ? child === 'item' : false;
const isSpaceOrTab = (c: string | undefined) => c === ' ' || c === '\t';
/** Markdown trims only spaces, tabs and newlines; other Unicode spaces are content. */
// Counted from both ends: a pattern would try every space of a long line.
const trimMd = (s: string) => {
  const isSpace = (c: string) => c === ' ' || c === '\t' || c === '\n';
  let from = 0;
  let to = s.length;
  while (from < to && isSpace(s[from])) from++;
  while (to > from && isSpace(s[to - 1])) to--;
  return s.slice(from, to);
};
const hasContent = (s: string) => /[^ \t\r\n]/.test(s);

function newNode(type: MdType, line: number): MdNode {
  return { type, parent: null, children: [], open: true, line, content: '' };
}

/** Splits a table row into raw cells on unescaped pipes. */
function splitRow(line: string): string[] {
  let s = trimMd(line);
  if (s.startsWith('|')) s = s.slice(1);
  const cells: string[] = [];
  let cur = '';
  let closed = false;
  for (let i = 0; i < s.length; i++) {
    closed = false;
    if (s[i] === '\\' && i + 1 < s.length) {
      cur += s[i] + s[i + 1];
      i += 1;
    } else if (s[i] === '|') {
      cells.push(cur);
      cur = '';
      closed = true;
    } else cur += s[i];
  }
  if (!closed || cells.length === 0) cells.push(cur);
  return cells;
}

interface RefDef {
  readonly label: string;
  readonly ref: LinkReference;
  readonly length: number;
}

/** A link reference definition at the start of `s`. */
function parseRefDef(s: string): RefDef | null {
  const label = scanLabel(s, 0);
  if (!label || s[label.end] !== ':' || label.label.startsWith('^')) return null;
  let i = label.end + 1;
  while (s[i] === ' ' || s[i] === '\t') i++;
  if (s[i] === '\n') i++;
  while (s[i] === ' ' || s[i] === '\t') i++;
  const dest = scanDestination(s, i, true);
  if (!dest) return null;
  const afterDest = dest.end;
  const lineEnd = (from: number) => {
    let j = from;
    while (s[j] === ' ' || s[j] === '\t') j++;
    return j >= s.length ? j : s[j] === '\n' ? j + 1 : -1;
  };
  let j = afterDest;
  while (s[j] === ' ' || s[j] === '\t') j++;
  let nl = false;
  if (s[j] === '\n') {
    nl = true;
    j++;
    while (s[j] === ' ' || s[j] === '\t') j++;
  }
  if (j > afterDest) {
    const title = scanTitle(s, j, true);
    if (title) {
      const end = lineEnd(title.end);
      if (end >= 0) return { label: label.label, ref: { href: dest.dest, title: title.title }, length: end };
    }
  }
  const end = lineEnd(afterDest);
  if (end < 0 || (nl && end < 0)) return null;
  return { label: label.label, ref: { href: dest.dest }, length: end };
}

function depthOf(node: MdNode): number {
  let depth = 0;
  for (let at: MdNode | null = node; at; at = at.parent) if (at.type === 'block_quote' || at.type === 'item') depth += 1;
  return depth;
}

/** How deep quotes and list items open in each other; a deeper marker is text, as reading each level takes room on the stack. */
const MAX_CONTAINERS = 100;

class BlockParser {
  readonly doc: MdNode = newNode('document', 0);
  readonly refs = new Map<string, LinkReference>();
  private tip: MdNode = this.doc;
  private oldtip: MdNode = this.doc;
  private line = '';
  private lineNumber = 0;
  private offset = 0;
  private column = 0;
  private nextNonspace = 0;
  private nextNonspaceColumn = 0;
  private indent = 0;
  private indented = false;
  private blank = false;
  private partiallyConsumedTab = false;
  private allClosed = true;
  private lastMatched: MdNode = this.doc;

  private readonly lineBase: number;

  constructor(lineBase: number) {
    this.lineBase = lineBase;
  }

  parse(text: string): MdNode {
    const lines = text.split('\n');
    if (text.endsWith('\n')) lines.pop();
    for (const l of lines) this.incorporate(l);
    while (this.tip !== this.doc) this.finalize(this.tip);
    this.finalize(this.doc);
    return this.doc;
  }

  private findNextNonspace(): void {
    let i = this.offset;
    let cols = this.column;
    let c: string | undefined;
    while ((c = this.line[i]) !== undefined) {
      if (c === ' ') {
        i++;
        cols++;
      } else if (c === '\t') {
        i++;
        cols += 4 - (cols % 4);
      } else break;
    }
    this.blank = c === undefined;
    this.nextNonspace = i;
    this.nextNonspaceColumn = cols;
    this.indent = this.nextNonspaceColumn - this.column;
    this.indented = this.indent >= CODE_INDENT;
  }

  private advanceNextNonspace(): void {
    this.offset = this.nextNonspace;
    this.column = this.nextNonspaceColumn;
    this.partiallyConsumedTab = false;
  }

  private advanceOffset(count: number, columns: boolean): void {
    let n = count;
    let c: string | undefined;
    while (n > 0 && (c = this.line[this.offset]) !== undefined) {
      if (c === '\t') {
        const toTab = 4 - (this.column % 4);
        if (columns) {
          this.partiallyConsumedTab = toTab > n;
          const adv = toTab > n ? n : toTab;
          this.column += adv;
          this.offset += this.partiallyConsumedTab ? 0 : 1;
          n -= adv;
        } else {
          this.partiallyConsumedTab = false;
          this.column += toTab;
          this.offset += 1;
          n -= 1;
        }
      } else {
        this.partiallyConsumedTab = false;
        this.offset += 1;
        this.column += 1;
        n -= 1;
      }
    }
  }

  private addLine(): void {
    if (this.partiallyConsumedTab) {
      this.offset += 1;
      this.tip.content += ' '.repeat(4 - (this.column % 4));
    }
    this.tip.content += `${this.line.slice(this.offset)}\n`;
  }

  private addChild(type: MdType): MdNode {
    while (!canContain(this.tip.type, type)) this.finalize(this.tip);
    const node = newNode(type, this.lineNumber + this.lineBase);
    node.parent = this.tip;
    this.tip.children.push(node);
    this.tip = node;
    return node;
  }

  private closeUnmatched(): void {
    if (this.allClosed) return;
    while (this.oldtip !== this.lastMatched) {
      const parent = this.oldtip.parent!;
      this.finalize(this.oldtip);
      this.oldtip = parent;
    }
    this.allClosed = true;
  }

  private finalize(block: MdNode): void {
    block.open = false;
    switch (block.type) {
      case 'paragraph':
        this.takeDefinitions(block);
        if (!hasContent(block.content)) block.empty = true;
        break;
      case 'code_block':
        if (block.fenced) {
          const nl = block.content.indexOf('\n');
          const written = block.content.slice(0, nl).trim();
          block.info = unescapeMarkdown(written, true);
          block.isFormula = /^math(?![^ \t])/.test(written);
          block.content = block.content.slice(nl + 1);
        } else block.content = block.content.replace(/(\n *)+$/, '\n');
        break;
      case 'math_block':
        if (block.fenced) block.content = block.content.slice(block.content.indexOf('\n') + 1);
        break;
    }
    this.tip = block.parent ?? this.doc;
  }

  /** Those of a name that another one before it has, which none can use. */
  readonly repeated: RefDef[] = [];

  /** The link definitions a paragraph starts with become a node of their own before it. */
  private takeDefinitions(block: MdNode): void {
    let content = block.content;
    let def: RefDef | null;
    while (content.startsWith('[') && (def = parseRefDef(content))) {
      const key = normalizeLabel(def.label);
      if (!this.refs.has(key)) this.refs.set(key, def.ref);
      else this.repeated.push(def);
      content = content.slice(def.length);
    }
    if (content === block.content) return;
    const siblings = block.parent!.children;
    const definitions = newNode('definitions', block.line);
    definitions.content = block.content.slice(0, block.content.length - content.length);
    definitions.parent = block.parent;
    definitions.open = false;
    siblings.splice(siblings.indexOf(block), 0, definitions);
    block.line += block.content.slice(0, block.content.length - content.length).split('\n').length - 1;
    block.content = content;
  }

  /** 0 matched, 1 not matched, 2 the line is used up. */
  private continues(c: MdNode): 0 | 1 | 2 {
    const ln = this.line;
    switch (c.type) {
      case 'document':
      case 'list':
        return 0;
      case 'block_quote':
        if (!this.indented && ln[this.nextNonspace] === '>') {
          this.advanceNextNonspace();
          this.advanceOffset(1, false);
          if (isSpaceOrTab(ln[this.offset])) this.advanceOffset(1, true);
          return 0;
        }
        return 1;
      case 'item':
        if (this.blank) {
          if (c.children.length === 0) return 1;
          this.advanceNextNonspace();
        } else if (this.indent >= c.list!.markerOffset + c.list!.padding) {
          this.advanceOffset(c.list!.markerOffset + c.list!.padding, true);
        } else return 1;
        return 0;
      case 'heading':
      case 'thematic_break':
      case 'definitions':
        return 1;
      case 'code_block':
      case 'math_block': {
        if (c.fenced) {
          const rest = ln.slice(this.nextNonspace);
          const closing =
            this.indent <= 3 &&
            (c.type === 'math_block' ? MATH_FENCE_RE.test(rest) : rest[0] === c.fenceChar && (CLOSING_FENCE_RE.exec(rest)?.[0].length ?? 0) >= c.fenceLength!);
          if (closing) {
            this.finalize(c);
            return 2;
          }
          let i = c.fenceOffset!;
          while (i > 0 && isSpaceOrTab(ln[this.offset])) {
            this.advanceOffset(1, true);
            i--;
          }
          return 0;
        }
        if (this.indent >= CODE_INDENT) this.advanceOffset(CODE_INDENT, true);
        else if (this.blank) this.advanceNextNonspace();
        else return 1;
        return 0;
      }
      case 'html_block':
        return this.blank && (c.htmlType === 6 || c.htmlType === 7) ? 1 : 0;
      case 'paragraph':
      case 'table':
        return this.blank ? 1 : 0;
    }
  }

  /** Tries each block start; 0 none, 1 a container, 2 a leaf. */
  private starts(container: MdNode): 0 | 1 | 2 {
    const ln = this.line;
    const rest = ln.slice(this.nextNonspace);
    const indented = this.indented;
    const isDeepest = depthOf(container) >= MAX_CONTAINERS;
    // Block quote
    if (!indented && rest[0] === '>' && !isDeepest) {
      this.advanceNextNonspace();
      this.advanceOffset(1, false);
      if (isSpaceOrTab(ln[this.offset])) this.advanceOffset(1, true);
      this.closeUnmatched();
      this.addChild('block_quote');
      return 1;
    }
    // ATX heading
    const atx = !indented ? ATX_RE.exec(rest) : null;
    if (atx) {
      this.advanceNextNonspace();
      this.advanceOffset(atx[0].length, false);
      this.closeUnmatched();
      const h = this.addChild('heading');
      h.level = atx[0].trim().length;
      h.content = headingSource(ln.slice(this.offset));
      this.advanceOffset(ln.length - this.offset, false);
      return 2;
    }
    // Fenced code
    const fence = !indented ? FENCE_RE.exec(rest) : null;
    if (fence) {
      this.closeUnmatched();
      const code = this.addChild('code_block');
      code.fenced = true;
      code.fenceLength = fence[0].length;
      code.fenceChar = fence[0][0];
      code.fenceOffset = this.indent;
      this.advanceNextNonspace();
      this.advanceOffset(fence[0].length, false);
      return 2;
    }
    // `$$` math, on its own lines or in one
    if (!indented && rest.startsWith('$$')) {
      const one = MATH_ONE_LINE_RE.exec(rest);
      if (one || MATH_FENCE_RE.test(rest)) {
        this.closeUnmatched();
        const math = this.addChild('math_block');
        math.fenced = true;
        math.fenceOffset = this.indent;
        this.advanceNextNonspace();
        if (one) {
          math.content = `\n${one[1].trim()}\n`;
          this.advanceOffset(ln.length - this.offset, false);
          this.finalize(math);
        } else this.advanceOffset(2, false);
        return 2;
      }
    }
    // HTML block
    if (!indented && rest[0] === '<') {
      for (let t = 1; t <= 7; t++) {
        if (HTML_OPEN[t].test(rest) && (t < 7 || (container.type !== 'paragraph' && !(!this.allClosed && !this.blank && this.tip.type === 'paragraph')))) {
          this.closeUnmatched();
          const html = this.addChild('html_block');
          html.htmlType = t;
          return 2;
        }
      }
    }
    // GFM table: a delimiter row under a paragraph line with as many cells
    if (!indented && container.type === 'paragraph' && rest.includes('|') && DELIM_ROW_RE.test(rest)) {
      const lines = container.content.replace(/\n$/, '').split('\n');
      const header = splitRow(lines[lines.length - 1]);
      const align = splitRow(rest).map(cell => {
        const c = cell.trim();
        return c.startsWith(':') && c.endsWith(':') ? 'center' : c.endsWith(':') ? 'end' : c.startsWith(':') ? 'start' : null;
      });
      if (header.length === align.length) {
        this.closeUnmatched();
        const parent = container.parent!;
        container.content = lines.length > 1 ? `${lines.slice(0, -1).join('\n')}\n` : '';
        this.finalize(container);
        if (container.empty) parent.children.splice(parent.children.indexOf(container), 1);
        const table = newNode('table', this.lineNumber + this.lineBase - 1);
        table.parent = parent;
        table.align = align;
        table.rows = [header];
        parent.children.push(table);
        this.tip = table;
        this.advanceOffset(ln.length - this.offset, false);
        return 2;
      }
    }
    // Setext heading
    if (!indented && container.type === 'paragraph' && SETEXT_RE.test(rest)) {
      this.closeUnmatched();
      this.takeDefinitions(container);
      if (hasContent(container.content)) {
        const parent = container.parent!;
        const h = newNode('heading', container.line);
        h.level = rest[0] === '=' ? 1 : 2;
        h.content = container.content.replace(/\n$/, '');
        h.parent = parent;
        h.open = false;
        parent.children[parent.children.indexOf(container)] = h;
        this.tip = parent;
        this.advanceOffset(ln.length - this.offset, false);
        return 2;
      }
    }
    // Thematic break
    if (!indented && THEMATIC_RE.test(rest)) {
      this.closeUnmatched();
      this.addChild('thematic_break');
      this.advanceOffset(ln.length - this.offset, false);
      return 2;
    }
    // List item
    if ((!indented || container.type === 'list') && !isDeepest) {
      const data = this.listMarker(container);
      if (data) {
        this.closeUnmatched();
        const t = this.tip;
        if (t.type !== 'list' || t.list!.type !== data.type || t.list!.delimiter !== data.delimiter || t.list!.bulletChar !== data.bulletChar) {
          this.addChild('list').list = data;
        }
        this.addChild('item').list = data;
        return 1;
      }
    }
    // Indented code
    if (indented && this.tip.type !== 'paragraph' && !this.blank) {
      this.advanceOffset(CODE_INDENT, true);
      this.closeUnmatched();
      this.addChild('code_block');
      return 2;
    }
    return 0;
  }

  private listMarker(container: MdNode): ListData | null {
    if (this.indent >= 4) return null;
    const rest = this.line.slice(this.nextNonspace);
    let type: 'bullet' | 'ordered';
    let m = BULLET_RE.exec(rest);
    let bulletChar = '';
    let start = 1;
    let delimiter = '';
    if (m) {
      type = 'bullet';
      bulletChar = m[0];
    } else if ((m = ORDERED_RE.exec(rest)) && (container.type !== 'paragraph' || m[1] === '1')) {
      type = 'ordered';
      start = parseInt(m[1], 10);
      delimiter = m[2];
    } else return null;
    const next = this.line[this.nextNonspace + m[0].length];
    if (!(next === undefined || next === ' ' || next === '\t')) return null;
    if (container.type === 'paragraph' && !hasContent(this.line.slice(this.nextNonspace + m[0].length))) return null;
    const markerOffset = this.indent;
    this.advanceNextNonspace();
    this.advanceOffset(m[0].length, true);
    const startCol = this.column;
    const startOffset = this.offset;
    do {
      this.advanceOffset(1, true);
    } while (this.column - startCol < 5 && isSpaceOrTab(this.line[this.offset]));
    const blankItem = this.line[this.offset] === undefined;
    const spaces = this.column - startCol;
    let padding: number;
    if (spaces >= 5 || spaces < 1 || blankItem) {
      padding = m[0].length + 1;
      this.column = startCol;
      this.offset = startOffset;
      if (isSpaceOrTab(this.line[this.offset])) this.advanceOffset(1, true);
    } else padding = m[0].length + spaces;
    return { type, bulletChar, start, delimiter, padding, markerOffset };
  }

  private incorporate(raw: string): void {
    let container = this.doc;
    this.oldtip = this.tip;
    this.offset = 0;
    this.column = 0;
    this.blank = false;
    this.partiallyConsumedTab = false;
    this.lineNumber += 1;
    this.line = raw.replace(/\0/g, '\ufffd');
    const ln = this.line;

    for (;;) {
      const lastChild = container.children[container.children.length - 1];
      if (!lastChild || !lastChild.open) break;
      container = lastChild;
      this.findNextNonspace();
      const res = this.continues(container);
      if (res === 2) return;
      if (res === 1) {
        container = container.parent!;
        break;
      }
    }
    this.allClosed = container === this.oldtip;
    this.lastMatched = container;

    let matchedLeaf = container.type !== 'paragraph' && container.type !== 'table' && acceptsLines(container.type);
    while (!matchedLeaf) {
      this.findNextNonspace();
      if (!this.indented && !MAYBE_SPECIAL_RE.test(ln.slice(this.nextNonspace))) {
        this.advanceNextNonspace();
        break;
      }
      const res = this.starts(container);
      if (res === 0) {
        this.advanceNextNonspace();
        break;
      }
      container = this.tip;
      if (res === 2) matchedLeaf = true;
    }

    if (!this.allClosed && !this.blank && this.tip.type === 'paragraph') {
      this.addLine();
      return;
    }
    this.closeUnmatched();
    const t = container.type;
    if (t === 'table') {
      if (container.open && !this.blank && this.offset < ln.length) container.rows!.push(splitRow(ln.slice(this.offset)));
    } else if (acceptsLines(t) && container.open) {
      this.addLine();
      if (t === 'html_block' && container.htmlType! <= 5 && HTML_CLOSE[container.htmlType!].test(ln.slice(this.offset))) this.finalize(container);
    } else if (this.offset < ln.length && !this.blank) {
      this.addChild('paragraph');
      this.advanceNextNonspace();
      this.addLine();
    }
  }
}

// ============================================================================
// Markdown tree → Jinshu blocks
// ============================================================================

interface ReadContext {
  readonly format: JinshuFormat;
  readonly dialect: InlineDialect;
  readonly refs: ReadonlyMap<string, LinkReference>;
  /** Pasted text: a line break stays unless the lines were filled to one width. */
  readonly paste?: boolean;
  readonly warn: (message: string, rule: FormatRule, line?: number) => void;
  readonly id: (prefix: string) => string;
}

interface Where {
  readonly inQuote?: boolean;
  readonly inItem?: boolean;
  readonly listDepth: number;
  readonly quoteDepth: number;
}

const TOP: Where = { listDepth: 0, quoteDepth: 0 };
const ALERT_RE = /^\[!([A-Za-z]+)\][+-]?[ \t]*(.*)$/;
const TASK_RE = /^\[([ xX])\](?:[ \t]+(?=\S)|[ \t]*$)/;
const ITEM_CHILD_TYPES = new Set(['paragraph', 'list', 'code', 'image']);

function inlineNodes(source: string, ctx: ReadContext, line: number, inHeading = false): (Inline | InlineImage)[] {
  return parseInlineNodes(source, {
    dialect: ctx.dialect,
    strict: true,
    inHeading,
    refs: ctx.refs,
    warn: (message, rule) => ctx.warn(message, rule, line),
  });
}

function asText(items: readonly (Inline | InlineImage)[], ctx: ReadContext, line: number, inHeading = false): Inline[] {
  const out: Inline[] = [];
  let images = false;
  for (const item of items) {
    if ('image' in item) {
      images = true;
      out.push({ text: item.source, ...(item.link ? { link: item.link } : {}) } as Inline);
    } else out.push(item);
  }
  if (images) ctx.warn('An image inside text is kept as its Markdown source.', 'inline-image', line);
  return inHeading ? normalizeHeading(out) : normalizeInlines(out);
}

/** A paragraph that is only images (and the spaces between them) becomes image blocks. */
function imageBlocks(items: readonly (Inline | InlineImage)[], ctx: ReadContext): JinshuBlock[] | null {
  const images = items.filter((i): i is InlineImage => 'image' in i);
  if (images.length === 0) return null;
  const onlyImages = items.every(i => 'image' in i || ('text' in i && typeof i.text === 'string' && !hasContent(i.text) && Object.keys(i).length === 1));
  if (!onlyImages || images.some(i => i.link)) return null;
  return images.flatMap((img): JinshuBlock[] => {
    const image = { id: ctx.id('img'), type: 'image' as const, src: img.src, ...(img.alt ? { alt: img.alt.replace(/\s*\n\s*/g, ' ') } : {}) };
    if (!ctx.paste || !img.title) return [image];
    const caption = [{ text: img.title.replace(/\s*\n\s*/g, ' ') }];
    return ctx.format === 'json' ? [{ ...image, caption }] : [image, paragraph(caption)];
  });
}

/** Whether an editor broke these lines at a width: for most of them the next word did not fit. */
function isFilled(lines: readonly string[]): boolean {
  const width = Math.max(...lines.map(line => line.length));
  if (width < 40) return false;
  const full = lines.slice(0, -1).filter((line, i) => {
    const next = lines[i + 1];
    const word = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(next[0] ?? '') ? 1 : next.search(/\s|$/);
    return line.length + 1 + word > width;
  });
  return full.length * 2 >= lines.length - 1;
}

function textLines(content: string, ctx: ReadContext): string {
  const lines = content.replace(/\n$/, '').split('\n').map(line => line.replace(/^[ \t]+/, ''));
  return paragraphSource(ctx.paste && lines.length > 1 && !isFilled(lines) ? lines.map(line => `${line}  `) : lines);
}

/** Between the cells of a row that is read as a paragraph. */
const CELL_GAP = ' | ';
const rowRuns = (cells: readonly TableCell[]): Inline[] => cells.flatMap((cell, i) => (i === 0 ? cell.runs : [{ text: CELL_GAP }, ...cell.runs]));

function lowerForItem(block: JinshuBlock, ctx: ReadContext, line: number): JinshuBlock[] {
  if (ITEM_CHILD_TYPES.has(block.type)) return [block];
  ctx.warn(`A ${block.type} inside a list item is not kept as one; ${block.type === 'divider' ? 'it is dropped' : 'its content is kept as text'}.`, 'block-in-list', line);
  switch (block.type) {
    case 'heading':
      return [{ id: block.id, type: 'paragraph', runs: block.runs }];
    case 'quote':
    case 'callout':
      return block.blocks.flatMap(b => lowerForItem(b, ctx, line));
    case 'math':
      return [{ id: block.id, type: 'code', language: 'math', code: block.latex }];
    case 'table':
      return block.rows.map(row => ({
        id: ctx.id('p'),
        type: 'paragraph',
        runs: rowRuns(row.cells),
      }));
    default:
      return [];
  }
}

function convertChildren(nodes: readonly MdNode[], ctx: ReadContext, where: Where): JinshuBlock[] {
  const out: JinshuBlock[] = [];
  for (const node of nodes) {
    const blocks = convertNode(node, ctx, where);
    for (const b of blocks) out.push(...(where.inItem ? lowerForItem(b, ctx, node.line) : [b]));
  }
  return out;
}

function convertNode(node: MdNode, ctx: ReadContext, where: Where): JinshuBlock[] {
  const line = node.line;
  switch (node.type) {
    case 'paragraph': {
      if (node.empty) return [];
      const items = inlineNodes(textLines(node.content, ctx), ctx, line);
      return imageBlocks(items, ctx) ?? [{ id: ctx.id('p'), type: 'paragraph', runs: asText(items, ctx, line) }];
    }
    case 'heading': {
      const runs = asText(inlineNodes(node.content.split('\n').map(trimMd).join('\n'), ctx, line, true), ctx, line, true);
      if (where.inQuote) {
        ctx.warn('A heading inside a quote is read as a paragraph.', 'heading-in-quote', line);
        return [{ id: ctx.id('p'), type: 'paragraph', runs }];
      }
      let level = node.level!;
      if (level > 4) {
        ctx.warn(`A level-${level} heading is read as level 4.`, 'heading-level', line);
        level = 4;
      }
      return [{ id: ctx.id('h'), type: 'heading', level: level as 1 | 2 | 3 | 4, runs }];
    }
    case 'thematic_break':
      return [{ id: ctx.id('hr'), type: 'divider' }];
    case 'code_block': {
      const code = node.content.endsWith('\n') ? node.content.slice(0, -1) : node.content;
      const info = node.info ?? '';
      const words = info.split(/[ \t]+/).filter(Boolean);
      if (words.length > 1 && !ctx.paste) ctx.warn(`Code block info "${node.info}": only the language "${words[0]}" is kept.`, 'code-info', line);
      let language = words[0] ?? 'text';
      let filename: string | undefined;
      if (ctx.paste) {
        const attr = /(?:^|\s)(?:filename|title)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"']+))/i.exec(info);
        const colon = /^([^:\s=]+):([^:\s].*)$/.exec(words[0] ?? '');
        const bare = /^\S+[ \t]+(?:"([^"]+)"|'([^']+)'|([^=\s]+))$/.exec(info.trim());
        filename = attr?.slice(1).find(Boolean) ?? colon?.[2] ?? bare?.slice(1).find(Boolean);
        language = attr?.index === 0 ? 'text' : colon?.[1] ?? language;
      }
      if (node.isFormula && !filename) return [{ id: ctx.id('m'), type: 'math', latex: code }];
      const block = { id: ctx.id('code'), type: 'code' as const, language, code };
      if (!filename) return [block];
      return ctx.format === 'json' ? [{ ...block, filename }] : [paragraph(filename), block];
    }
    case 'math_block': {
      const latex = node.content.endsWith('\n') ? node.content.slice(0, -1) : node.content;
      return [{ id: ctx.id('m'), type: 'math', latex }];
    }
    case 'html_block': {
      ctx.warn('Raw HTML is kept as text.', 'raw-html', line);
      const lines = node.content.replace(/\n$/, '').split('\n');
      const runs: Inline[] = [];
      lines.forEach((l, i) => {
        if (i > 0) runs.push({ break: true });
        if (l) runs.push({ text: l });
      });
      return [{ id: ctx.id('p'), type: 'paragraph', runs: normalizeInlines(runs) }];
    }
    case 'block_quote':
      if (where.quoteDepth >= MAX_QUOTE_DEPTH) {
        ctx.warn(`Quotes nest at most ${MAX_QUOTE_DEPTH} deep; the text of a deeper one goes on in the quote around it.`, 'quote-depth', line);
        return convertChildren(node.children, ctx, where);
      }
      return [convertQuote(node, ctx, { ...where, quoteDepth: where.quoteDepth + 1 })];
    case 'list':
      return convertList(node, ctx, where);
    case 'table':
      return [convertTable(node, ctx)];
    default:
      return convertChildren(node.children, ctx, where);
  }
}

function convertQuote(node: MdNode, ctx: ReadContext, where: Where): JinshuBlock {
  const children = node.children.filter(child => child.type !== 'definitions');
  const first = children[0];
  const alert = first?.type === 'paragraph' && !first.empty ? ALERT_RE.exec(trimMd(first.content.split('\n')[0])) : null;
  if (!alert) {
    const blocks = convertChildren(children, ctx, { ...where, inQuote: true });
    return { id: ctx.id('q'), type: 'quote', blocks: blocks.length ? blocks : [paragraph([], { id: ctx.id('p') })] };
  }
  const kind = alert[1].toUpperCase();
  const tone = (Object.keys(CALLOUT_ALERTS) as CalloutTone[]).find(t => CALLOUT_ALERTS[t] === kind);
  if (!tone) ctx.warn(`Alert type "${alert[1]}" has no callout tone; read as a note.`, 'alert-type', first.line);
  const rest = first.content.slice(first.content.indexOf('\n') + 1);
  const body: JinshuBlock[] = [];
  let title: Inline[] | undefined;
  if (hasContent(alert[2])) {
    const runs = asText(inlineNodes(trimMd(alert[2]), ctx, first.line), ctx, first.line);
    if (ctx.format === 'json') title = runs;
    else {
      ctx.warn('A callout title is kept as the callout\'s first paragraph.', 'callout-title', first.line);
      body.push({ id: ctx.id('p'), type: 'paragraph', runs });
    }
  }
  if (first.content.includes('\n') && hasContent(rest)) body.push(...convertNode({ ...first, content: rest }, ctx, { ...where, inQuote: false }));
  body.push(...convertChildren(children.slice(1), ctx, { ...where, inQuote: false }));
  return {
    id: ctx.id('c'),
    type: 'callout',
    tone: tone ?? 'info',
    ...(title ? { title } : {}),
    blocks: body.length ? body : [paragraph([], { id: ctx.id('p') })],
  };
}

function convertList(node: MdNode, ctx: ReadContext, where: Where): JinshuBlock[] {
  const depth = where.listDepth + 1;
  const data = node.list!;
  const contents = node.children.map(item => item.children.filter(child => child.type !== 'definitions'));
  const firstParas = contents.map(([first]) => (first?.type === 'paragraph' && !first.empty ? first : undefined));
  // A task list only when every item has a box; otherwise a leading `[x] ` is the item's text.
  const task = data.type === 'bullet' && firstParas.every(p => p !== undefined && TASK_RE.test(textLines(p.content, ctx)));
  if (depth > MAX_LIST_DEPTH) {
    ctx.warn(`Lists nest at most ${MAX_LIST_DEPTH} deep; a deeper list is read as paragraphs.`, 'list-depth', node.line);
    return node.children.flatMap(item => convertChildren(item.children, ctx, { ...where, inItem: false }));
  }
  const items = node.children.map((item, i) => {
    let children: readonly MdNode[] = contents[i];
    let runs: Inline[] = [];
    let checked: boolean | undefined;
    const para = firstParas[i];
    if (para) {
      let content = textLines(para.content, ctx);
      if (task) {
        const m = TASK_RE.exec(content)!;
        checked = m[1] !== ' ';
        content = content.slice(m[0].length);
      }
      const nodes = inlineNodes(content, ctx, para.line);
      const images = imageBlocks(nodes, ctx);
      children = children.slice(1);
      if (images) return { item, runs, checked, blocks: [...images, ...convertChildren(children, ctx, { listDepth: depth, quoteDepth: where.quoteDepth, inItem: true })] };
      runs = asText(nodes, ctx, para.line);
    }
    return { item, runs, checked, blocks: convertChildren(children, ctx, { listDepth: depth, quoteDepth: where.quoteDepth, inItem: true }) };
  });
  const list: ListBlock = {
    id: ctx.id('l'),
    type: 'list',
    style: data.type === 'ordered' ? 'ordered' : task ? 'task' : 'bullet',
    ...(data.type === 'ordered' ? { start: data.start } : {}),
    items: items.map(it => ({
      id: ctx.id('li'),
      ...(task ? { checked: it.checked === true } : {}),
      runs: it.runs,
      ...(it.blocks.length ? { blocks: it.blocks } : {}),
    })),
  };
  return [list];
}

function convertTable(node: MdNode, ctx: ReadContext): JinshuBlock {
  const align = node.align!;
  const cols = align.length;
  let extra = false;
  const rows = node.rows!.map(raw => {
    if (raw.length > cols) extra = true;
    const cells = Array.from({ length: cols }, (_, i) => ({ runs: asText(inlineNodes(cellSource(raw[i] ?? ''), ctx, node.line), ctx, node.line) }));
    return { id: ctx.id('r'), cells };
  });
  if (extra) ctx.warn('Table cells beyond the header\'s columns are dropped.', 'table-cells', node.line);
  const aligned = align.some(a => a !== null);
  return {
    id: ctx.id('t'),
    type: 'table',
    ...(aligned ? { align: align.map(a => a ?? 'start') } : {}),
    headerRow: true,
    rows,
  };
}

// ============================================================================
// Ids
// ============================================================================

type Rec = Record<string, unknown>;

const ID_PREFIX: Readonly<Record<string, string>> = {
  paragraph: 'p', heading: 'h', quote: 'q', callout: 'c', list: 'l', code: 'code', math: 'm', table: 't',
  divider: 'hr', image: 'img', item: 'li', row: 'r',
};

function stripIds(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(stripIds);
  if (value !== null && typeof value === 'object') {
    const out: Rec = {};
    for (const [k, v] of Object.entries(value as Rec)) if (k !== 'id') out[k] = stripIds(v);
    return out;
  }
  return value;
}

const keyOf = (node: unknown) => JSON.stringify(stripIds(node));
/** What names a node of a file: what it says, but for where its links in the document go, as those are names themselves. */
const nameKeyOf = (node: unknown) => JSON.stringify(node, (key, value: unknown) =>
  key === 'id' || (key === 'blocks' && Array.isArray(value) && value.length === 0) ? undefined
    : key === 'link' && typeof value === 'string' && value.startsWith('#') ? '#'
    : key === 'runs' && Array.isArray(value) ? endless(trimmed(value)) : value);

/** Gives each block, item and row that `isNamed` does not know a name made from what it says; of equal ones the later are counted. */
function nameNodes(blocks: readonly Rec[], taken: Set<string>, give: (node: Rec, name: string) => void, isNamed: (node: Rec) => boolean = () => false): void {
  // The next number to try for equal content, so that many equal blocks do not each count up from 2.
  const nextOf = new Map<string, number>();
  const visit = (list: readonly Rec[], kind?: 'item' | 'row') => {
    for (const node of list) {
      if (!isNamed(node)) {
        const type = kind ?? String(node.type);
        const base = `${ID_PREFIX[type] ?? 'b'}-${hashString(type + nameKeyOf(node))}`;
        let id = base;
        if (taken.has(id)) {
          let n = nextOf.get(base) ?? 2;
          while (taken.has(`${base}-${n}`)) n++;
          id = `${base}-${n}`;
          nextOf.set(base, n + 1);
        }
        give(node, id);
        taken.add(id);
      }
      if (Array.isArray(node.blocks)) visit(node.blocks as Rec[]);
      if (Array.isArray(node.items)) visit(node.items as Rec[], 'item');
      if (Array.isArray(node.rows)) visit(node.rows as Rec[], 'row');
    }
  };
  visit(blocks);
}

const hasInnerLinks = (blocks: readonly JinshuBlock[]): boolean => {
  let found = false;
  visitBlocks(blocks, { inlines: list => void (found ||= list.some(item => String((item as { link?: unknown } | null)?.link ?? '').startsWith('#'))) });
  return found;
};

/**
 * `blocks` with the links between them by the names a new reading of the file gives, or with `isBack` from those names
 * to the ids they have. A name that was one of `were` goes on to that block while it is there: another may have its name now.
 */
function withFileNames(blocks: readonly JinshuBlock[], isBack: boolean | 'paste' = false, were?: readonly JinshuBlock[]): readonly JinshuBlock[] {
  if (!hasInnerLinks(blocks)) return blocks;
  const names = new Map<string, string>();
  const nodes = spoken(blocks) as Rec[];
  // A heading's file name depends on the marks that reach the file.
  if (!isBack) for (const node of nodes) {
    if (node.type === 'heading') node.runs = fitInlines(node.runs as Inline[], { dialect: 'markdown', context: 'heading' });
  }
  nameNodes(nodes, new Set(), (node, name) => (isBack ? names.set(name, String(node.id)) : names.set(String(node.id), name)));
  if (isBack === 'paste') {
    for (const block of blocks) {
      if (block.type !== 'heading') continue;
      const slug = plainText(block.runs).trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}_\s-]/gu, '').replace(/\s+/g, '-');
      if (slug && !names.has(slug)) names.set(slug, block.id);
    }
  }
  if (were) {
    const there = new Set(names.values());
    nameNodes(spoken(were) as Rec[], new Set(), (node, name) => there.has(String(node.id)) && names.set(name, String(node.id)));
  }
  const out = JSON.parse(JSON.stringify(blocks)) as readonly JinshuBlock[];
  moveLinks(out, names);
  return out;
}

const hasWords = (node: Rec) => !isBlank(node as unknown as JinshuBlock);
const typeOf = (node: Rec) => (typeof node.type === 'string' ? node.type : 'item');

/** Pairs nodes of two sibling lists: equal content in order, then same-type nodes between those anchors, an empty paragraph only where no other is left. */
function matchSiblings(next: readonly Rec[], prev: readonly Rec[]): [number, number][] {
  const [n, m] = [next.length, prev.length];
  const anchors = equalInOrder(next.map(nameKeyOf), prev.map(nameKeyOf));
  const pairs: [number, number][] = [];
  let pi = 0;
  let pj = 0;
  for (const [ai, aj] of [...anchors, [n, m] as [number, number]]) {
    let j = pj;
    const usedUp = new Set<string>();
    let isLeft = true;
    for (let i = pi; i < ai; i++) {
      const type = typeOf(next[i]);
      if (usedUp.has(type)) continue;
      const after = (from: number, isAny: boolean) => {
        let k = from;
        while (k < aj && (typeOf(prev[k]) !== type || !(isAny || hasWords(prev[k])))) k++;
        return k;
      };
      const isText = type === 'paragraph' && isLeft && hasWords(next[i]);
      let k = after(j, !isText);
      if (k === aj && isText) {
        isLeft = false;
        k = after(j, true);
      }
      if (k === aj) usedUp.add(type);
      else {
        pairs.push([i, k]);
        j = k + 1;
      }
    }
    if (ai < n) pairs.push([ai, aj]);
    pi = ai + 1;
    pj = aj + 1;
  }
  return pairs;
}

/** {@link matchSiblings}, with what moved paired as well; `isNamed` where the ids tell which is which. */
function pairedWith(next: readonly unknown[], prev: readonly unknown[], isNamed = false): Map<number, number> {
  if (isNamed) {
    const at = new Map(prev.map((each, j) => [(each as Rec).id, j]));
    const own = new Map(next.flatMap((each, i) => { const j = at.get((each as Rec).id); return j === undefined ? [] : [[i, j] as const]; }));
    const taken = new Set(own.values());
    const [news, left] = [[...next.keys()].filter(i => !own.has(i)), [...prev.keys()].filter(j => !taken.has(j))];
    if (own.size === 0 || news.length === 0 || left.length === 0) return own.size === 0 ? pairedWith(next, prev) : own;
    for (const [i, j] of pairedWith(news.map(i => next[i]), left.map(j => prev[j]))) own.set(news[i], left[j]);
    return own;
  }
  const pairs = new Map(matchSiblings(next as readonly Rec[], prev as readonly Rec[]));
  const [nextKeys, prevKeys] = [next.map(keyOf), prev.map(keyOf)];
  const isSettled = (i: number) => pairs.has(i) && nextKeys[i] === prevKeys[pairs.get(i)!];
  const free = new Set(prev.keys());
  next.forEach((_, i) => isSettled(i) && free.delete(pairs.get(i)!));
  const homes = new Map([...free].reverse().map(j => [prevKeys[j], j]));
  next.forEach((_, i) => {
    const j = isSettled(i) ? undefined : homes.get(nextKeys[i]);
    if (j === undefined) return;
    homes.delete(nextKeys[i]);
    for (const [other, at] of pairs) if (at === j) pairs.delete(other);
    pairs.set(i, j);
  });
  return pairs;
}

/** Gives every block, item and row a final id: the previous one where matched, else one derived from content. Returns those matched. */
function assignIds(blocks: Rec[], previous: readonly JinshuBlock[] | undefined): ReadonlySet<Rec> {
  const taken = new Set<string>();
  const reuse = (node: Rec, old: Rec) => {
    if (typeof old.id === 'string' && !taken.has(old.id)) {
      node.id = old.id;
      taken.add(old.id);
      return true;
    }
    return false;
  };
  const matched = new Set<Rec>();
  const walkMatch = (next: Rec[], prev: readonly Rec[]) => {
    for (const [i, j] of matchSiblings(next, prev)) {
      const node = next[i];
      const old = prev[j];
      if (!reuse(node, old)) continue;
      matched.add(node);
      if (Array.isArray(node.blocks) && Array.isArray(old.blocks)) walkMatch(node.blocks as Rec[], old.blocks as Rec[]);
      if (Array.isArray(node.items) && Array.isArray(old.items)) walkMatch(node.items as Rec[], old.items as Rec[]);
      if (Array.isArray(node.rows) && Array.isArray(old.rows)) walkMatch(node.rows as Rec[], old.rows as Rec[]);
    }
  };
  if (previous) walkMatch(blocks, previous as unknown as Rec[]);
  nameNodes(blocks, taken, (node, name) => void (node.id = name), node => matched.has(node));
  return matched;
}

// ============================================================================
// Reading
// ============================================================================

const FRONT_MATTER_RE = /^---[ \t]*\n(?:(?:---|\.\.\.)[ \t]*(?:\n|$)|([\s\S]*?)\n(?:---|\.\.\.)[ \t]*(?:\n|$))/;

/** Lines (1-based, inclusive) a top-level part of the file came from, and how many blocks it made. */
interface Span {
  readonly kind: 'front' | 'blocks';
  /** Absent for front matter. */
  readonly node?: MdNode;
  readonly first: number;
  readonly last: number;
  readonly count: number;
}

interface Parsed {
  blocks: JinshuBlock[];
  frontMatter?: string;
  problems: Problem[];
  spans: Span[];
  refs: ReadonlyMap<string, LinkReference>;
}

/** The top-level parts of a file, each with its lines, before anything is made of them. */
interface Tree {
  readonly frontMatter?: string;
  readonly lineBase: number;
  readonly parts: readonly { readonly node: MdNode; readonly first: number; readonly last: number }[];
  readonly refs: ReadonlyMap<string, LinkReference>;
  readonly repeated: readonly RefDef[];
}

function parseTree(input: string, whole: boolean): Tree {
  let text = String(input ?? '').replace(/^\ufeff/, '').replace(/\r\n?/g, '\n');
  let lineBase = 0;
  let frontMatter: string | undefined;
  if (whole) {
    // Front matter is kept verbatim in meta.frontMatter, so saving writes it back unchanged.
    const fm = FRONT_MATTER_RE.exec(text);
    if (fm) {
      frontMatter = fm[1] ?? '';
      lineBase = fm[0].split('\n').length - (fm[0].endsWith('\n') ? 1 : 0);
      text = text.slice(fm[0].length);
    }
  }
  const parser = new BlockParser(lineBase);
  const nodes = parser.parse(text).children.filter(node => !node.empty);
  const lines = text.split('\n');
  const lineCount = lineBase + lines.length - (text.endsWith('\n') || text === '' ? 1 : 0);
  const blankLine = (n: number) => !hasContent(lines[n - lineBase - 1] ?? '');
  const parts = nodes.map((node, i) => {
    let last = i + 1 < nodes.length ? nodes[i + 1].line - 1 : lineCount;
    while (last > node.line && blankLine(last)) last--;
    return { node, first: node.line, last };
  });
  return { ...(frontMatter !== undefined ? { frontMatter } : {}), lineBase, parts, refs: parser.refs, repeated: parser.repeated };
}

/** `refs` as links look them up; each name found is added to `used`. */
function refsNoting(refs: ReadonlyMap<string, LinkReference>, used: Set<string>): ReadonlyMap<string, LinkReference> {
  const own = new Map(refs);
  own.get = name => {
    const found = refs.get(name);
    if (found) used.add(name);
    return found;
  };
  return own;
}

function parseMarkdown(
  input: string,
  format: JinshuFormat,
  options: { readonly whole: boolean; readonly paste?: boolean },
): Parsed {
  const { frontMatter, lineBase, parts, refs, repeated } = parseTree(input, options.whole);
  const used = new Set<string>();
  const problems: Problem[] = [];
  let counter = 0;
  const ctx: ReadContext = {
    format,
    dialect: format === 'markdown' ? 'markdown' : 'jinshu',
    refs: refs.size > 0 ? refsNoting(refs, used) : refs,
    ...(options.paste ? { paste: true } : {}),
    warn: (message, rule, line) => problems.push({ code: 'FORMAT', severity: 'warning', message: line ? `Line ${line}: ${message}` : message, subject: { rule } }),
    id: prefix => `${prefix}-tmp${counter++}`,
  };
  const spans: Span[] = lineBase > 0 ? [{ kind: 'front', first: 1, last: lineBase, count: 0 }] : [];
  const blocks: JinshuBlock[] = [];
  for (const { node, first, last } of parts) {
    const made = convertNode(node, ctx, TOP);
    blocks.push(...made);
    spans.push({ kind: 'blocks', node, first, last, count: made.length });
  }
  const unused = [...[...refs].filter(([name]) => !used.has(name)), ...repeated.map(({ label, ref }) => [label, ref] as const)];
  for (const [name, { href, title }] of unused) ctx.warn(`No link uses the address "${href}"${title ? ` ("${title}")` : ''} defined as "${name}": it is dropped.`, 'link-unused');
  return { blocks, frontMatter, problems, spans, refs };
}

/** Whether the first of `blocks` is a heading that stood under the title of `previous`, whose own line is gone. */
function isBelowTitle(blocks: readonly JinshuBlock[], previous: JinshuDocument | undefined, registry: JinshuRegistry): boolean {
  const [head] = blocks;
  const isTop = (block: JinshuBlock) => block.type === 'heading' && block.level === 1;
  if (!previous?.title || !hasContent(previous.title) || !previous.blocks.some(isTop) || (head.type === 'heading' && plainText(head.runs) === trimMd(previous.title))) return false;
  // No id has a space in it.
  const title = { ...headingOf(previous.title), id: ' title' };
  const { blocks: named } = normalizeDocument({ version: JINSHU_DOC_VERSION, blocks }, { registry });
  assignIds(named as unknown as Rec[], [title, ...previous.blocks]);
  return previous.blocks.some(({ id }) => id === named[0].id);
}

/**
 * Parses Markdown into a document. `problems` are `FORMAT` warnings for anything that could not be kept
 * exactly, each saying what happened. Ids come from `previous` where a block is unchanged or stands in
 * the same place, and are otherwise derived from content. `original` lets `documentToMarkdown` keep the
 * bytes of unchanged parts. Never throws.
 *
 * A leading `# Heading` is a heading block, as any other. `title: 'leading-heading'`, for a document that
 * leaves Markdown (an import into JSON), makes it the title instead, as plain text: a warning says when
 * its formatting is dropped. One that `previous` has below its title stays a heading.
 */
export function markdownToDocument(
  text: string,
  options?: {
    readonly registry?: JinshuRegistry;
    readonly previous?: JinshuDocument;
    readonly title?: 'leading-heading';
  },
): { doc: JinshuDocument; problems: Problem[]; original: MarkdownOriginal } {
  return readMarkdownDocument(text, options);
}

/** {@link markdownToDocument}; with `keepsTargets`, a link to a block of `previous` still goes there when that has another name now. */
export function readMarkdownDocument(text: string, options?: NonNullable<Parameters<typeof markdownToDocument>[1]> & { readonly keepsTargets?: boolean }): ReturnType<typeof markdownToDocument> {
  const registry = options?.registry ?? emptyRegistry;
  try {
    const previous = options?.previous ? normalizeDocument(options.previous, { registry }) : undefined;
    const parsed = parseMarkdown(text, 'markdown', { whole: true });
    const oldTitle = previous?.title;
    let title = options?.title && oldTitle && !hasContent(oldTitle) ? oldTitle : undefined;
    const head = parsed.blocks[0];
    if (!title && options?.title === 'leading-heading' && head?.type === 'heading' && head.level === 1 && !isBelowTitle(parsed.blocks, previous, registry)) {
      const words = plainText(head.runs);
      title = oldTitle && words === trimMd(oldTitle) ? oldTitle : words.replace(/\s+/g, ' ').trim();
      if (head.runs.some(run => Object.keys(run).some(key => key !== 'text'))) {
        parsed.problems.push({ code: 'FORMAT', severity: 'warning', message: 'The leading heading became the title as plain text; its formatting was dropped.', subject: { rule: 'title-marks' } });
      }
      parsed.blocks.shift();
      const at = parsed.spans.findIndex(span => span.count > 0);
      if (at >= 0) parsed.spans.splice(at, 1);
    }
    const blocks = parsed.blocks.length ? parsed.blocks : [paragraph([], { id: 'p-tmp' })];
    let doc = normalizeDocument(
      {
        version: JINSHU_DOC_VERSION,
        ...(title !== undefined ? { title } : {}),
        ...(parsed.frontMatter !== undefined ? { meta: { frontMatter: parsed.frontMatter } } : {}),
        blocks,
      },
      { registry },
    );
    assignIds(doc.blocks as unknown as Rec[], previous?.blocks);
    const original = buildSource(String(text ?? ''), parsed, doc);
    doc = { ...doc, blocks: withFileNames(doc.blocks, true, options?.keepsTargets ? previous?.blocks : undefined) };
    const problems = [...parsed.problems];
    for (const p of checkDocument(doc, { format: 'markdown', registry })) {
      // A promoted title is for the document Markdown is imported into, which holds one.
      if (p.severity === 'error' && !(title !== undefined && p.subject && 'field' in p.subject && p.subject.field === 'title')) problems.push(p);
    }
    return { doc, problems, original };
  } catch (err) {
    return {
      doc: normalizeDocument({ version: JINSHU_DOC_VERSION, blocks: [paragraph([], { id: 'p-0' })] }, { registry }),
      problems: [{ code: 'FORMAT', severity: 'error', message: `The Markdown could not be read: ${err instanceof Error ? err.message : String(err)}`, subject: { rule: 'unreadable' } }],
      original: { text: String(text ?? ''), segments: [] },
    };
  }
}

/** Code kept from the rewriting of math, or math in LaTeX's own delimiters. */
const LATEX_MATH_RE = /(^|\n)( {0,3}(`{3,}|~{3,})[\s\S]*?(?:\n {0,3}\3[`~]*[ \t]*(?=\n|$)|$))|(`+)(?!`)[\s\S]*?[^`]\4(?!`)|\\\(([^\n]+?)\\\)|\\\[([\s\S]+?)\\\]/g;

/** `text` with the math between `\(` and `\)`, `\[` and `\]` between dollars. Escaped brackets around words stay. */
export function withDollarMath(text: string): string {
  if (!/\\[([]/.test(text)) return text;
  return text.replace(LATEX_MATH_RE, (all: string, _start, _fence, _mark, _ticks, inline: string | undefined, display: string | undefined, at: number) => {
    const latex = (inline ?? display)?.trim();
    if (!latex || /\n[ \t]*\n/.test(latex)) return all;
    const isMath = /[\\^_=+<>{}]/.test(latex);
    if (inline !== undefined) return isMath || /^\p{L}{1,2}$/u.test(latex) ? `$${latex}$` : all;
    const before = text.slice(text.lastIndexOf('\n', at - 1) + 1, at);
    const after = /^[^\n]*/.exec(text.slice(at + all.length))![0];
    if (before.trim() === '' && after.trim() === '') return isMath || display!.includes('\n') ? `$$\n${latex}\n${before}$$` : all;
    return isMath ? `$${latex.replace(/\s+/g, ' ')}$` : all;
  });
}

/** Front matter as code: blocks have no other place for it. A line between two rules is none. */
export const PASTED_FRONT_RE = /^---[ \t]*\n([\w-]+:(?:[ \t].*)?(?:\n[\s\S]*?)?)\n(?:---|\.\.\.)[ \t]*(?:\n|$)/;

/**
 * Parses Markdown into blocks with fresh random ids. `json` keeps the full Jinshu inline shorthand; `markdown`
 * the plain one. Math may stand in LaTeX's own delimiters, and front matter becomes a code block.
 */
export function markdownToBlocks(text: string, options?: { readonly format?: JinshuFormat }): JinshuBlock[] {
  return linkedBlocks(readMarkdown(text, options));
}

/** Resolve file names and heading slugs after checking the words against the original addresses. */
export const linkedBlocks = (blocks: readonly JinshuBlock[]): JinshuBlock[] => [...withFileNames(blocks, 'paste')];

export function readMarkdown(text: string, options?: { readonly format?: JinshuFormat; readonly paste?: boolean }): JinshuBlock[] {
  const source = String(text ?? '').replace(/^\ufeff/, '').replace(/\r\n?/g, '\n');
  const front = PASTED_FRONT_RE.exec(source);
  const blocks = readBlocks(withDollarMath(front ? source.slice(front[0].length) : source), options);
  return front ? [codeBlock(front[1], { language: 'yaml' }), ...blocks] : blocks;
}

/** Markdown this package wrote, read back as it is. */
export function readBlocks(text: string, options?: { readonly format?: JinshuFormat; readonly paste?: boolean }): JinshuBlock[] {
  try {
    const parsed = parseMarkdown(text, options?.format ?? 'json', { whole: false, paste: options?.paste });
    if (parsed.blocks.length === 0) return [];
    const doc = normalizeDocument({ version: JINSHU_DOC_VERSION, blocks: parsed.blocks });
    const taken = new Set<string>();
    const renew = (list: Rec[], kind?: string) => {
      for (const node of list) {
        const prefix = ID_PREFIX[kind ?? String(node.type)] ?? 'b';
        let id = newBlockId(prefix);
        while (taken.has(id)) id = newBlockId(prefix);
        taken.add(id);
        node.id = id;
        if (Array.isArray(node.blocks)) renew(node.blocks as Rec[]);
        if (Array.isArray(node.items)) renew(node.items as Rec[], 'item');
        if (Array.isArray(node.rows)) renew(node.rows as Rec[], 'row');
      }
    };
    renew(doc.blocks as unknown as Rec[]);
    return [...doc.blocks];
  } catch {
    return [paragraph(text)];
  }
}

// ============================================================================
// Writing
// ============================================================================

interface WriteState {
  exact: boolean;
  readonly inexact: Set<string>;
  /** Per block id, what its source held besides what the block says. */
  readonly from?: { get(id: string): SourceHints | undefined };
  readonly refs?: ReadonlyMap<string, LinkReference>;
  readonly since?: SinceFile;
}

/** What is known of the letters of a field since the file was read or written: which of two alike went, no comparison can tell. */
type LettersOf = (target: TextTarget) => KeptLetters | undefined;

/** What is known of the document since the file was read or written, which no comparison of the two can tell. */
export interface SinceFile {
  readonly letters: LettersOf;
  /** Which column of a table's rows stood there; undefined for a new one. */
  readonly column: (tableId: string, index: number) => number | undefined;
}

interface SourceHints {
  /** Text read from source as text. */
  readonly literals: readonly string[];
  /** A heading's own level past 4. */
  readonly hashes?: 5 | 6;
  /** Its links and pictures, each with what stands after its text or alt. */
  readonly links: readonly LinkSource[];
  readonly images: readonly LinkSource[];
}

interface LinkSource {
  readonly to: string;
  readonly text: string;
  readonly end: string;
  /** The text it is in, and where in it. */
  readonly within: string;
  readonly at: number;
}

const TITLE_RE = /[ \t\n]("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\((?:[^()\\]|\\.)*\))[ \t]*\)$/;

/** The end of a link or picture to `to`: as the source had it, or that one's title with another address. Of several, the one that stood most like it, `at` in `within`. */
function endFor(sources: readonly LinkSource[] | undefined, to: string, text: string, within = '', at = 0): string | undefined {
  const there = sources?.filter(each => each.to === to) ?? [];
  const alike = there.filter(each => each.text === text);
  const [first, ...others] = alike.length > 0 ? alike : there;
  if (first && others.every(({ end }) => end === first.end)) return first.end;
  if (first) {
    const far = (each: LinkSource) => [1 - likeness(each.within, within), Math.abs(each.at - at)];
    return [first, ...others].map(each => ({ end: each.end, far: far(each) })).sort((a, b) => a.far[0] - b.far[0] || a.far[1] - b.far[1])[0].end;
  }
  const title = TITLE_RE.exec(sources?.find(each => each.text === text)?.end ?? '')?.[1];
  return title === undefined ? undefined : `](${writeDestination(to)} ${title})`;
}

/** What the writer of text takes from the source of block `id`. */
function sourceStyle(state: WriteState, id: string, runs: readonly Inline[], target: TextTarget = { blockId: id }): Pick<InlineWriteOptions, 'literals' | 'linkEnd' | 'refs'> & { readonly letters?: KeptLetters } {
  const hints = state.from?.get(id);
  const letters = state.since?.letters(target);
  return {
    ...(letters ? { letters } : {}),
    ...(hints?.literals.length ? { literals: hints.literals } : {}),
    ...(hints?.links.length ? { linkEnd: (link, text, at) => endFor(hints.links, link, text, letters?.was ?? lettersIn(runs), letters ? (letters.from[at] ?? at) : at) } : {}),
    ...(state.refs ? { refs: state.refs } : {}),
  };
}

function inline(runs: readonly Inline[], context: InlineContext, state: WriteState, id: string, target?: TextTarget): string {
  const { letters: _, ...style } = sourceStyle(state, id, runs, target);
  let res = writeInlines(runs, { dialect: 'markdown', context, ...style });
  // A tag that starts a line can start raw HTML, where nothing has a meaning.
  if (style.literals && context === 'block' && /^[ \t]*</m.test(res.text)) {
    const { children } = new BlockParser(0).parse(res.text);
    if (children.length !== 1 || children[0].type !== 'paragraph') res = writeInlines(runs, { dialect: 'markdown', context, ...style, literals: [] });
  }
  if (!res.exact) state.inexact.add(id);
  return res.text;
}

const indentLines = (lines: readonly string[], pad: string) => lines.map(l => (l === '' ? '' : pad + l));
const quoteLines = (lines: readonly string[]) => lines.map(l => (l === '' ? '>' : `> ${l}`));

function fenceFor(code: string, min = 3): string {
  const longest = Math.max(0, ...(code.match(/`+/g) ?? []).map(r => r.length));
  return '`'.repeat(Math.max(min, longest + 1));
}

/** What starts the items of a list, or for numbers follows them. Two lists in a row with the same one would be one list. */
const markFor = (block: JinshuBlock, before: string | undefined, after?: string): string => {
  const marks = block.type !== 'list' ? [''] : block.style === 'ordered' ? ['.', ')'] : ['-', '*', '+'];
  return marks.find(mark => mark !== before && mark !== after) ?? marks.find(mark => mark !== before)!;
};

/** An empty paragraph says nothing in Markdown, so it is not written. */
export const isBlank = (block: JinshuBlock) =>
  block.type === 'paragraph' &&
  block.runs.every(item => {
    const kind = inlineKind(item);
    if (kind === 'break') return true;
    if (kind === 'math' || (kind === 'text' && (item as InlineRun).code)) return false;
    return !/[^ \t\r\n]/.test(kind === 'atom' ? (item as InlineAtom).fallback : (item as InlineRun).text);
  });

/** `near` holds the marks of the lists right before and after these. */
function writeBlocks(blocks: readonly JinshuBlock[], state: WriteState, top = false, near: { readonly before?: string; readonly after?: string } = {}): string[] {
  const out: string[] = [];
  let mark = near.before;
  for (const block of blocks) {
    if (isBlank(block)) continue;
    mark = markFor(block, mark, near.after);
    // A leading `---` would open front matter.
    const lines = top && out.length === 0 && block.type === 'divider' ? ['***'] : writeBlock(block, state, mark);
    if (out.length) out.push('');
    out.push(...lines);
  }
  return out;
}

/** The language as the first word of a fence. */
const fenceWord = (language: string, isInItem = false): string => {
  const word = /^[^\s`]+$/.test(language) ? language : (language.match(/[^\s`]+/)?.[0] ?? 'text');
  // A formula in an item is read as code.
  return word === 'math' && !isInItem ? '&#109;ath' : word.replace(/\\(?=[!-/:-@[-`{-~])/g, '\\\\').replace(/&(?=#?\w+;)/g, '&amp;');
};

const inBold = (runs: readonly Inline[]): Inline[] => runs.map(run => ('text' in run ? { ...run, bold: true } : 'inline' in run ? { text: run.fallback, bold: true } : run));

function writeBlock(block: JinshuBlock, state: WriteState, mark: string, isInItem = false): string[] {
  switch (block.type) {
    case 'paragraph': {
      const text = inline(block.runs, 'block', state, block.id);
      return text === '' ? [] : text.split('\n');
    }
    case 'heading': {
      const content = inline(block.runs, 'heading', state, block.id);
      // A level 5 or 6 heading is read as 4; edited, it keeps the level its file gave it.
      const hashes = block.level === 4 ? (state.from?.get(block.id)?.hashes ?? 4) : block.level;
      return [`${'#'.repeat(hashes)}${content ? ` ${content}` : ''}`];
    }
    case 'quote': {
      const lines = writeBlocks(block.blocks, state);
      return lines.length ? quoteLines(lines) : ['>'];
    }
    case 'callout': {
      const body = block.title?.length ? [{ id: block.id, type: 'paragraph', runs: inBold(block.title) } as JinshuBlock, ...block.blocks] : block.blocks;
      // A paragraph may follow the alert line directly; anything else needs a blank line to start.
      const lead = body.find(b => !isBlank(b));
      const gap = lead === undefined || lead.type === 'paragraph' ? [] : [''];
      return quoteLines([`[!${CALLOUT_ALERTS[block.tone] ?? 'NOTE'}]`, ...gap, ...writeBlocks(body, state)]);
    }
    case 'list':
      return writeList(block, state, mark);
    case 'code': {
      const fence = fenceFor(block.code);
      const language = fenceWord(block.language, isInItem);
      const name = block.filename ? [...inline([{ text: block.filename }], 'block', state, block.id).split('\n'), ''] : [];
      return [...name, `${fence}${language === 'text' ? '' : language}`, ...(block.code === '' ? [] : block.code.split('\n')), fence];
    }
    case 'math': {
      const lines = block.latex === '' ? [] : block.latex.split('\n');
      if (lines.some(l => MATH_FENCE_RE.test(l.trim()))) {
        const fence = fenceFor(block.latex);
        return [`${fence}math`, ...lines, fence];
      }
      return ['$$', ...lines, '$$'];
    }
    case 'table': {
      const cols = block.rows[0]?.cells.length ?? 0;
      const row = ({ id: rowId, cells }: TableRow) => `| ${cells.map((c, x) => inline(c.runs, 'cell', state, block.id, { blockId: block.id, field: { cell: [rowId, x] } })).join(' | ')} |`;
      const delim = Array.from({ length: cols }, (_, i) => {
        const a = block.align?.[i];
        return a === 'start' ? ':--' : a === 'center' ? ':-:' : a === 'end' ? '--:' : '---';
      });
      const [head, ...body] = block.rows;
      return head ? [row(head), `| ${delim.join(' | ')} |`, ...body.map(row)] : [];
    }
    case 'divider':
      return ['---'];
    case 'image': {
      const alt = block.alt ? inline([{ text: block.alt.replace(/[\r\n]+/g, ' ') }], 'label', state, block.id) : '';
      const src = block.src.replace(/[\r\n]+/g, '');
      const lines = [`![${alt}${endFor(state.from?.get(block.id)?.images, src, block.alt ?? '') ?? `](${writeDestination(src)})`}`];
      const caption = block.caption?.length ? inline(block.caption, 'block', state, block.id) : '';
      if (caption) lines.push('', ...caption.split('\n'));
      return lines;
    }
    case 'details': {
      const summary: JinshuBlock = { id: block.id, type: 'paragraph', runs: inBold(block.summary) };
      return writeBlocks([summary, ...block.blocks], state);
    }
    case 'columns':
      return writeBlocks(block.columns.flatMap(c => c.blocks), state);
    case 'video':
    case 'audio':
    case 'file': {
      const label = block.type === 'file' ? block.name : block.type === 'audio' ? (block.title ?? block.src) : block.caption?.length ? undefined : block.src;
      const runs: readonly Inline[] = label !== undefined ? [{ text: label }] : (block as { caption: readonly Inline[] }).caption;
      const beside = writeBlocks(blockAsText(block).slice(1), state);
      return [...writeLink(runs, block.src, state, block.id), ...(beside.length > 0 ? [''] : []), ...beside];
    }
    default: {
      return writeBlocks(blockAsText(block), state);
    }
  }
}

function writeLink(runs: readonly Inline[], src: string, state: WriteState, id: string): string[] {
  const text = inline(runs.map(r => ('text' in r ? { ...r, link: undefined } : r)), 'label', state, id);
  return [`[${text || writeDestination(src)}](${writeDestination(src)})`];
}

const BOX_RE = /^\\\[([ xX])\](?=[ \t]|$)/;

/** Each item's own text as its line has it, the box of a task first. */
function itemTexts(block: ListBlock, state: WriteState): string[] {
  const texts = block.items.map(item => inline(item.runs, 'block', state, item.id));
  // A leading `[x] ` stays literal, unescaped, unless every bullet item has one and the list would read as tasks.
  const keepEscapes = block.style === 'bullet' && texts.every(t => BOX_RE.test(t));
  if (block.style === 'task') return texts.map((text, i) => `[${block.items[i].checked ? 'x' : ' '}]${text ? ` ${text}` : ''}`);
  return keepEscapes ? texts : texts.map(text => text.replace(BOX_RE, '[$1]'));
}

/** Whether a nested list may follow text directly: it can interrupt a paragraph. */
const interrupts = (child: JinshuBlock, line: number | string | undefined): boolean =>
  child.type === 'list' && (child.style !== 'ordered' || (child.start ?? 1) === 1) && /^(?:[-*]|\d+[.)]) \S/.test(String(line ?? ''));

/** An item's lines without its marker. */
function writeItem(item: ListItem, text: string, state: WriteState): string[] {
  const out = text.split('\n');
  let mark: string | undefined;
  const children = (item.blocks ?? []).map(child => ({ child, lines: writeBlock(child, state, (mark = markFor(child, mark)), true) })).filter(c => c.lines.length);
  children.forEach(({ child, lines }, c) => {
    // An empty item's content starts on the next line.
    if (!(c === 0 && (text === '' || interrupts(child, lines[0])))) out.push('');
    out.push(...lines);
  });
  return out;
}

function writeList(block: ListBlock, state: WriteState, mark: string): string[] {
  const start = block.start ?? 1;
  const texts = itemTexts(block, state);
  return block.items.flatMap((item, i) => {
    const marker = block.style === 'ordered' ? `${start + i}${mark}` : mark;
    const [first, ...rest] = writeItem(item, texts[i], state);
    return [first ? `${marker} ${first}` : marker, ...indentLines(rest, ' '.repeat(marker.length + 1))];
  });
}

const headingOf = (title: string): JinshuBlock => ({ id: 'title', type: 'heading', level: 1, runs: normalizeInlines([{ text: title.replace(/[\r\n]+/g, ' ') }], { inHeading: true }) });
const frontMatterOf = (d: JinshuDocument): string | undefined => {
  const fm = (d.meta as { frontMatter?: unknown } | undefined)?.frontMatter;
  return typeof fm === 'string' ? fm : undefined;
};
const frontLines = (fm: string) => (fm === '' ? ['---', '---'] : ['---', ...fm.split('\n'), '---']);
const titleLine = (title: string | undefined, state: WriteState): string[] => {
  if (typeof title !== 'string') return [];
  const text = inline([{ text: title.replace(/[\r\n]+/g, ' ') }], 'heading', state, 'title');
  return text === '' ? [] : [`# ${text}`];
};

function canonicalText(d: JinshuDocument, state: WriteState): string {
  const parts: string[] = [];
  const fm = frontMatterOf(d);
  if (fm !== undefined) parts.push(frontLines(fm).join('\n'));
  const title = titleLine(d.title, state);
  if (title.length) parts.push(title[0]);
  const lines = writeBlocks(d.blocks, state, parts.length === 0);
  if (lines.length) parts.push(lines.join('\n'));
  return parts.length ? `${parts.join('\n\n')}\n` : '';
}

// ============================================================================
// Minimal rewrite: unchanged parts keep their original bytes
// ============================================================================

/** One top-level part of the file, by where it stands. */
export interface MarkdownOriginalSegment {
  readonly kind: 'front' | 'blocks';
  /** Offsets of the part's text in the original file, without its last line's newline. */
  readonly start: number;
  readonly end: number;
  /** Ids of the top-level blocks it made, in order; none for link definitions. */
  readonly ids: readonly string[];
}

/**
 * What `markdownToDocument` read: the original text and where each top-level part came from. Opaque and
 * JSON-safe; keep it with the document and pass it to `documentToMarkdown` so unchanged parts keep their bytes.
 */
export interface MarkdownOriginal {
  readonly text: string;
  readonly segments: readonly MarkdownOriginalSegment[];
}

/** A source that knows what its file was before. */
interface KnownSource extends MarkdownOriginal {
  readonly memory?: SourceMemory;
  /** Per block, which writing of its source by hand its bytes come from. */
  readonly hands?: Readonly<Record<string, string>>;
}

/** Lines, counted from 0 at their level, and the blocks they made: none for link definitions and what is dropped. */
interface Unit {
  readonly first: number;
  readonly last: number;
  /** Where in the file it stood, for bytes from before. */
  readonly place?: { readonly first: number; readonly last: number };
  readonly node?: MdNode;
  readonly blocks: readonly JinshuBlock[];
  readonly isFront?: boolean;
  /** The ids inside its blocks are made up from what they say, not those of the document. */
  readonly isUnnamed?: boolean;
}

/** A file read, for writing over it. */
interface ReadFile {
  readonly bom: string;
  readonly eol: string;
  /** Each line with its end as in the file, and without. */
  readonly raw: readonly string[];
  readonly lines: readonly string[];
  readonly units: readonly Unit[];
  readonly refs: ReadonlyMap<string, LinkReference>;
  readonly frontMatter?: string;
}

const readFiles = new WeakMap<MarkdownOriginal, ReadFile>();

const linesOf = (text: string): string[] => text.match(/[^\r\n]*(?:\r\n?|\n)|[^\r\n]+$/g) ?? [];

function readFile(text: string, parsed: Parsed, blocks: readonly JinshuBlock[]): ReadFile {
  const bom = text.startsWith('﻿') ? '﻿' : '';
  const raw = linesOf(text.slice(bom.length));
  let at = 0;
  const units = parsed.spans.map((span): Unit => {
    const made = span.kind === 'front' || blocks.length !== parsed.blocks.length ? [] : blocks.slice(at, at + span.count);
    at += span.kind === 'front' ? 0 : span.count;
    return { first: span.first - 1, last: span.last - 1, blocks: made, ...(span.node ? { node: span.node } : { isFront: true }) };
  });
  return { bom, eol: text.includes('\r\n') ? '\r\n' : '\n', raw, lines: raw.map(line => line.replace(/[\r\n]+$/, '')), units, refs: parsed.refs, frontMatter: parsed.frontMatter };
}

function buildSource(raw: string, parsed: Parsed, doc: JinshuDocument): MarkdownOriginal {
  return sourceOf(raw, readFile(raw, parsed, doc.blocks));
}

function sourceOf(raw: string, file: ReadFile): MarkdownOriginal {
  const starts = [file.bom.length];
  for (const line of file.raw) starts.push(starts[starts.length - 1] + line.length);
  const source: MarkdownOriginal = {
    text: raw,
    segments: file.units.map(({ first, last, blocks, isFront }) => ({
      kind: isFront ? 'front' : 'blocks',
      start: starts[first],
      end: starts[last] + file.lines[last].length,
      ids: blocks.map(block => block.id),
    })),
  };
  readFiles.set(source, file);
  return source;
}

const isSameNode = (a: MdNode, b: MdNode): boolean =>
  a === b || (['type', 'content', 'level', 'fenced', 'info', 'isFormula', 'htmlType', 'extraCells', 'empty'] as const).every(name => a[name] === b[name])
  && a.children.length === b.children.length
  && (a.list === b.list || (a.list?.type === b.list?.type && a.list?.start === b.list?.start && a.list?.bulletChar === b.list?.bulletChar && a.list?.delimiter === b.list?.delimiter))
  && (a.rows === b.rows || (JSON.stringify(a.rows) === JSON.stringify(b.rows) && JSON.stringify(a.align) === JSON.stringify(b.align)))
  && a.children.every((child, i) => isSameNode(child, b.children[i]));

const byLines = new WeakMap<ReadFile, ReadonlyMap<string, Unit>>();
const linesIn = (lines: readonly string[], first: number, last: number) => (first === last ? lines[first] : lines.slice(first, last + 1).join('\n'));

/** Reads `text` whole, line by line, but makes anew only the blocks of parts that `was` has none like: those are what the same part made there. */
function readOver(text: string, was: ReadFile): ReadFile {
  const { frontMatter, lineBase, parts, refs } = parseTree(text, true);
  const bom = text.startsWith('﻿') ? '﻿' : '';
  const raw = linesOf(text.slice(bom.length));
  const lines = raw.map(line => line.replace(/[\r\n]+$/, ''));
  const known = byLines.get(was) ?? new Map(was.units.flatMap(unit => (unit.node ? [[linesIn(was.lines, unit.first, unit.last), unit] as const] : [])));
  byLines.set(was, known);
  const isSameRefs = refsKeyOf(refs) === refsKeyOf(was.refs);
  const units: Unit[] = lineBase > 0 ? [{ first: 0, last: lineBase - 1, blocks: [], isFront: true }] : [];
  const ctx = quietContext(refs);
  for (const { node, first, last } of parts) {
    const own = linesIn(lines, first - 1, last - 1);
    const same = known.get(own);
    // What a text says turns on the definitions only where it has brackets.
    const isMade = same?.node !== undefined && (isSameRefs || !own.includes('[')) && isSameNode(node, same.node);
    units.push({ first: first - 1, last: last - 1, node, blocks: isMade ? same!.blocks : settled(convertNode(node, ctx, TOP)) });
  }
  return { bom, eol: text.includes('\r\n') ? '\r\n' : '\n', raw, lines, units, refs, frontMatter };
}

/** The file of `source`, read again where it was kept as JSON meanwhile. */
function fileOf(source: MarkdownOriginal): ReadFile {
  let file = readFiles.get(source);
  if (!file) {
    const parsed = parseMarkdown(source.text, 'markdown', { whole: true });
    const blocks = parsed.blocks.length > 0 ? [...normalizeDocument({ version: JINSHU_DOC_VERSION, blocks: parsed.blocks }).blocks] : [];
    const ids = source.segments.flatMap(segment => segment.ids);
    const read = readFile(source.text, parsed, blocks.map((block, i) => ({ ...block, id: ids[i] ?? block.id })));
    file = { ...read, units: read.units.map(unit => ({ ...unit, isUnnamed: true })) };
    readFiles.set(source, file);
  }
  return file;
}

const isBare = (runs: readonly Inline[]) => runs.every(run => 'break' in run || ('text' in run && Object.keys(run).length === 1));

/** Without spaces at the edges of lines, which no file holds. */
const trimmed = (runs: readonly Inline[]) => {
  const [first, last] = [runs[0], runs[runs.length - 1]].map(run => (run && 'text' in run ? (run as InlineRun).text : ''));
  return isSpaceOrTab(first?.[0]) || isSpaceOrTab(last?.[last.length - 1]) || runs.some(run => 'break' in run) ? trimLineEdges(runs) : runs;
};

const isEndless = (run: Inline | undefined, end: RegExp) => run === undefined || !('break' in run || ('text' in run && !(run as InlineRun).code && end.test((run as InlineRun).text)));

/** `runs` without spaces and breaks at their ends, which no file holds. */
function endless(runs: readonly Inline[]): readonly Inline[] {
  if (isEndless(runs[0], /^[ \t]/) && isEndless(runs[runs.length - 1], /[ \t]$/)) return runs;
  const own = [...runs];
  const cut = (at: () => number, end: RegExp) => {
    for (let i = at(); !isEndless(own[i], end); i = at()) {
      const text = 'break' in own[i] ? '' : (own[i] as InlineRun).text.replace(end, '');
      if (text === '') own.splice(i, 1);
      else own[i] = { ...own[i], text } as Inline;
    }
  };
  cut(() => 0, /^[ \t]+/);
  cut(() => own.length - 1, /[ \t]+$/);
  return own;
}

const withoutEnds = <T extends JinshuBlock>(block: T): T => (block.type === 'paragraph' || block.type === 'heading' ? { ...block, runs: endless((block as { runs: readonly Inline[] }).runs) } : block);

/** `block` of an item, where a table is a paragraph for each row: without the spaces at the edges of its cells. */
const spokenRow = (block: JinshuBlock): JinshuBlock =>
  block.type === 'paragraph' ? { ...block, runs: block.runs.map(run => ('text' in run && !(run as InlineRun).code ? { ...run, text: (run as InlineRun).text.replace(/[ \t]+\|[ \t]+/g, CELL_GAP) } : run)) } : block;

/** An item with no text of its own has that of the paragraph it starts with. */
function spokenItem(item: Pick<ListItem, 'runs' | 'blocks'>): unknown {
  const runs = trimmed(item.runs);
  const [first, ...rest] = spoken((item.blocks ?? []).map(spokenRow)) as JinshuBlock[];
  const isTextless = runs.every(run => 'text' in run && !(run as InlineRun).code && !hasContent((run as InlineRun).text));
  return first?.type === 'paragraph' && isTextless ? { ...item, runs: first.runs, blocks: rest } : { ...item, runs, blocks: first ? [first, ...rest] : [] };
}

/** `blocks` as a file can hold them: without empty paragraphs. */
function spoken(blocks: readonly JinshuBlock[]): unknown[] {
  return blocks.filter(block => !isBlank(block)).map(block => {
    if ('runs' in block && block.runs) return { ...block, runs: trimmed(block.runs) };
    if (block.type === 'image' && !block.alt) return { ...block, alt: undefined };
    if (block.type === 'table') return { ...block, rows: block.rows.map(row => ({ ...row, cells: row.cells.map(cell => ({ ...cell, runs: trimmed(cell.runs) })) })) };
    const { blocks: inner, items } = block as { blocks?: readonly JinshuBlock[]; items?: readonly { readonly runs: readonly Inline[]; readonly blocks?: readonly JinshuBlock[] }[] };
    return {
      ...block,
      ...(inner ? { blocks: spoken(inner) } : {}),
      ...(items ? { items: items.map(spokenItem) } : {}),
    };
  });
}

/** The comparable meaning of a document: what a reader of the file gets, ids aside. */
function meaning(frontMatter: string | undefined, blocks: readonly JinshuBlock[]): string {
  const doc = normalizeDocument({ version: JINSHU_DOC_VERSION, blocks: [...blocks] });
  return keyOf([frontMatter ?? null, spoken(doc.blocks)]);
}

// What the reader keeps as text although Markdown gives it meaning: inline images, raw HTML, footnote references.
const LITERAL_RES: readonly RegExp[] = [
  /!\[[^\]\n]*\]\([^()\s]*(?:\([^()\s]*\)[^()\s]*)*(?:\s+(?:"[^"\n]*"|'[^'\n]*'))?\)/g,
  /<\/?[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\s*=\s*(?:[^"'=<>`\s]+|'[^'\n]*'|"[^"\n]*"))?)*\s*\/?>/g,
  /\[\^[^\]\s]+\](?!:)/g,
];

/** The raw text of `node` and what is in it, each as the inline reader takes it. */
const textsOf = (node: MdNode): string[] => [
  ...(node.type === 'paragraph' || node.type === 'heading' ? [node.content.replace(/\n$/, '')] : []),
  ...(node.rows ?? []).flat().map(cellSource),
  ...node.children.flatMap(textsOf),
];

/** Where the text of the picture `source` ends. */
function altEnd(source: string): number {
  let depth = 0;
  for (let i = 1; i < source.length; i++) {
    if (source[i] === '\\') i++;
    else if (source[i] === '[') depth++;
    else if (source[i] === ']' && --depth === 0) return i;
  }
  return source.length;
}

function hintsOf(unit: Unit, lines: readonly string[], refs: ReadonlyMap<string, LinkReference>): SourceHints {
  const raw = lines.slice(unit.first, unit.last + 1).join('\n');
  const literals = [...new Set(LITERAL_RES.flatMap(re => raw.match(re) ?? []))];
  const atx = unit.node?.type === 'heading' && unit.node.level! > 4 ? { hashes: unit.node.level as 5 | 6 } : {};
  const [links, images]: [LinkSource[], LinkSource[]] = [[], []];
  if (unit.node && raw.includes(']')) {
    for (const text of textsOf(unit.node)) {
      if (!text.includes(']')) continue;
      const options = { dialect: 'markdown', strict: true, refs } as const;
      const { units, spans } = inlineUnits(text, options);
      let within: string | undefined;
      for (const { mark, start, end, inner, isWhole } of spans) {
        const inside = mark === 'link' && !isWhole ? units.filter(each => inner.start <= each.start && each.end <= inner.end) : [];
        const to = inside.find(each => each.link !== undefined)?.link;
        if (to !== undefined && start < inner.start) links.push({ to, text: inside.map(each => each.ch).join(''), end: endAfter(text.slice(inner.start, inner.end), text.slice(inner.end, end)), within: (within ??= units.map(each => each.ch).join('')), at: units.slice(0, units.indexOf(inside[0])).reduce((sum, { ch }) => sum + ch.length, 0) });
      }
      for (const each of parseInlineNodes(text, options)) {
        if (!('image' in each)) continue;
        const at = altEnd(each.source);
        images.push({ to: each.src, text: each.alt, end: endAfter(each.source.slice(2, at), each.source.slice(at)), within: '', at: 0 });
      }
    }
  }
  return { literals, links, images, ...atx };
}

/** What the bytes of each block of `d` held, or for a new block those of the one before it, from which it may come. */
function sourceHints(d: JinshuDocument, { units, lines, refs }: Pick<ReadFile, 'units' | 'lines' | 'refs'>): { get(id: string): SourceHints | undefined } {
  const unitOf = new Map<string, Unit>();
  const note = (blocks: readonly JinshuBlock[], unit: Unit) => {
    const add = ({ id }: Rec) => void (unitOf.has(id as string) || unitOf.set(id as string, unit));
    visitBlocks(blocks, { block: add, nested: add });
  };
  units.forEach(unit => note(unit.blocks, unit));
  let near: Unit | undefined;
  for (const block of d.blocks) {
    near = unitOf.get(block.id) ?? near;
    if (near) note([block], near);
  }
  // What is gone can have been joined to the one before it.
  const ids = new Set(d.blocks.map(({ id }) => id));
  const goneAfter = new Map<Unit, Unit[]>();
  let last: Unit | undefined;
  units.forEach(unit => {
    if (unit.blocks.some(({ id }) => ids.has(id))) last = unit;
    else if (last && unit.blocks.length > 0) goneAfter.set(last, [...(goneAfter.get(last) ?? []), unit]);
  });
  const read = new Map<Unit, SourceHints>();
  const hintsFor = (unit: Unit): SourceHints => {
    const [own, ...gone] = [unit, ...(goneAfter.get(unit) ?? [])].map(each => hintsOf(each, lines, refs));
    return { ...own, literals: [...new Set([own, ...gone].flatMap(({ literals }) => literals))], links: [own, ...gone].flatMap(({ links }) => links) };
  };
  return {
    get: id => {
      const unit = unitOf.get(id);
      if (unit && !read.has(unit)) read.set(unit, hintsFor(unit));
      return unit && read.get(unit);
    },
  };
}

/** Lines as written: the number of one that stays as it is in the file, or a new one. */
type Lines = readonly (number | string)[];

/** A stretch of what is written: the units it is or stands for, and its lines. */
interface Piece {
  readonly from?: number;
  readonly to?: number;
  readonly lines: Lines;
  readonly isKept?: boolean;
  /** Follows a new line of text with no blank line between. */
  readonly isTight?: boolean;
  /** What a reader gets from it. */
  readonly reads?: readonly JinshuBlock[];
}

interface Rewrite {
  readonly state: WriteState;
  readonly refs: ReadonlyMap<string, LinkReference>;
  /** A rewritten part has a blank line at both ends even where the file has none. */
  readonly isWide?: boolean;
  /** A changed list item or quoted block is written afresh as a whole. */
  readonly isWhole?: boolean;
  /** The items have a box, before and after. */
  readonly isTask?: boolean;
  /** The ids tell which part of it is which. */
  readonly isNamed?: boolean;
  /** Another mark for this list, as the one before it has its own. */
  readonly mark?: string;
}

const range = (from: number, to: number): number[] => Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);
const isSameContent = (a: unknown, b: unknown) => keyOf(a) === keyOf(b);

/** Remembers what `make` made of a block; blocks are never changed in place. */
function perBlock<T>(make: (block: JinshuBlock) => T): (block: JinshuBlock) => T {
  const known = new WeakMap<JinshuBlock, { readonly made: T }>();
  return block => {
    const own = known.get(block) ?? { made: make(block) };
    known.set(block, own);
    return own.made;
  };
}

/** What a block says, ids and the spaces at its ends aside. */
const endlessKey = perBlock(block => keyOf(withoutEnds(block)));
const saysSame = (a: JinshuBlock, b: JinshuBlock) => a === b || endlessKey(a) === endlessKey(b);
/** What a reader of the file gets of a block, ids aside; undefined for one no file holds. */
const spokenKey = perBlock(block => spoken(settled([block])).map(keyOf)[0]);
const readsSame = (a: readonly JinshuBlock[], b: readonly JinshuBlock[]) => {
  const [own, other] = [a, b].map(blocks => blocks.filter(block => !isBlank(block)));
  return own.length === other.length && own.every((block, i) => block === other[i] || spokenKey(block) === spokenKey(other[i]));
};
const idsKey = perBlock(block => {
  const ids: unknown[] = [];
  visitBlocks([block], { block: ({ id }) => void ids.push(id), nested: ({ id }) => void ids.push(id) });
  return ids.join(' ');
});

const quietContext = (refs: ReadonlyMap<string, LinkReference>): ReadContext => {
  let counter = 0;
  return { format: 'markdown', dialect: 'markdown', refs, warn: () => {}, id: prefix => `${prefix}-tmp${counter++}` };
};

const settled = (blocks: readonly JinshuBlock[]): readonly JinshuBlock[] =>
  blocks.length > 0 ? normalizeDocument({ version: JINSHU_DOC_VERSION, blocks: [...blocks] }).blocks : [];

/** `nodes` as units of `lines`, the last of them ending by `end`. */
function unitsOf(nodes: readonly MdNode[], lines: readonly string[], end: number, toBlocks: (node: MdNode) => readonly JinshuBlock[]): Unit[] {
  const filled = nodes.filter(node => !node.empty);
  return filled.map((node, i) => {
    const first = node.line - 1;
    let last = i + 1 < filled.length ? filled[i + 1].line - 2 : end;
    while (last > first && !hasContent(lines[last])) last--;
    return { first, last, node, blocks: settled(toBlocks(node)) };
  });
}

/** `next` over the blocks of `units`: what did not change stays as its lines are. `pairOf` tells which block of `units` one of `next` was. */
function piecesOver(next: readonly JinshuBlock[], units: readonly Unit[], lines: readonly string[], pairOf: (at: number) => number | undefined, where: Where, rewrite: Rewrite, options: { readonly head?: number; readonly banned?: ReadonlySet<number>; /** What is written opens the file. */ readonly isFirst?: boolean; /** Every block of these can be said in Markdown. */ readonly isTop?: boolean } = {}): Piece[] {
  const homes = units.flatMap((unit, n) => unit.blocks.map((block, nth) => ({ n, nth, block })));
  const used = new Set<number>();
  const pieces: Piece[] = [];
  let run: { readonly blocks: JinshuBlock[]; readonly from?: number; to?: number } | null = null;
  /** The mark of the list just written, for one right after it. */
  let mark: string | undefined;
  /** The last paragraph of the file met, for what was split from it. */
  let parted: Unit | undefined;
  const homesTaken = new Set(next.map((_, k) => pairOf(k)));
  const markIn = (unit: Unit | undefined) => (unit?.node?.type === 'list' ? unit.node.list!.bulletChar || unit.node.list!.delimiter : undefined);
  const flush = (after?: string) => {
    if (!run) return;
    const { blocks, from, to } = run;
    run = null;
    const written = writeBlocks(blocks, rewrite.state, Boolean(options.isFirst) && pieces.length === 0, { before: mark, after });
    for (const block of blocks) if (!isBlank(block)) mark = markFor(block, mark, after);
    if (written.length > 0) pieces.push({ from, to, lines: written, ...(options.isTop ? { reads: blocks } : {}) });
  };
  for (let k = 0; k < next.length; ) {
    const at = pairOf(k);
    const home = at === undefined ? undefined : homes[at];
    const n = home && !used.has(home.n) && !options.banned?.has(home.n) ? home.n : undefined;
    const unit = n === undefined ? undefined : units[n];
    const { length } = unit?.blocks ?? [];
    const own = markIn(unit);
    if (own) flush(own);
    const last = pieces[pieces.length - 1]?.to;
    // The two stood like that, or a link definition stays between them.
    if (!run && last !== undefined && (n === last + 1 || units[last + 1]?.blocks.length === 0)) mark = undefined;
    const isJoined = own !== undefined && own === mark;
    if (unit && !isJoined && home!.nth === 0 && k + length <= next.length && unit.blocks.every((_, j) => pairOf(k + j) === at! + j && saysSame(homes[at! + j].block, next[k + j]))) {
      flush();
      pieces.push({ from: n, to: n, lines: range(unit.first, unit.last + 1), isKept: true, reads: next.slice(k, k + length) });
      used.add(n!);
      mark = own;
      k += length;
      continue;
    }
    const other = isJoined ? markFor(next[k], mark, markIn(units[homes[pairOf(k + 1) ?? -1]?.n])) : undefined;
    // A quote in a list item is read as the blocks in it, a table as a paragraph for each row; rows may go.
    const isIn = where.inItem === true && home?.nth === 0 ? unit?.node?.type : undefined;
    const isQuoteInItem = isIn === 'block_quote' && unit!.blocks.every((_, j) => pairOf(k + j) === at! + j);
    let rows = 0;
    if (isIn === 'table') for (let from = at! - 1; k + rows < next.length; rows++) {
      const row = pairOf(k + rows);
      if (row === undefined || row <= from || row >= at! + length) break;
      from = row;
    }
    const now = next.slice(k, k + (rows || (isQuoteInItem ? length : 1)));
    const after = n === undefined ? undefined : units[n + 1];
    if (unit?.node?.type === 'paragraph') parted = unit;
    const moved = home === undefined && parted ? partOver(parted, undefined, lines, next[k], where, rewrite)
      : unit && length === 1 && after?.blocks.length === 1 && !homesTaken.has(at! + 1) ? partOver(unit, after, lines, next[k], where, rewrite)
      : null;
    if (moved) {
      flush();
      const isMerged = n !== undefined;
      pieces.push({ ...(isMerged ? { from: n, to: n + 1 } : {}), lines: moved, reads: [next[k]] });
      if (isMerged) used.add(n).add(n + 1);
      mark = undefined;
      k += 1;
      continue;
    }
    const over = unit && (rows > 0 || now.length === length) ? blockOver(unit, lines, now, where, { ...rewrite, mark: other }) : null;
    if (over) {
      flush();
      pieces.push({ from: n, to: n, lines: over, reads: now });
      mark = other ?? (next[k].type === 'list' ? own : undefined);
      used.add(n!);
      k += now.length;
      continue;
    }
    const only = length === 1 ? n : undefined;
    if (run) {
      run.blocks.push(next[k]);
      run.to = only;
    } else run = { blocks: [next[k]], from: only, to: only };
    if (n !== undefined && length === 1) used.add(n);
    k += 1;
  }
  flush();
  // What makes no block, such as a link definition, stays after the part it followed.
  units.forEach((unit, n) => {
    if (unit.blocks.length > 0 || unit.isFront || n === options.head) return;
    let at = 0;
    pieces.forEach((piece, j) => {
      if (piece.to !== undefined && piece.to < n) at = j + 1;
    });
    pieces.splice(at, 0, { from: n, to: n, lines: range(unit.first, unit.last + 1), isKept: true, reads: [] });
  });
  return pieces;
}

/** The pieces one after another: between two that followed each other in the file, the lines that were there. */
const placeOf = (unit: Unit) => unit.place ?? unit;

function joined(pieces: readonly Piece[], units: readonly Unit[], isWide = false, start = 0): Lines {
  const out: (number | string)[] = [];
  pieces.forEach((piece, i) => {
    const before = pieces[i - 1];
    if (!before) {
      if (piece.from === 0) out.push(...range(start, placeOf(units[0]).first));
    } else if (piece.from !== undefined && before.to !== undefined && piece.from === before.to + 1) {
      const gap = range(placeOf(units[before.to]).last + 1, placeOf(units[piece.from]).first);
      out.push(...gap);
      if (gap.length === 0 && isWide && !(piece.isKept && before.isKept)) out.push('');
    } else if (!piece.isTight) out.push('');
    out.push(...piece.lines);
  });
  return out;
}

/** A changed block with the parts of it that did not change as they are in `lines`; null when it has none or would read otherwise. */
function blockOver(unit: Unit, lines: readonly string[], now: readonly JinshuBlock[], where: Where, rewrite: Rewrite): Lines | null {
  const boxed = where.inItem === true ? boxIn(unit, now, where, rewrite) : undefined;
  if (unit.node?.type === 'paragraph' || unit.node?.type === 'heading' || unit.node?.type === 'html_block') return wordsOver(unit, lines, now, where, rewrite);
  if (boxed === null) return null;
  const [was, next] = boxed ?? [unit.blocks[0], now[0]];
  if (was.type !== next.type || !unit.node) return null;
  const own = { ...rewrite, isNamed: rewrite.isNamed !== false && !unit.isUnnamed && !(boxed && was.type === 'table') };
  for (const how of [own, { ...own, isWide: true }, { ...own, isWhole: true }]) {
    const out =
      was.type === 'list' && next.type === 'list' ? listOver(unit, lines, was, next, where, how)
      : was.type === 'table' && next.type === 'table' ? tableOver(unit, lines, was, next, how)
      : was.type === 'code' && next.type === 'code' ? codeOver(unit, lines, was, next, where)
      : was.type === 'math' && next.type === 'math' ? mathOver(unit, lines, next.latex)
      : was.type === 'quote' || was.type === 'callout' ? quoteOver(unit, lines, was, next as typeof was, where, how)
      : null;
    if (!out) return null;
    const { children } = new BlockParser(0).parse(out.map(line => (typeof line === 'number' ? lines[line] : line)).join('\n'));
    if (meaning(undefined, convertChildren(children, quietContext(rewrite.refs), where)) === meaning(undefined, now)) return out;
  }
  return null;
}

/** The quote, callout or table of `unit` as the file has it, which a list item holds as the blocks of it, with those and with `now`; null where `now` is none. */
function boxIn(unit: Unit, now: readonly JinshuBlock[], where: Where, rewrite: Rewrite): readonly [JinshuBlock, JinshuBlock] | null | undefined {
  if (unit.node?.type !== 'block_quote' && unit.node?.type !== 'table') return undefined;
  const [own] = convertNode(unit.node, quietContext(rewrite.refs), { ...where, inItem: false, quoteDepth: 0 });
  if (own?.type === 'callout') return [{ ...own, blocks: unit.blocks }, { ...own, blocks: now }];
  if (own?.type !== 'table') return [{ id: 'quote', type: 'quote', blocks: unit.blocks }, { id: 'quote', type: 'quote', blocks: now }];
  if (own.rows.length !== unit.blocks.length) return null;
  const rows = now.map((block): TableRow | undefined => {
    const at = unit.blocks.findIndex(({ id }) => id === block.id);
    if (at < 0 || block.type !== 'paragraph') return undefined;
    const cells = saysSame(unit.blocks[at], block) ? own.rows[at].cells : cellsIn(block.runs, own.rows[at].cells);
    return cells && { id: block.id, cells };
  });
  return rows.every(row => row !== undefined) ? [own, { ...own, rows }] : null;
}

/** The cells of a row read as a paragraph, `runs`, which had the cells `was`: with one changed, or as its gaps divide it; undefined where neither goes. */
function cellsIn(runs: readonly Inline[], was: readonly TableCell[]): readonly TableCell[] | undefined {
  // A gap at an end may have lost its space.
  const said = plainText(runs);
  const own = [...(said.startsWith('| ') ? [{ text: ' ' }] : []), ...runs, ...(said.endsWith(' |') ? [{ text: ' ' }] : [])];
  const length = inlineLength(own);
  const part = (from: number, to: number) => splitInlinesAt(splitInlinesAt(own, to)[0], from)[1];
  const sizes = was.map(cell => inlineLength(cell.runs));
  for (let x = 0; x < was.length; x++) {
    const from = sizes.slice(0, x).reduce((sum, size) => sum + size + CELL_GAP.length, 0);
    const to = length - sizes.slice(x + 1).reduce((sum, size) => sum + size + CELL_GAP.length, 0);
    if (to < from) continue;
    const cells = was.map((cell, i) => (i === x ? { ...cell, runs: part(from, to) } : cell));
    if (isSameContent(normalizeInlines(rowRuns(cells)), normalizeInlines(own))) return cells;
  }
  const gaps = [...inlinePlainProjection(own).matchAll(/ \| /g)].map(({ index }) => index);
  if (gaps.length !== was.length - 1) return undefined;
  return was.map((cell, x) => ({ ...cell, runs: part(x === 0 ? 0 : gaps[x - 1] + CELL_GAP.length, gaps[x] ?? length) }));
}

/** `line` past its first `columns` columns: of a marker line all of them, of another only its indentation. */
function pastColumns(line: string, columns: number, isMarked = false): string {
  let column = 0;
  let i = 0;
  while (i < line.length && column < columns && (isMarked || isSpaceOrTab(line[i]))) {
    column += line[i] === '\t' ? 4 - (column % 4) : 1;
    i += 1;
  }
  return ' '.repeat(Math.max(0, column - columns)) + line.slice(i);
}

/** `raw` lines as {@link textLines} takes them. */
function cookLines(raw: string): CookedText {
  let text = '';
  const at: number[] = [];
  let from = 0;
  for (const line of raw.split('\n')) {
    const lead = /^[ \t]*/.exec(line)![0].length;
    if (from > 0) {
      text += '\n';
      at.push(from - 1);
    }
    for (let i = lead; i < line.length; i++) at.push(from + i);
    text += line.slice(lead);
    from += line.length + 1;
  }
  const { length } = text.trimEnd() === text ? text : paragraphSource(text.split('\n'));
  return { text: text.slice(0, length), at: [...at.slice(0, length), (at[length - 1] ?? -1) + 1] };
}

/** The part of `line` without spaces at its ends, `\|` read as in a cell. */
function cookCell(raw: string): CookedText {
  const text = cellSource(raw);
  const at: number[] = [];
  let i = /^[ \t]*/.exec(raw)![0].length;
  for (let k = 0; k < text.length; k++) {
    at.push(i);
    i += text[k] === '|' && raw[i] === '\\' ? 2 : 1;
  }
  return { text, at: [...at, i] };
}

/** `written` over `lines` from `first`: a line that is the same stays one of the file. */
function overLines(written: readonly string[], lines: readonly string[], first: number, last: number): Lines {
  const was = lines.slice(first, last + 1);
  let head = 0;
  while (head < was.length && written[head] === was[head]) head++;
  let tail = 0;
  while (tail < was.length - head && tail < written.length - head && written[written.length - 1 - tail] === was[was.length - 1 - tail]) tail++;
  return written.map((line, i) => {
    const k = i < head ? i : i >= written.length - tail ? i - written.length + was.length : written.length === was.length ? i : -1;
    return was[k] === line ? first + k : line;
  });
}

/** Runs of a paragraph over its own lines, after `lead` on the first of them, which a reader takes as a box. */
function textOver(next: readonly Inline[], lines: readonly string[], first: number, last: number, id: string, rewrite: Rewrite, lead = ''): Lines | null {
  const context = quietContext(rewrite.refs);
  const raw = lines.slice(first, last + 1).join('\n').slice(lead.length);
  const written = editInlines(raw, next, {
    context: 'block',
    ...sourceStyle(rewrite.state, id, next),
    refs: rewrite.refs,
    cook: cookLines,
    read: text => {
      const { children } = new BlockParser(0).parse(lead + text);
      if (children.length !== 1 || children[0].type !== 'paragraph' || children[0].empty) return null;
      const content = textLines(children[0].content, context);
      const nodes = inlineNodes(lead ? content.replace(TASK_RE, '') : content, context, 0);
      return imageBlocks(nodes, context) ? null : asText(nodes, context, 0);
    },
  });
  return written === null ? null : overLines((lead + written).split('\n'), lines, first, last);
}

function headingOver(unit: Unit, lines: readonly string[], next: JinshuBlock, rewrite: Rewrite): Lines | null {
  if (next.type !== 'heading' && next.type !== 'paragraph') return null;
  const context = quietContext(rewrite.refs);
  const [, lead, words] = /^([ \t]*#{1,6}[ \t]*)(.*)$/.exec(lines[unit.first]) ?? ['', '', ''];
  const level = unit.node!.level!;
  const isSetext = unit.last > unit.first;
  if (next.type === 'heading' && next.level !== Math.min(level, 4) && isSetext) return null;
  const mark = next.type === 'heading' && next.level !== Math.min(level, 4) ? lead.replace(/#+/, '#'.repeat(next.level)) : lead;
  const under = lines[unit.last];
  const raw = isSetext ? lines.slice(unit.first, unit.last).join('\n') : words;
  const written = editInlines(raw, next.runs, {
    context: 'heading',
    ...sourceStyle(rewrite.state, next.id, next.runs),
    refs: rewrite.refs,
    cook: text => {
      if (isSetext) return cookLines(text);
      const content = headingSource(text);
      const from = content === '' ? 0 : /^[ \t]*/.exec(text)![0].length;
      return { text: content, at: range(from, from + content.length + 1) };
    },
    read: text => {
      const { children } = new BlockParser(0).parse(isSetext ? `${text}\n${under}` : lead + text);
      if (children.length !== 1 || children[0].type !== 'heading') return null;
      return asText(inlineNodes(children[0].content.split('\n').map(trimMd).join('\n'), context, 0, true), context, 0, true);
    },
  });
  if (written === null) return null;
  return isSetext ? [...overLines(written.split('\n'), lines, unit.first, unit.last - 1), unit.last] : overLines([mark + written], lines, unit.first, unit.last);
}

/** Where the cells of a table's `line` stand, as {@link splitRow} parts them. */
function cellPlaces(line: string): { readonly from: number; readonly to: number }[] {
  const end = line.length - /[ \t]*$/.exec(line)![0].length;
  let from = /^[ \t]*\|?/.exec(line)![0].length;
  const places: { from: number; to: number }[] = [];
  for (let i = from; i < end; i++) {
    if (line[i] === '\\') i++;
    else if (line[i] === '|') {
      places.push({ from, to: i });
      from = i + 1;
    }
  }
  if (from < end || places.length === 0) places.push({ from, to: end });
  return places;
}

function cellOver(raw: string, next: readonly Inline[], target: TextTarget, rewrite: Rewrite): string {
  const { blockId: id } = target;
  const context = quietContext(rewrite.refs);
  const written = editInlines(raw, next, {
    context: 'cell',
    ...sourceStyle(rewrite.state, id, next, target),
    refs: rewrite.refs,
    cook: cookCell,
    read: text => (splitRow(`|${text}|`).length === 1 ? asText(inlineNodes(cellSource(text), context, 0), context, 0) : null),
  });
  if (written !== null) return written;
  const text = inline(next, 'cell', rewrite.state, id, target);
  const [, lead, tail] = /^([ \t]*).*?([ \t]*)$/.exec(raw)!;
  return hasContent(raw) ? `${lead}${text}${tail}` : ` ${text} `;
}

/** `inner` lines of one level as lines of the level `around` it, where they start at `first`. */
function outward(inner: Lines, innerLines: readonly string[], around: readonly string[], first: number, lead: string, pad: string, isLeadKept: boolean): (number | string)[] {
  const isInPlace = isLeadKept && inner.length === innerLines.length;
  return inner.map((line, i) => {
    // In a quote every line has the same before it.
    if (typeof line === 'number' && isLeadKept && (lead === pad || (line === 0) === (i === 0))) return first + line;
    const text = typeof line === 'number' ? innerLines[line] : line;
    // A changed line keeps what stood before it, which in a paragraph can be less than the others have.
    if (isInPlace && hasContent(text) && hasContent(innerLines[i]) && around[first + i].endsWith(innerLines[i])) return around[first + i].slice(0, -innerLines[i].length) + text;
    return hasContent(text) ? (i === 0 ? lead : pad) + text : (i === 0 ? lead : pad).trimEnd();
  });
}

function listOver(unit: Unit, lines: readonly string[], was: ListBlock, next: ListBlock, where: Where, rewrite: Rewrite): Lines | null {
  const nodes = unit.node!.children;
  if (nodes.length !== was.items.length || next.items.length === 0 || where.listDepth >= MAX_LIST_DEPTH) return null;
  const inside: Where = { listDepth: where.listDepth + 1, quoteDepth: where.quoteDepth, inItem: true };
  const parts = unitsOf(nodes, lines, unit.last, () => []);
  const markers = nodes.map((node, j) => {
    const { markerOffset, padding, type } = node.list!;
    const line = lines[parts[j].first];
    const [, indent, mark] = /^(\s*)([*+-]|\d+[.)])/.exec(line) ?? ['', '', '-'];
    const width = markerOffset + padding;
    const words = pastColumns(line, width, true);
    // As it stands in the file, a tab with it, where that is all there is to it.
    const space = line.slice(indent.length + mark.length, line.length - words.length);
    return { indent, mark, space: hasContent(words) && line.endsWith(words) && space !== '' ? space : ' '.repeat(Math.max(1, padding - mark.length)), number: type === 'ordered' ? node.list!.start : undefined, width };
  });
  const isCounted = markers.every(({ number }, j) => number !== undefined && number === markers[0].number! + j);
  const pairs = pairedWith(next.items, was.items, rewrite.isNamed);
  const texts = itemTexts(next, rewrite.state);
  let near = 0;
  let number = next.start ?? 1;
  const pieces = next.items.map((item, i): Piece => {
    const j = pairs.get(i);
    const like = markers[j ?? near];
    if (j !== undefined) near = j;
    // Numbers count on; in a list that does not count, each keeps its own.
    if (i > 0) number = !isCounted && j !== undefined && like.number !== undefined ? like.number : number + (isCounted || markers.length < 2 || markers[0].number !== markers[1].number ? 1 : 0);
    const mark = next.style === 'ordered' ? `${number}${rewrite.mark ?? /[.)]$/.exec(like.mark)?.[0] ?? '.'}` : rewrite.mark ?? (/^[*+-]$/.test(like.mark) ? like.mark : '-');
    const lead = `${like.indent}${mark}${like.space}`;
    const pad = ' '.repeat(like.width + mark.length - like.mark.length);
    if (j === undefined) return { lines: outward(writeItem(item, texts[i], rewrite.state), [], lines, 0, lead, pad, false) };
    const { first, last } = parts[j];
    const inner = lines.slice(first, last + 1).map((line, k) => pastColumns(line, like.width, k === 0));
    const isLeadKept = mark === like.mark || (next.style === 'ordered' && !rewrite.mark && like.number === number);
    const isSame = isSameContent(item, was.items[j]);
    const over = isSame ? range(0, inner.length) : rewrite.isWhole ? null : itemOver(was.items[j], item, texts[i], inner, inside, { ...rewrite, isTask: next.style === 'task' && was.style === 'task' });
    return { from: j, to: j, isKept: isSame && isLeadKept, lines: outward(over ?? writeItem(item, texts[i], rewrite.state), inner, lines, first, lead, pad, isLeadKept) };
  });
  // A new item stands off as the others do.
  const isLoose = parts.length > 1 && parts[1].first > parts[0].last + 1;
  return joined(pieces.map(piece => (isLoose ? piece : { ...piece, isTight: true })), parts, false, unit.first);
}

function itemOver(was: ListItem, next: ListItem, text: string, lines: readonly string[], where: Where, rewrite: Rewrite): Lines | null {
  const { children } = new BlockParser(0).parse(lines.join('\n'));
  const context = quietContext(rewrite.refs);
  const units = unitsOf(children, lines, lines.length - 1, node => convertChildren([node], context, where));
  const first = units.findIndex(({ node }) => node!.type !== 'definitions');
  const head = first >= 0 && units[first].node!.type === 'paragraph' && units[first].blocks.every(block => block.type === 'paragraph') ? first : undefined;
  const rest = units.map((unit, n) => (n === head ? { ...unit, blocks: [] } : unit));
  const blocks = rest.flatMap(unit => unit.blocks);
  if (!isSameContent(blocks, was.blocks ?? [])) return null;
  const pairs = pairedWith(next.blocks ?? [], was.blocks ?? [], rewrite.isNamed);
  const pieces = piecesOver(next.blocks ?? [], unitsFor(rest, was.blocks ?? []), lines, at => pairs.get(at), where, rewrite, { head });
  const isTextSame = isSameContent([was.runs, was.checked], [next.runs, next.checked]);
  const own = head === undefined ? undefined : { from: head, to: head };
  const words: Piece | null = head !== undefined && isTextSame ? { ...own, lines: range(rest[head].first, rest[head].last + 1), isKept: true } : head !== undefined && text !== '' ? { ...own, lines: headOver(rest[head], lines, was, next, rewrite) ?? text.split('\n') } : text === '' && pieces.length === 0 && head === undefined ? null : text === '' && head === undefined ? null : { ...own, lines: text.split('\n') };
  if (words) {
    const at = head === undefined ? 0 : pieces.filter(piece => piece.isKept && piece.to! < head).length;
    pieces.splice(at, 0, words);
    const after = pieces[at + 1];
    if (after && after.from === undefined && (text === '' || interrupts((next.blocks ?? [])[0], after.lines[0]))) pieces[at + 1] = { ...after, isTight: true };
  }
  return pieces.length > 0 ? joined(pieces, rest, rewrite.isWide) : [''];
}

/** An item's own text over its lines, the box of a task with it. */
function headOver(unit: Unit, lines: readonly string[], was: ListItem, next: ListItem, rewrite: Rewrite): Lines | null {
  if (!rewrite.isTask) return textOver(next.runs, lines, unit.first, unit.last, next.id, rewrite);
  const box = /^[ \t]*\[[ xX]\][ \t]*/.exec(lines[unit.first])?.[0];
  if (box === undefined) return null;
  const now = Boolean(was.checked) === Boolean(next.checked) ? box : box.replace(/\[.\]/, next.checked ? '[x]' : '[ ]');
  return textOver(next.runs, lines.map((line, i) => (i === unit.first ? now + line.slice(box.length) : line)), unit.first, unit.last, next.id, rewrite, now)
    ?.map((line, i) => (line === unit.first && now !== box ? now + lines[unit.first].slice(box.length) : line)) ?? null;
}

function quoteOver(unit: Unit, lines: readonly string[], was: QuoteBlock | CalloutBlock, next: QuoteBlock | CalloutBlock, where: Where, rewrite: Rewrite): Lines | null {
  if (rewrite.isWhole || where.quoteDepth >= MAX_QUOTE_DEPTH) return null;
  const inner = lines.slice(unit.first, unit.last + 1).map(line => line.replace(/^ {0,3}> ?/, ''));
  const { children } = new BlockParser(0).parse(inner.join('\n'));
  const context = quietContext(rewrite.refs);
  const inside: Where = { ...where, quoteDepth: where.quoteDepth + 1, inQuote: was.type === 'quote' };
  const toBlocks = (node: MdNode) => convertChildren([node], context, inside);
  let units: Unit[];
  let words: Piece | undefined;
  let body = next.blocks;
  if (was.type === 'callout') {
    const { tone, title } = next as CalloutBlock;
    const [first] = children;
    if (first?.type !== 'paragraph' || first.empty || title?.length) return null;
    const newline = first.content.indexOf('\n');
    const alert = ALERT_RE.exec(trimMd(first.content.slice(0, newline)));
    if (!alert) return null;
    const below = first.content.slice(newline + 1);
    const nodes = [...(hasContent(below) ? [{ ...first, content: below, line: first.line + 1 }] : []), ...children.slice(1)];
    units = [{ first: 0, last: 0, blocks: [] }, ...unitsOf(nodes, inner, inner.length - 1, toBlocks)];
    // Words on the alert's own line are the first paragraph.
    const hasTitle = hasContent(alert[2]);
    const isKept = tone === was.tone && (!hasTitle || (next.blocks.length > 0 && isSameContent(next.blocks[0], was.blocks[0])));
    if (hasTitle && isKept) body = next.blocks.slice(1);
    if (!isSameContent(units.flatMap(part => part.blocks), was.blocks.slice(hasTitle ? 1 : 0))) return null;
    words = isKept ? { from: 0, to: 0, lines: [0], isKept } : { from: 0, to: 0, lines: [`[!${CALLOUT_ALERTS[tone] ?? 'NOTE'}]`] };
  } else {
    units = unitsOf(children, inner, inner.length - 1, toBlocks);
    if (!isSameContent(units.flatMap(part => part.blocks), was.blocks)) return null;
  }
  units = unitsFor(units, was.blocks.slice(was.blocks.length - units.reduce((sum, part) => sum + part.blocks.length, 0)));
  const pairs = pairedWith(body, units.flatMap(part => part.blocks), rewrite.isNamed);
  const pieces = piecesOver(body, units, inner, at => pairs.get(at), inside, rewrite, words ? { head: 0 } : {});
  if (words) {
    pieces.unshift(words);
    if (pieces[1] && body.find(block => !isBlank(block))?.type === 'paragraph') pieces[1] = { ...pieces[1], isTight: true };
  }
  const indent = /^ */.exec(lines[unit.first])![0];
  return outward(pieces.length > 0 ? joined(pieces, units, rewrite.isWide) : [''], inner, lines, unit.first, `${indent}> `, `${indent}> `, true);
}

/** `units`, which say the same as `blocks`, with those in place of their own. */
function unitsFor(units: readonly Unit[], blocks: readonly JinshuBlock[]): Unit[] {
  let at = 0;
  return units.map(unit => ({ ...unit, blocks: unit.blocks.map(() => blocks[at++]) }));
}

/** Which column of `was` each of `next` is, with undefined for a new one. */
function columnsFrom(was: TableBlock, next: TableBlock, pairs: ReadonlyMap<number, number>, { state: { since }, isNamed }: Rewrite): (number | undefined)[] {
  if (since && isNamed) return next.rows[0].cells.map((_, x) => since.column(next.id, x));
  const rows = [...pairs];
  const columnsOf = (table: TableBlock, side: 0 | 1) =>
    table.rows[0].cells.map((_, x) => ({ type: 'column', align: table.align?.[x], cells: rows.map(pair => table.rows[pair[side]].cells[x]?.runs) }));
  const from = pairedWith(columnsOf(next, 0), columnsOf(was, 1));
  return next.rows[0].cells.map((_, x) => from.get(x));
}

function tableOver(unit: Unit, lines: readonly string[], was: TableBlock, next: TableBlock, rewrite: Rewrite): Lines | null {
  const rows = unit.node!.rows!;
  const columns = was.rows[0].cells.length;
  if (rewrite.isWhole || unit.last - unit.first !== rows.length || !next.rows[0]) return null;
  const pairs = pairedWith(next.rows, was.rows, rewrite.isNamed);
  if (next.rows[0].cells.length !== columns) return columnsOver(unit, lines, was, next, pairs, columnsFrom(was, next, pairs, rewrite), rewrite);
  const from = columnsFrom(was, next, pairs, rewrite);
  if (from.some((at, x) => at !== x) || !isSameContent(was.align, next.align)) return columnsOver(unit, lines, was, next, pairs, from, rewrite);
  const cellAt = (row: TableRow, x: number): TextTarget => ({ blockId: next.id, field: { cell: [row.id, x] } });
  const write = (row: TableRow, x: number) => inline(row.cells[x].runs, 'cell', rewrite.state, next.id, cellAt(row, x));
  /** The row with the changed cells written over their places in it. */
  const rowOver = (row: TableRow, j: number): string | undefined => {
    let line = lines[unit.first + (j === 0 ? 0 : j + 1)];
    const places = cellPlaces(line);
    if (places.length < columns || places.some(({ from, to }, x) => line.slice(from, to) !== rows[j][x])) return undefined;
    for (let x = columns - 1; x >= 0; x--) {
      const { from, to } = places[x];
      if (!isSameContent(row.cells[x], was.rows[j].cells[x])) line = line.slice(0, from) + cellOver(line.slice(from, to), row.cells[x].runs, cellAt(row, x), rewrite) + line.slice(to);
    }
    return line;
  };
  const out = next.rows.map((row, i): number | string => {
    const j = pairs.get(i);
    if (j === undefined) return `| ${row.cells.map((_, x) => write(row, x)).join(' | ')} |`;
    if (isSameContent(row, was.rows[j])) return unit.first + (j === 0 ? 0 : j + 1);
    const over = rowOver(row, j);
    if (over !== undefined) return over;
    // Cells past the header's columns are in no document; they stay.
    const cells = [...row.cells.map((cell, x) => (isSameContent(cell, was.rows[j].cells[x]) ? trimMd(rows[j][x] ?? '') : write(row, x))), ...rows[j].slice(columns).map(trimMd)];
    return `| ${cells.join(' | ')} |`;
  });
  return [out[0], unit.first + 1, ...out.slice(1)];
}

/** A table whose columns are others: each cell goes where its column went, those past the header stay last. */
function columnsOver(unit: Unit, lines: readonly string[], was: TableBlock, next: TableBlock, pairs: ReadonlyMap<number, number>, from: readonly (number | undefined)[], rewrite: Rewrite): Lines {
  const columns = was.rows[0].cells.length;
  const cellAt = (row: TableRow, x: number): TextTarget => ({ blockId: next.id, field: { cell: [row.id, x] } });
  const partsOf = (line: string) => cellPlaces(line).map(({ from, to }) => line.slice(from, to));
  const rowOf = (cells: readonly string[]) => `|${cells.map(cell => (hasContent(cell) ? cell : '  ')).join('|')}|`;
  const rule = partsOf(lines[unit.first + 1]);
  const alignOf = (table: TableBlock, x: number) => table.align?.[x] ?? 'start';
  const marks = { start: next.align?.some(each => each !== 'start') ? ' :-- ' : ' --- ', center: ' :-: ', end: ' --: ' };
  const written = next.rows.map((row, i) => {
    const j = pairs.get(i);
    if (j === undefined) return rowOf(row.cells.map((cell, x) => ` ${inline(cell.runs, 'cell', rewrite.state, next.id, cellAt(row, x))} `));
    const parts = partsOf(lines[unit.first + (j === 0 ? 0 : j + 1)]);
    const own = row.cells.map((cell, x) => {
      const at = from[x];
      const raw = at === undefined ? '' : (parts[at] ?? '');
      return at !== undefined && isSameContent(cell, was.rows[j].cells[at]) ? raw : cellOver(raw, cell.runs, cellAt(row, x), rewrite);
    });
    return rowOf([...own, ...parts.slice(columns)]);
  });
  return [written[0], rowOf(from.map((at, x) => (at !== undefined && rule[at] !== undefined && alignOf(was, at) === alignOf(next, x) ? rule[at] : marks[alignOf(next, x)]))), ...written.slice(1)];
}

/** A paragraph or heading over its lines: its words that did not change keep their bytes. */
function wordsOver(unit: Unit, lines: readonly string[], now: readonly JinshuBlock[], where: Where, rewrite: Rewrite): Lines | null {
  const [was, next] = [unit.blocks[0], now[0]];
  if (was.type !== next.type || now.length !== 1 || (next.type !== 'paragraph' && next.type !== 'heading')) return null;
  const { type } = unit.node!;
  for (const over of [
    () => (type === 'heading' ? null : htmlOver(unit, lines, was, next)),
    () => (type === 'html_block' ? null : type === 'heading' ? headingOver(unit, lines, next, rewrite) : textOver(next.runs, lines, unit.first, unit.last, next.id, rewrite)),
  ]) {
    const out = over();
    if (!out) continue;
    const { children } = new BlockParser(0).parse(out.map(line => (typeof line === 'number' ? lines[line] : line)).join('\n'));
    if (meaning(undefined, convertChildren(children, quietContext(rewrite.refs), where)) === meaning(undefined, now)) return out;
  }
  return null;
}

/** A paragraph split from the one at `unit`, or with the one at `other` joined to it, over the lines it had there. */
function partOver(unit: Unit, other: Unit | undefined, lines: readonly string[], next: JinshuBlock, where: Where, rewrite: Rewrite): Lines | null {
  const [was, added] = [unit.blocks[0], other?.blocks[0]];
  if (was?.type !== 'paragraph' || next.type !== 'paragraph' || unit.node?.type !== 'paragraph') return null;
  const [text, own] = [plainText(next.runs), plainText(was.runs)];
  if (!hasContent(text)) return null;
  if (other ? added?.type !== 'paragraph' || other.node?.type !== 'paragraph' || !text.endsWith(plainText(added.runs)) || own.endsWith(plainText(added.runs)) : !own.includes(text)) return null;
  const its = lines.slice(unit.first, unit.last + 1);
  if (other && added?.type === 'paragraph') {
    const second = lines.slice(other.first, other.last + 1);
    const at = text.length - plainText(added.runs).length;
    // The join has no space, and a line break would add one for many readers.
    if (!/\s/.test(text.slice(at - 1, at + 1))) second[0] = its.pop()!.trimEnd() + second[0].trimStart();
    its.push(...second);
  }
  const whole: Unit = { first: 0, last: its.length - 1, node: unit.node, blocks: [was] };
  return wordsOver(whole, its, [next], where, rewrite)?.map(line => (typeof line === 'number' ? its[line] : line)) ?? null;
}

const TAG_RE = /<\/?[A-Za-z][^<>]*>|<!--/;

/** Raw HTML read as text, a break for each line of it: the lines as they stand. */
function htmlOver(unit: Unit, lines: readonly string[], was: JinshuBlock, next: JinshuBlock): Lines | null {
  if (next.type !== 'paragraph' || was.type !== 'paragraph' || !isBare(next.runs)) return null;
  const text = withoutEnds(next).runs.map(run => ('break' in run ? '\n' : (run as InlineRun).text)).join('');
  // An edit can leave HTML that is a paragraph to a reader, with a line of it each where the document has a break.
  const isStillHtml = unit.node!.type === 'html_block' || (unit.last > unit.first + 1 && TAG_RE.test(text) && was.runs.every(run => !('break' in run)) && next.runs.filter(run => 'break' in run).length === unit.last - unit.first);
  return isStillHtml ? overLines(text.split('\n'), lines, unit.first, unit.last) : null;
}

/** `text` as the lines of a fenced block that starts at the column `offset`. */
const fencedLines = (text: string, offset = 0) => (text === '' ? [] : text.split('\n').map(line => (line === '' ? '' : ' '.repeat(offset) + line)));

/** A formula keeps its fence, or the dollars on one line with it. */
function mathOver(unit: Unit, lines: readonly string[], latex: string): Lines | null {
  if (unit.first === unit.last) return latex.includes('\n') ? null : [lines[unit.first].replace(/\$\$.*\$\$/, () => `$$ ${latex} $$`)];
  return [unit.first, ...overLines(fencedLines(latex, unit.node!.fenceOffset), lines, unit.first + 1, unit.last - 1), unit.last];
}

/** The fence stays with all it says besides the language, longer where the code has one as long. */
function codeOver(unit: Unit, lines: readonly string[], was: CodeBlock, next: CodeBlock, where: Where): Lines | null {
  const { fenced, fenceOffset } = unit.node!;
  if (!fenced && was.language === next.language && hasContent(next.code.split('\n')[0])) {
    return overLines(next.code.replace(/\n+$/, '').split('\n').map(line => (hasContent(line) ? `    ${line}` : line)), lines, unit.first, unit.last);
  }
  if (!fenced || unit.last === unit.first) return null;
  const inside = overLines(fencedLines(next.code, fenceOffset), lines, unit.first + 1, unit.last - 1);
  const [, indent, fence, space, word, rest] = /^( *)(`{3,}|~{3,})([ \t]*)(\S*)(.*)$/.exec(lines[unit.first]) ?? ['', '', '```', '', '', ''];
  const inCode = Math.max(0, ...(next.code.match(fence[0] === '`' ? /`{3,}/g : /~{3,}/g) ?? []).map(run => run.length));
  const isLong = inCode < fence.length;
  if (isLong && was.language === next.language) return [unit.first, ...inside, unit.last];
  const mark = isLong ? fence : fence[0].repeat(inCode + 1);
  const language = was.language === next.language ? word : next.language === 'text' && !hasContent(rest) ? '' : fenceWord(next.language, where.inItem);
  return [`${indent}${mark}${space}${language}${rest}`, ...inside, isLong ? unit.last : `${indent}${mark}`];
}

const FRONT_ID = '---';

/** The parts of `source` as they would be kept. */
function bytesOf({ text, segments, hands }: KnownSource): BlockBytes[] {
  return segments.flatMap(({ kind, start, end, ids: own }): BlockBytes[] => {
    const ids = kind === 'front' ? [FRONT_ID] : own;
    return ids.length === 0 ? [] : [{ ids, text: text.slice(start, end), ...(hands?.[ids[0]] !== undefined ? { hand: hands[ids[0]] } : {}) }];
  });
}

const refsKeys = new WeakMap<ReadonlyMap<string, LinkReference>, string>();
/** Tells link definitions apart, on which it turns what a text says. */
function refsKeyOf(refs: ReadonlyMap<string, LinkReference>): string {
  const key = refsKeys.get(refs) ?? hashString(JSON.stringify([...refs]));
  refsKeys.set(refs, key);
  return key;
}

/** Tells documents apart by all a file of them says, and the ids of their blocks. */
const stateKey = (frontMatter: string | undefined, blocks: readonly JinshuBlock[]) => shortKey(JSON.stringify([frontMatter ?? null, ...blocks.flatMap(block => blockState(block) ?? [])]));
const blockState = perBlock(block => (isBlank(block) ? undefined : shortKey(JSON.stringify(spoken([block])))));

const fileKeys = new WeakMap<ReadFile, string>();

function fileKeyOf(source: MarkdownOriginal): string {
  const file = fileOf(source);
  const key = fileKeys.get(file) ?? stateKey(file.frontMatter, blocksIn(file));
  fileKeys.set(file, key);
  return key;
}

/** The file `d` has, or had when it last said what it says, with the link definitions of `source`; undefined where it had none, or blocks were written by hand since. */
function sameAgain(d: JinshuDocument, source: KnownSource, isStale: boolean): Omit<Written, 'misread'> | undefined {
  const key = stateKey(frontMatterOf(d), d.blocks);
  if (!isStale && key === fileKeyOf(source)) return { text: source.text, source };
  const was = source.memory && fileWith(source.memory, key, file => file.segments.every(({ ids }) => ids.every(id => file.hands?.[id] === source.hands?.[id])));
  if (!was) return undefined;
  const { text } = withDefinitions(was, was, source);
  const read = readOver(text, fileOf(source));
  return saysDocument(read, d.blocks, frontMatterOf(d)) ? { text, read } : undefined;
}

const saysDocument = (read: ReadFile, blocks: readonly JinshuBlock[], frontMatter: string | undefined) => (read.frontMatter ?? null) === (frontMatter ?? null) && readsSame(blocksIn(read), blocks);
const blocksIn = (file: ReadFile) => file.units.flatMap(unit => unit.blocks);

/** `source` knowing what `before`, oldest first, had of blocks that stand otherwise in it, and all that the last of them knew. */
function remembering(source: KnownSource, before: readonly KnownSource[], hands = source.hands): MarkdownOriginal {
  const now: KnownSource = { text: source.text, segments: source.segments, ...(hands && Object.keys(hands).length > 0 ? { hands } : {}) };
  const own = new Map(bytesOf(now).map(bytes => [bytes.ids[0], bytes]));
  let memory = before[before.length - 1]?.memory ?? NO_MEMORY;
  for (const each of before) {
    const news = bytesOf(each).filter(bytes => !isSameBytes(own.get(bytes.ids[0]), bytes));
    if (news.length > 0) {
      const file = fileOf(each);
      const units = new Map(file.units.map(unit => [unit.blocks[0]?.id, unit]));
      const says = (id: string) => ({ refs: refsKeyOf(file.refs), key: units.has(id) ? shortKey(keyOf(units.get(id)!.blocks.map(withoutEnds))) : null });
      memory = withBlocks(memory, news.map(bytes => ({ ...bytes, ...says(bytes.ids[0]) })));
    }
    const key = fileKeyOf(each);
    if (each.text !== source.text || key !== fileKeyOf(source)) memory = withFile(memory, { text: each.text, segments: each.segments, ...(each.hands ? { hands: each.hands } : {}), key });
  }
  const out: KnownSource = { ...now, ...(memory === NO_MEMORY ? {} : { memory }) };
  const file = readFiles.get(source);
  if (file) readFiles.set(out, file);
  return out;
}

/**
 * The file `now`, in the place of `was`. `isByHand` says that somebody wrote it, here or in another program, and
 * not {@link documentToMarkdown}: a block whose bytes they changed, or that they wrote, has no others from before that.
 */
export function followSource(was: MarkdownOriginal | undefined, now: MarkdownOriginal, options: { readonly isByHand: boolean }): MarkdownOriginal {
  if (!was || was === now) return now;
  const known = (was as KnownSource).hands;
  const hands: Record<string, string> = {};
  const of = new Map(bytesOf(was).map(bytes => [bytes.ids[0], bytes]));
  const hand = newBlockId('by');
  for (const { ids: [id], text } of bytesOf(now)) {
    const before = of.get(id);
    const at = options.isByHand && before?.text !== text ? hand : known?.[id];
    if (at !== undefined) hands[id] = at;
  }
  // A block that is gone comes back by its own bytes.
  for (const [id, at] of Object.entries(known ?? {})) hands[id] ??= at;
  return remembering(now, [was], hands);
}

/** The link definitions between the blocks of a file, by what they define, with the text of each. */
function definitionsIn(source: MarkdownOriginal): Map<string, { readonly text: string; readonly start: number; readonly end: number; readonly after?: string }> {
  const out = new Map<string, { text: string; start: number; end: number; after?: string }>();
  let after: string | undefined;
  for (const { kind, start, end, ids } of source.segments) {
    if (kind === 'front') continue;
    if (ids.length > 0) after = ids[ids.length - 1];
    else {
      const text = source.text.slice(start, end);
      const cooked = text.replace(/\r\n?/g, '\n');
      // Offsets stand for a file whose lines end otherwise too.
      const at = (k: number) => start + (cooked === text ? k : text.split(/\r\n?|\n/).join('\n').slice(0, k).split('\n').length - 1 + k);
      let from = 0;
      while (from < cooked.length) {
        const lead = /^[ \t]*/.exec(cooked.slice(from))![0].length;
        const def = parseRefDef(cooked.slice(from + lead));
        if (!def) break;
        const to = from + lead + def.length;
        const key = normalizeLabel(def.label);
        const isEnded = cooked[to - 1] === '\n';
        if (!out.has(key)) out.set(key, { text: cooked.slice(from, isEnded ? to - 1 : to), start: at(from), end: at(isEnded ? to - 1 : to), ...(after !== undefined ? { after } : {}) });
        from = to;
      }
    }
  }
  return out;
}

const unlike = new WeakMap<MarkdownOriginal, boolean>();
/** Whether `source` may have two links or pictures that look alike and are written differently; false is certain. */
export function mayHaveAlike(source: MarkdownOriginal): boolean {
  const mayHave = unlike.get(source) ?? /\]\[|\]\([^)\n]*[ \t]["'(]/.test(source.text);
  unlike.set(source, mayHave);
  return mayHave;
}
/** Whether `d` changed a block in which two links or pictures look alike to a reader and are written differently, so that later, by what the two say, none could tell which of them went. */
export function isAmbiguous(d: JinshuDocument, source: MarkdownOriginal): boolean {
  if (!mayHaveAlike(source)) return false;
  const file = fileOf(source);
  const now = new Map(d.blocks.map(block => [block.id, block]));
  return file.units.some(unit => {
    if (unit.blocks.length === 0 || !unit.node || unit.blocks.every(block => now.has(block.id) && saysSame(block, now.get(block.id)!))) return false;
    const { links, images } = hintsOf(unit, file.lines, file.refs);
    const ends = new Map<string, string>();
    return [...links, ...images].some(({ to, text, end }) => {
      const key = JSON.stringify([to, text]);
      const other = ends.get(key);
      ends.set(key, end);
      return other !== undefined && other !== end;
    });
  });
}

/** The text of `current` with the definitions that differ between `from` and `to` as `to` has them; `clashes` are those `current` has otherwise than both. */
function withDefinitions(current: MarkdownOriginal, from: MarkdownOriginal, to: MarkdownOriginal, keepsClashes = false): { readonly text: string; readonly clashes: readonly string[] } {
  const [now, was, next] = [current, from, to].map(definitionsIn);
  const eol = current.text.includes('\r\n') ? '\r\n' : '\n';
  const patches: { readonly start: number; readonly end: number; readonly text: string }[] = [];
  const clashes: string[] = [];
  const nextKeys = [...next.keys()];
  const placeAfter = (key: string): { readonly at: number; readonly isBeside: boolean } => {
    // Beside the one it stood beside, else after the block it stood after, else at the end.
    const i = nextKeys.indexOf(key);
    for (let k = i - 1; k >= 0; k--) {
      const beside = next.get(nextKeys[k])!.after === next.get(key)!.after ? now.get(nextKeys[k]) : undefined;
      if (beside) return { at: beside.end, isBeside: true };
    }
    const after = next.get(key)!.after;
    const block = after === undefined ? undefined : current.segments.find(({ ids }) => ids.includes(after));
    return { at: block?.end ?? current.text.trimEnd().length, isBeside: false };
  };
  for (const key of new Set([...was.keys(), ...nextKeys])) {
    const [a, b, c] = [was, next, now].map(each => each.get(key));
    if (a?.text === b?.text || c?.text === b?.text) continue;
    if (c?.text !== a?.text) {
      clashes.push(key);
      if (keepsClashes) continue;
    }
    const text = b?.text.replace(/\n/g, eol);
    if (c && text !== undefined) patches.push({ start: c.start, end: c.end, text });
    else if (c) {
      // Its line goes with it, and where nothing stands beside it the blank line before.
      const before = /(?:\r\n?|\n)[ \t]*$/.exec(current.text.slice(0, c.start))?.[0].length ?? 0;
      const isAlone = /^[ \t]*(?:$|\r?\n[ \t]*(?:\r?\n|$))/.test(current.text.slice(c.end)) && /(?:^|\n)[ \t]*\r?\n[ \t]*$/.test(current.text.slice(0, c.start));
      const blank = isAlone ? (/(?:\r\n?|\n)[ \t]*$/.exec(current.text.slice(0, c.start - before))?.[0].length ?? 0) : 0;
      patches.push({ start: c.start - before - blank, end: c.end, text: '' });
    } else if (text !== undefined) {
      const { at, isBeside } = placeAfter(key);
      patches.push({ start: at, end: at, text: at === 0 ? `${text}${eol}${eol}` : `${isBeside ? eol : eol + eol}${text}` });
    }
  }
  let text = current.text;
  // Those put at one place stay in their order.
  for (const { start, end, text: written } of patches.map((patch, i) => ({ ...patch, i })).sort((a, b) => b.start - a.start || b.i - a.i)) text = text.slice(0, start) + written + text.slice(end);
  return { text, clashes };
}

/**
 * `current`, the file under `doc`, with what was written by hand between `from` and `to`: other link definitions, and
 * other bytes for blocks. Turned round it takes that back. `clashes` are definitions `current` has otherwise than both, and
 * blocks whose other bytes say what `doc`, where others wrote, leaves no place for.
 */
export function moveSource(doc: JinshuDocument, current: MarkdownOriginal, from: MarkdownOriginal, to: MarkdownOriginal, options: { readonly registry?: JinshuRegistry; /** Those stay as `current` has them. */ readonly keepsClashes?: boolean } = {}): { readonly source: MarkdownOriginal; readonly clashes: readonly string[] } {
  const registry = options.registry ?? emptyRegistry;
  const { text, clashes } = withDefinitions(current, from, to, options.keepsClashes);
  const [now, was, next] = [current, from, to].map(each => (each as KnownSource).hands ?? {});
  const hands: Record<string, string | undefined> = { ...now };
  for (const id of new Set([was, next].flatMap(each => Object.keys(each)))) if (was[id] !== next[id]) hands[id] = next[id];
  const read = (each: string, blocks = doc) => markdownToDocument(each, { registry, previous: blocks }).original;
  const sameIds = text === current.text ? current : read(text);
  const known = Object.fromEntries(Object.entries(hands).filter((entry): entry is [string, string] => entry[1] !== undefined));
  // What stands there is not of the hand that counts, so that is written again.
  const turned = remembering(sameIds, [to, current], known);
  const stale = new Set(Object.keys({ ...now, ...known }).filter(id => now[id] !== known[id]));
  const written = writeWithSource(normalizeDocument({ ...doc, blocks: withFileNames(doc.blocks) }), turned, { stale })?.text;
  const source = written === undefined || written === turned.text ? turned : remembering(read(written), [to, current], known);
  return { source, clashes: [...clashes, ...unplaced(from, to, current, source)] };
}

/** What the bytes of a block say that the document does not show, each with a name of its own: how a link or picture ends, the cells past a table's header, the rest of a fence's line. */
function hiddenIn(source: MarkdownOriginal): (id: string) => ReadonlyMap<string, string> {
  const file = fileOf(source);
  const units = new Map(file.units.flatMap(unit => (unit.blocks.length > 0 ? [[unit.blocks[0].id, unit]] : [])));
  return id => {
    const unit = units.get(id);
    const out = new Map<string, string>();
    if (!unit?.node) return out;
    const { links, images } = hintsOf(unit, file.lines, file.refs);
    for (const { to, end } of [...links, ...images]) {
      let nth = 0;
      while (out.has(`${to} ${nth}`)) nth++;
      out.set(`${to} ${nth}`, end);
    }
    unit.node.rows?.forEach((row, y) => out.set(`row ${y}`, row.slice(unit.node!.align!.length).map(trimMd).join('|')));
    if (unit.node.type === 'code_block') out.set('fence', FENCE_REST_RE.exec(file.lines[unit.first])?.[1] ?? '');
    return out;
  };
}

/**
 * The blocks with other bytes in `to` than in `from` where words new there, or new in `current`, would be in none:
 * `now` is what the two make. A block `to` changed past its bytes is as `to` has it.
 */
function unplaced(from: MarkdownOriginal, to: MarkdownOriginal, current: MarkdownOriginal, now: MarkdownOriginal): string[] {
  const [was, theirs, is] = [from, current, now].map(source => new Map(bytesOf(source).map(({ ids, text }) => [ids[0], text])));
  const wordsIn = (text = '') => new Set(text.match(/[\p{L}\p{N}]+/gu) ?? []);
  const own = new Map(bytesOf(to).map(({ ids, text }) => [ids[0], text]));
  // What `to` took out, or wrote anew under another id, others may have written in.
  const isWrittenIn = (id: string) => !own.has(id) && theirs.has(id) && theirs.get(id) !== was.get(id);
  const gone = [...was.keys()].filter(isWrittenIn).filter(id => {
    const [old, there] = [wordsIn(was.get(id)), wordsIn(to.text)];
    return [...wordsIn(theirs.get(id))].some(word => !old.has(word) && !there.has(word));
  });
  const news = bytesOf(to).filter(({ ids: [id], text }) => was.has(id) && was.get(id) !== text);
  if (news.length === 0) return gone;
  const [before, after] = [from, to].map(source => new Map(fileOf(source).units.flatMap(({ blocks }) => (blocks.length > 0 ? [[blocks[0].id, keyOf(blocks.map(withoutEnds))]] : []))));
  const [hidden, others, mine] = [from, current, to].map(hiddenIn);
  return [...gone, ...news.flatMap(({ ids: [id], text }) => {
    // Both wrote another one, though neither may have a new word.
    const [a, b, c] = [hidden, others, mine].map(each => each(id));
    if ([...a].some(([key, was]) => b.has(key) && c.has(key) && new Set([was, b.get(key), c.get(key)]).size === 3)) return [id];
    const made = wordsIn(before.get(id) === after.get(id) ? is.get(id) : text);
    const old = wordsIn(was.get(id));
    return [...wordsIn(text), ...wordsIn(theirs.get(id))].every(word => old.has(word) || made.has(word)) ? [] : [id];
  })];
}

/** The file with the bytes of before for each block that they suit better than its own of now. */
interface Recalled extends Pick<ReadFile, 'units' | 'lines' | 'raw'> {
  readonly front?: readonly string[];
}

/** How much of the longer one two texts share at their ends. */
function likeness(a: string, b: string): number {
  if (a === b) return 1;
  const most = Math.min(a.length, b.length);
  let head = 0;
  while (head < most && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < most - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  return (head + tail) / Math.max(a.length, b.length, 1);
}

const endlessLines = (text: string) => linesOf(text).map(line => line.replace(/[\r\n]+$/, ''));

function unitFrom({ ids, text }: BlockBytes, base: number, refs: ReadonlyMap<string, LinkReference>): Unit | null {
  const parser = new BlockParser(base);
  const nodes = parser.parse(text.replace(/\r\n?/g, '\n')).children.filter(node => !node.empty);
  if (nodes.length !== 1) return null;
  // Its own definitions of before are none where the file has other ones.
  for (const [label, ref] of parser.refs) {
    const now = refs.get(label);
    if (now && (now.href !== ref.href || now.title !== ref.title)) return null;
  }
  const blocks = settled(convertNode(nodes[0], quietContext(new Map([...parser.refs, ...refs])), TOP));
  if (blocks.length !== ids.length) return null;
  return { first: base, last: base + endlessLines(text).length - 1, node: nodes[0], blocks: blocks.map((block, i) => ({ ...block, id: ids[i] })), isUnnamed: true };
}

// Copied bytes are candidates only. The writer checks them against the new blocks and the receiving file's definitions.
export function withCopied(source: KnownSource, pieces: readonly [string, string][]): MarkdownOriginal {
  const news = pieces.map(([id, text]) => ({ ids: [id], text, refs: '', key: null, hand: source.hands?.[id] }));
  return { ...source, memory: withBlocks(source.memory ?? NO_MEMORY, news) } as KnownSource;
}

/** What bytes of before say with the definitions they were last read with; long ones are read each time. */
const readAgain = new WeakMap<object, { readonly refs: string; readonly key: string | null; readonly said?: string | null }>();
const MOST_SAID = 10_000;

/** Of the blocks of `d` that `source` has bytes of from before, those that suit them best. `stale` have no bytes in the file that count. */
function recalled(d: JinshuDocument, source: KnownSource, file: ReadFile, stale?: ReadonlySet<string>): Recalled {
  const { memory } = source;
  if (!memory || memory.blocks.size === 0) return file;
  const refsKey = refsKeyOf(file.refs);
  const homeOf = new Map<string, number>();
  file.units.forEach((unit, n) => unit.blocks.forEach(({ id }) => homeOf.set(id, n)));
  const units: Unit[] = [...file.units];
  const [lines, raw] = [[...file.lines], [...file.raw]];
  const add = ({ text }: BlockBytes) => {
    raw.push(...linesOf(text));
    lines.push(...endlessLines(text));
  };
  /** What bytes say with these definitions. */
  const saidIn = (about: object, bytes: () => BlockBytes): string | null => {
    const known = readAgain.get(about);
    if (known?.refs === refsKey && known.said !== undefined) return known.said;
    const unit = unitFrom(bytes(), 0, file.refs);
    const said = unit && keyOf(unit.blocks.map(withoutEnds));
    readAgain.set(about, { refs: refsKey, key: said === null ? null : shortKey(said), ...(said === null || said.length <= MOST_SAID ? { said } : {}) });
    return said;
  };
  d.blocks.forEach((block, k) => {
    const candidates = memory.blocks.get(block.id);
    if (!candidates || isBlank(block)) return;
    const n = homeOf.get(block.id);
    const own = n === undefined ? undefined : file.units[n];
    const wants = new Map<number, string>();
    const wanted = (count: number): string => {
      const said = wants.get(count) ?? keyOf(d.blocks.slice(k, k + count).map(withoutEnds));
      wants.set(count, said);
      return said;
    };
    const isStale = stale?.has(block.id) === true;
    let best = !own || isStale ? -1 : own.blocks[0].id === block.id ? likeness(wanted(own.blocks.length), keyOf(own.blocks.map(withoutEnds))) : 0;
    if (best === 1) return;
    const isMine = ({ hand, ids }: Omit<BlockBytes, 'text'>) => hand === source.hands?.[block.id] && ids.every((id, i) => d.blocks[k + i]?.id === id);
    let chosen = blockThat(candidates, (says, read) => {
      if (!isMine(says)) return false;
      const known = says.refs === refsKey ? says : readAgain.get(says);
      const said = wanted(says.ids.length);
      if (known?.refs === refsKey && known.key !== shortKey(said)) return false;
      return saidIn(says, () => ({ ...says, text: read() })) === said;
    });
    if (!chosen) {
      for (const { about, bytes } of latestOf(candidates)) {
        const key = isMine(bytes) ? saidIn(about, () => bytes) : null;
        const like = key === null ? -1 : likeness(wanted(bytes.ids.length), key);
        if (like > best) [best, chosen] = [like, bytes];
      }
    }
    if (!chosen) return;
    const unit = unitFrom(chosen, lines.length, file.refs)!;
    add(chosen);
    if (n !== undefined && own!.blocks.length === unit.blocks.length && own!.blocks.every((each, i) => each.id === unit.blocks[i].id)) units[n] = { ...unit, place: { first: own!.first, last: own!.last } };
    // Beside no other: a hole on each side, for one that follows it stood elsewhere.
    else units[units.length + 1] = unit;
  });
  const fm = frontMatterOf(d);
  const front = fm === undefined || fm === file.frontMatter ? undefined : blockThat(memory.blocks.get(FRONT_ID) ?? [], (_, read) => (FRONT_MATTER_RE.exec(read().replace(/\r\n?/g, '\n'))?.[1] ?? '') === fm);
  return {
    units,
    lines,
    raw,
    ...(front ? { front: endlessLines(front.text) } : {}),
  };
}

/** What a fence's line says after the language. */
const FENCE_REST_RE = /^[ \t]*(?:`{3,}|~{3,})[ \t]*\S+[ \t]+(\S.*)$/;

const timesIn = (text: string, part: string) => text.split(part).length - 1;

/** What `units` held that the document does not show, a link's title, cells past a table's header, the rest of a fence's line, and `text` lacks though its block is still there. */
function unseenLost(d: JinshuDocument, units: readonly Unit[], file: ReadFile, text: string): string[] {
  const now = new Map(d.blocks.map(block => [block.id, block]));
  const was = file.raw.join('');
  return units.flatMap(unit => {
    const own = unit.blocks.flatMap(({ id }) => now.get(id) ?? []);
    if (own.length === 0 || !unit.node) return [];
    const said = JSON.stringify(own);
    const { links, images } = hintsOf(unit, file.lines, file.refs);
    const titles = [...links, ...images].flatMap(({ to, end }) => (said.includes(JSON.stringify(to)) ? (TITLE_RE.exec(end)?.[1] ?? []) : []));
    const cells = (unit.node.rows ?? []).flatMap(row => row.slice(unit.node!.align!.length).map(trimMd).filter(hasContent));
    const info = unit.node.type === 'code_block' ? (FENCE_REST_RE.exec(file.lines[unit.first])?.[1] ?? []) : [];
    return [...titles, ...cells, ...[info].flat()].filter(part => timesIn(text, part) < timesIn(was, part));
  });
}

/** Where in the file each block stands, by its id: of a new one that says all a gone or emptied one said, the place of that. */
function homesFor(blocks: readonly JinshuBlock[], were: readonly JinshuBlock[]): ReadonlyMap<string, number> {
  const homes = new Map(were.map(({ id }, i) => [id, i]));
  const fresh = blocks.filter(({ id }) => !homes.has(id));
  if (fresh.length === 0) return homes;
  const there = new Set(blocks.flatMap(block => (isBlank(block) ? [] : [block.id])));
  const free = new Map<string, number[]>();
  were.forEach((block, i) => {
    if (there.has(block.id)) return;
    const key = keyOf(withoutEnds(block));
    free.set(key, [...(free.get(key) ?? []), i]);
  });
  for (const block of fresh) {
    const at = free.get(keyOf(withoutEnds(block)))?.shift();
    if (at === undefined) continue;
    homes.delete(were[at].id);
    homes.set(block.id, at);
  }
  return homes;
}

interface Written {
  readonly text: string;
  readonly misread: readonly string[];
  /** What the file said besides what the document shows, and says no more. */
  readonly unseen?: readonly string[];
  /** `text`, as it was read to check it. */
  readonly read?: ReadFile;
  /** The file is as it was. */
  readonly source?: MarkdownOriginal;
}

/** The source of a file that was written for `blocks` and read back, its parts by their ids; undefined where not every id is known. */
function sourceWritten(text: string, read: ReadFile, blocks: readonly JinshuBlock[]): MarkdownOriginal | undefined {
  const own = blocks.filter(block => !isBlank(block));
  let at = 0;
  let isKnown = true;
  const named = (made: JinshuBlock): JinshuBlock => {
    const now = own[at++];
    if (made === now || (now && idsKey(made) === idsKey(now))) return made !== now && keyOf(made) === keyOf(now) ? now : made;
    const copy = JSON.parse(JSON.stringify(made)) as JinshuBlock;
    const nodes = 1 + (idsKey(copy).match(/ /g)?.length ?? 0);
    isKnown &&= now !== undefined && assignIds([copy as unknown as Rec], [now]).size === nodes;
    return copy;
  };
  const units = read.units.map(({ isUnnamed: _, ...unit }) => (unit.blocks.length > 0 ? { ...unit, blocks: unit.blocks.map(named) } : unit));
  return isKnown && at === own.length ? sourceOf(text, { ...read, units }) : undefined;
}

/** `source`, kept as JSON meanwhile, with the parts inside its blocks known by their ids in `doc`; undefined where the two do not say the same. */
export function namedFor(doc: JinshuDocument, source: MarkdownOriginal): MarkdownOriginal | undefined {
  const file = fileOf(source);
  const d = { ...doc, blocks: withFileNames(doc.blocks) };
  return saysDocument(file, d.blocks, frontMatterOf(d)) ? sourceWritten(source.text, file, d.blocks) : undefined;
}

/** Writes `d` keeping the original bytes of every part that did not change; `misread` are blocks a reader would get otherwise. */
function writeWithSource(d: JinshuDocument, source: MarkdownOriginal, options: { readonly stale?: ReadonlySet<string>; /** Markdown can say all of `d`. */ readonly isSayable?: boolean; readonly state?: WriteState; readonly since?: SinceFile } = {}): Written | null {
  const file = fileOf(source);
  const { eol } = file;
  const again = sameAgain(d, source, (options.stale?.size ?? 0) > 0);
  if (again) return { ...again, misread: [] };
  const { units, lines, raw, front } = recalled(d, source, file, options.stale);
  const rewrite: Rewrite = { state: { exact: true, inexact: options.state?.inexact ?? new Set(), ...(options.since ? { since: options.since } : {}), from: sourceHints(d, { units, lines, refs: file.refs }), refs: file.refs }, refs: file.refs };
  const homeOf = homesFor(d.blocks, units.flatMap(unit => unit.blocks));
  const fm = frontMatterOf(d);
  const hasFront = units[0]?.isFront === true;
  const banned = new Set<number>();
  const plainOf = (all: Lines) => all.map(line => (typeof line === 'number' ? lines[line] : line)).join('\n');
  let last: Written | null = null;

  for (let attempt = 0; attempt < 12; attempt++) {
    const isWide = attempt > 0;
    const lead: Piece[] = [];
    if (fm !== undefined) {
      const { first, last: end } = units[0] ?? { first: 0, last: 0 };
      if (hasFront && fm === file.frontMatter) lead.push({ from: 0, to: 0, lines: range(first, end + 1), isKept: true });
      else if (front) lead.push({ ...(hasFront ? { from: 0, to: 0 } : {}), lines: front });
      else lead.push(hasFront && fm !== '' && end > first + 1 ? { from: 0, to: 0, lines: [first, ...overLines(fm.split('\n'), lines, first + 1, end - 1), end] } : { ...(hasFront ? { from: 0, to: 0 } : {}), lines: frontLines(fm) });
    }
    // A title, which Markdown cannot hold, is written as a leading heading and read back as one.
    const title = titleLine(d.title, rewrite.state);
    if (title.length > 0) lead.push({ lines: title });
    const pieces = [...lead, ...piecesOver(d.blocks, units, lines, at => homeOf.get(d.blocks[at]?.id), TOP, { ...rewrite, isWide }, { banned, isTop: options.isSayable, isFirst: lead.length === 0 })];
    if (pieces.length === 0) return { text: hasContent(file.lines.join('')) ? '' : source.text, misread: [] };

    const written = joined(pieces, units, isWide);
    const lastPiece = pieces[pieces.length - 1];
    const isToEnd = lastPiece.to === file.units.length - 1;
    const tail = isToEnd ? range(placeOf(units[file.units.length - 1]).last + 1, file.raw.length) : [];
    const all = [...written, ...tail];
    // Only the file's own last line may go without a line end, and only while it is the last.
    const endOf = (at: number) => raw[at].slice(lines[at].length);
    const isOpenEnded = isToEnd && file.raw.length > 0 && endOf(file.raw.length - 1) === '';
    const out = file.bom + all.map((line, i) => {
      if (i === all.length - 1 && isOpenEnded) return typeof line === 'number' ? lines[line] : line;
      return typeof line === 'number' ? lines[line] + (endOf(line) || eol) : line + eol;
    }).join('');

    // Check the file reads as intended; where a part now reads as one with its neighbor, write that one afresh.
    const expected = pieces.map(piece => piece.reads ?? (lead.includes(piece) && !(title.length && piece === lead[lead.length - 1]) ? [] : parseMarkdown(plainOf(piece.lines), 'markdown', { whole: false }).blocks));
    const got = readOver(out, file);
    if (saysDocument(got, expected.flat(), fm)) {
      const kept = new Set(pieces.flatMap(({ isKept, from }) => (isKept && from !== undefined ? [from] : [])));
      return { text: out, misread: [], unseen: unseenLost(d, file.units.filter((_, n) => !kept.has(n)), file, out), ...(title.length === 0 ? { read: got } : {}) };
    }
    const keys = (blocks: readonly JinshuBlock[]) => blocks.flatMap(block => spokenKey(block) ?? []);
    const [reads, wanted] = [keys(blocksIn(got)), expected.map(keys)];
    let at = 0;
    const off = wanted.findIndex(blocks => !blocks.every(key => key === reads[at++]));
    last = { text: out, misread: (expected[off] ?? expected[expected.length - 1] ?? []).map(({ id }) => id) };
    if (!isWide) continue;
    // One with new or fewer lines rather than one that stands as it was.
    const old = new Set(lines);
    const isOld = ({ from, lines: own }: Piece) => own.every(line => typeof line === 'number' || old.has(line)) && (from === undefined || own.length > units[from].last - units[from].first);
    const near = (order: readonly number[]) => order.flatMap(i => pieces[off + i] ?? []);
    const culprit = [...near([0, 1, -1]).filter(piece => !isOld(piece)), ...near([1, 0, -1]).filter(isOld)].map(({ from }) => from).find(from => from !== undefined && (units[from]?.blocks.length ?? 0) > 0 && !banned.has(from));
    if (off < 0 || culprit === undefined) return last;
    banned.add(culprit);
  }
  return last;
}

/** `text` with the lines back that no edit took out; where they cannot be, a problem says which would go. */
function withLinesKept(text: string, d: JinshuDocument, file: ReadFile, was: string): { readonly text: string; readonly problems: Problem[] } {
  // A lone return ends a line here and not there.
  const parts = /\r(?!\n)/.test(was) ? undefined : file.units.map(({ first, last, blocks }) => ({ first, last, count: blocks.length }));
  const before = { text: was, blocks: file.units.flatMap(unit => unit.blocks), frontMatter: file.frontMatter, parts };
  const now = { blocks: d.blocks, frontMatter: frontMatterOf(d) };
  const { lost, rewritten } = fileLosses(before, { ...now, text });
  const problems: Problem[] = [];
  const say = (severity: Problem['severity'], rule: FormatRule, message: string, lines: readonly string[]) =>
    problems.push({ code: 'FORMAT', severity, message: `${message}: ${lines.map(line => JSON.stringify(line.trim())).join(', ')}.`, subject: { rule, lines: lines.map(line => line.trim()) } });
  if (rewritten.length > 0) say('warning', 'lines-rewritten', 'Lines of the file that no edit touched are written differently', rewritten);
  if (lost.length === 0) return { text, problems };
  const asRead = readOver(text, file);
  const end = file.eol.slice(0, -1);
  // As they were, without the list or quote that held them, or at the end.
  for (const [lineOf, isAtEnd] of [[(line: string) => line, false], [bodyOf, false], [bodyOf, true]] as const) {
    const lines = text.split('\n');
    const last = lines.length - 2;
    for (let i = lost.length - 1; i >= 0; ) {
      const after = isAtEnd ? last : lost[i].after;
      const back: string[] = [];
      while (i >= 0 && (isAtEnd || lost[i].after === after)) back.unshift(lineOf(lost[i--].line) + end);
      lines.splice(after + 1, 0, ...(after >= 0 && hasContent(lines[after]) ? [end] : []), ...back, ...(hasContent(lines[after + 1] ?? '') ? [end] : []));
    }
    const kept = lines.join('\n');
    if (saysDocument(readOver(kept, file), blocksIn(asRead), asRead.frontMatter) && fileLosses(before, { ...now, text: kept }).lost.length === 0) return { text: kept, problems };
  }
  say('error', 'lines-lost', 'Lines of the file that no edit touched would be lost', lost.map(({ line }) => line));
  return { text, problems };
}

/** Whether a field Markdown has no place for stands as text beside its block, with all it says. */
const isWrittenBeside = (subject: Problem['subject']): boolean => {
  if (!subject || !('field' in subject) || subject.block === undefined) return false;
  const spec = blockFields(subject.block)?.find(({ name }) => name === subject.field);
  return spec?.type === 'inlines' || spec?.holds === 'words';
};

/**
 * Writes a document as Markdown. `problems` are `FORMAT` errors, one per thing a Markdown file cannot
 * hold; each is written as the nearest Markdown (a details as its bold summary and body, a video as a
 * link with its transcript or description below, underline dropped…), so an export can list what was lost. With the `original` that
 * `markdownToDocument` gave, every part that did not change keeps its original bytes.
 */
export function documentToMarkdown(doc: JinshuDocument, options?: { readonly original?: MarkdownOriginal }): { text: string; problems: Problem[] } {
  const { text, problems } = writeMarkdown(doc, options);
  return { text, problems: problems.filter(({ subject }) => !isWrittenBeside(subject)) };
}

/** {@link documentToMarkdown}, with the original to write over next, where the check of what was written has read it. `since` tells changes apart that the text alone does not, as when one of two equal links went. */
export function writeMarkdown(doc: JinshuDocument, options?: { readonly original?: MarkdownOriginal; readonly since?: SinceFile; readonly registry?: JinshuRegistry }): { readonly text: string; readonly problems: Problem[]; readonly original?: MarkdownOriginal } {
  const problems = checkMarkdownProfile(doc);
  const own = normalizeDocument(doc, { registry: options?.registry });
  // In a file a link to a block has the name its reader gives that block.
  const d = { ...own, blocks: withFileNames(own.blocks) };
  const isSayable = !problems.some(problem => problem.severity === 'error');
  const state: WriteState = { exact: true, inexact: new Set() };
  let written: ReturnType<typeof writeWithSource> = null;
  if (options?.original) {
    try {
      written = writeWithSource(d, options.original, { isSayable, state, since: options.since });
    } catch {
      // Written from the document alone.
    }
  }
  if (!written || written.misread.length > 0) {
    const text = canonicalText(d, state);
    const read = isSayable ? parseMarkdown(text, 'markdown', { whole: true }) : undefined;
    const isRead = !read || meaning(read.frontMatter, read.blocks) === meaning(frontMatterOf(d), [...(titleLine(d.title, state).length > 0 ? [headingOf(d.title!)] : []), ...d.blocks]);
    if (isRead) written = { text, misread: [] };
    else {
      written ??= { text, misread: [] };
      const [id] = written.misread;
      const lines = plainText(d.blocks.filter(block => written!.misread.includes(block.id)).flatMap(block => ('runs' in block && block.runs ? block.runs : []))).split('\n').filter(hasContent);
      if (lines.length === 0) lines.push('…');
      problems.push({ code: 'FORMAT', severity: 'error', ...(id !== undefined ? { id } : {}), message: 'It would read otherwise from the file than it does here.', subject: { rule: 'reads-otherwise', lines } });
    }
  }
  if (written.unseen?.length) problems.push({ code: 'FORMAT', severity: 'warning', message: `Not shown in the document, and gone from the file with this change: ${written.unseen.map(each => JSON.stringify(each)).join(', ')}.`, subject: { rule: 'unseen-lost', lines: written.unseen } });
  let { text } = written;
  if (options?.original) {
    if (text !== options.original.text) {
      const checked = withLinesKept(text, d, fileOf(options.original), options.original.text);
      text = checked.text;
      problems.push(...checked.problems);
    }
  }
  for (const id of state.inexact) {
    if (problems.some(p => p.id === id)) continue;
    problems.push({ code: 'FORMAT', severity: 'error', ...(id !== 'title' ? { id } : {}), message: 'Its inline formatting could not be written exactly in Markdown.', subject: { rule: 'inline-inexact' } });
  }
  const original = written.source ?? (written.read && text === written.text ? sourceWritten(text, written.read, d.blocks) : undefined);
  return { text, problems, ...(original ? { original } : {}) };
}
