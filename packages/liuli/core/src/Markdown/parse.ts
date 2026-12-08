import { scanBareLink } from '../internal/autolink';

/** One run of a paragraph: text with its marks, and the link it belongs to. */
export interface MarkdownRun {
  text: string;
  isStrong?: boolean;
  isEmphasis?: boolean;
  isStruck?: boolean;
  isCode?: boolean;
  href?: string;
  /** A footnote reference: the note's number, in the order notes are first referenced. */
  note?: number;
}

export type MarkdownAlign = 'start' | 'center' | 'end';

export type MarkdownBlock =
  | { type: 'heading'; level: number; runs: MarkdownRun[] }
  | { type: 'paragraph'; runs: MarkdownRun[] }
  /** A paragraph that is one image and nothing else. */
  | { type: 'image'; src: string; alt: string }
  | { type: 'list'; isOrdered: boolean; start: number; items: { isDone?: boolean; blocks: MarkdownBlock[] }[] }
  | { type: 'quote'; blocks: MarkdownBlock[] }
  | { type: 'code'; language: string; text: string }
  | { type: 'rule' }
  | { type: 'table'; align: MarkdownAlign[]; header: MarkdownRun[][]; rows: MarkdownRun[][][] };

type Marks = Omit<MarkdownRun, 'text'>;

const escapable = /\\([\\`*_{}[\]()#+\-.!~|>])/y;
// A destination may hold balanced parentheses one level deep, as `wiki/A_(b)`.
const link = /\[((?:[^[\]\\]|\\.)*)\]\(\s*<?((?:[^()\s>]|\([^()\s>]*\))+)>?(?:\s+"[^"]*")?\s*\)/y;
const image = /!\[((?:[^[\]\\]|\\.)*)\]\(\s*<?((?:[^()\s>]|\([^()\s>]*\))+)>?(?:\s+"[^"]*")?\s*\)/y;
const autolink = /<((?:https?:\/\/|mailto:)[^>\s]+)>/y;
const reference = /\[\^([^\]\s]+)\]/y;
const brokenLine = /(?: {2,}|\\)\n/y;
const definition = /^ {0,3}\[\^([^\]\s]+)\]:\s?(.*)$/;

/** Footnotes as numbered in a document: by first reference. Shared by its blocks while it is parsed. */
interface Notes { order: string[]; known: Set<string> }
const space = /\s/u;
const punctuation = /[\p{P}\p{S}]/u;
const cjk = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;
const letter = /[\p{L}\p{N}]/u;
// What may open a run's text after a CJK letter, and what may end it before a letter: opening marks never end one.
const leading = /[\p{Ps}\p{Pi}\p{S}]/u;
const trailing = /[\p{Pe}\p{Pf}\p{Po}]/u;
// Characters that may start something other than plain text.
const special = /[\\`[!<*_~\n ]/;
// A bare address starts at one of these, and never right after a letter, digit or `.+-`.
const wordStart = /[A-Za-z0-9._+-]/;
const midWord = /[A-Za-z0-9.+-]/;
const wordRest = /[A-Za-z0-9.+-]+/y;

const matchAt = (re: RegExp, source: string, pos: number) => { re.lastIndex = pos; return re.exec(source); };
// Not `/ +$/`: that tries every position of a long paragraph at each line end.
const trimSpaces = (text: string) => { let end = text.length; while (text[end - 1] === ' ') end -= 1; return text.slice(0, end); };

/** A run of `*`, `_` or `~~` that may open or close marks, as CommonMark's delimiter runs. */
interface Delimiter { index: number; char: string; length: number; rest: number; canOpen: boolean; canClose: boolean; opens: number[]; closes: number[]; prev?: Delimiter; next?: Delimiter }
type Mark = 0 | 1 | 2; // emphasis, strong, struck
type Piece = string | MarkdownRun[] | Delimiter;

function delimiter(source: string, pos: number, length: number, index: number): Delimiter {
  const char = source[pos];
  const before = source[pos - 1] ?? ' ';
  const after = source[pos + length] ?? ' ';
  // Past CommonMark: CJK runs without spaces (`他说**“你好”**。`) and `**Note:**text` let punctuation sit inside the run.
  const left = !space.test(after) && (!punctuation.test(after) || space.test(before) || punctuation.test(before) || (cjk.test(before) && leading.test(after)));
  const right = !space.test(before) && (!punctuation.test(before) || space.test(after) || punctuation.test(after) || (trailing.test(before) && letter.test(after)));
  // An underscore inside a word is part of the word.
  const canOpen = char === '_' ? left && (!right || punctuation.test(before)) : left;
  const canClose = char === '_' ? right && (!left || punctuation.test(after)) : right;
  return { index, char, length, rest: length, canOpen, canClose, opens: [], closes: [] };
}

/** Pairs openers with closers in one pass, as CommonMark's "process emphasis", so a run that never closes costs nothing. */
function pairDelimiters(first: Delimiter | undefined) {
  // Per kind of closer, the index at or below which no opener can match it.
  const bottom = new Map<string, number>();
  const unlink = (each: Delimiter) => {
    if (each.prev) each.prev.next = each.next;
    if (each.next) each.next.prev = each.prev;
    if (first === each) first = each.next;
  };
  for (let closer = first; closer;) {
    if (!closer.canClose) { closer = closer.next; continue; }
    const key = `${closer.char}${closer.canOpen ? 1 : 0}${closer.length % 3}`;
    const floor = bottom.get(key) ?? -1;
    let opener = closer.prev;
    for (; opener && opener.index > floor; opener = opener.prev) {
      if (opener.char !== closer.char || !opener.canOpen) continue;
      if (closer.char === '~') break;
      // CommonMark's rule of three: `*a**b*` is not `a` emphasised then `b`.
      const odd = (opener.canClose || closer.canOpen) && (opener.length + closer.length) % 3 === 0 && (opener.length % 3 !== 0 || closer.length % 3 !== 0);
      if (!odd) break;
    }
    if (!opener || opener.index <= floor) {
      bottom.set(key, closer.prev?.index ?? -1);
      const next = closer.next;
      if (!closer.canOpen) unlink(closer);
      closer = next;
      continue;
    }
    const used = closer.char === '~' ? 2 : opener.rest >= 2 && closer.rest >= 2 ? 2 : 1;
    const mark: Mark = closer.char === '~' ? 2 : used === 2 ? 1 : 0;
    opener.rest -= used;
    closer.rest -= used;
    opener.opens.push(mark);
    closer.closes.push(mark);
    for (let between = opener.next; between && between !== closer; between = between.next) unlink(between);
    if (opener.rest === 0) unlink(opener);
    if (closer.rest === 0) { const next = closer.next; unlink(closer); closer = next; }
  }
}

/** A paragraph's source as runs. A line end is a space; two spaces or a backslash before it is a line break. */
export function parseInline(source: string, marks: Marks = {}, notes?: Notes): MarkdownRun[] {
  const pieces: Piece[] = [];
  let plain = '';
  let last: Delimiter | undefined;
  let first: Delimiter | undefined;
  let count = 0;
  const flush = () => { if (plain) pieces.push(plain); plain = ''; };
  const push = (...runs: MarkdownRun[]) => { flush(); pieces.push(runs); };
  // A code span with no closing fence after one position has none after any later one either.
  const unclosed = new Map<number, number>();
  for (let pos = 0; pos < source.length;) {
    const char = source[pos];
    if (!special.test(char)) {
      // A bare address links itself, but not inside a link's own text.
      const bare = wordStart.test(char) && !midWord.test(source[pos - 1] ?? '') && marks.href === undefined ? scanBareLink(source, pos) : null;
      if (bare) { push({ text: bare.text, ...marks, href: bare.href }); pos += bare.text.length; continue; }
      const word = midWord.test(char) ? matchAt(wordRest, source, pos) : null;
      plain += word ? word[0] : char;
      pos += word ? word[0].length : 1;
      continue;
    }
    const escaped = char === '\\' && matchAt(escapable, source, pos);
    if (escaped) { plain += escaped[1]; pos += 2; continue; }
    if (char === '`') {
      let ticks = 1;
      while (source[pos + ticks] === '`') ticks += 1;
      const from = pos + ticks;
      const end = from < (unclosed.get(ticks) ?? Infinity) ? source.indexOf('`'.repeat(ticks), from) : -1;
      if (end > 0) {
        push({ text: source.slice(pos + ticks, end).replace(/\n/g, ' ').replace(/^ (.*) $/, '$1'), ...marks, isCode: true });
        pos = end + ticks;
        continue;
      }
      unclosed.set(ticks, Math.min(unclosed.get(ticks) ?? Infinity, from));
      plain += '`'.repeat(ticks);
      pos += ticks;
      continue;
    }
    const cited = char === '[' && notes ? matchAt(reference, source, pos) : null;
    if (cited && notes!.known.has(cited[1])) {
      if (!notes!.order.includes(cited[1])) notes!.order.push(cited[1]);
      const number = notes!.order.indexOf(cited[1]) + 1;
      push({ text: String(number), ...marks, note: number });
      pos += cited[0].length;
      continue;
    }
    const pictured = char === '!' && matchAt(image, source, pos);
    if (pictured) { plain += pictured[1]; pos += pictured[0].length; continue; }
    const linked = char === '[' && matchAt(link, source, pos);
    if (linked) { push(...parseInline(linked[1], { ...marks, href: linked[2] }, notes)); pos += linked[0].length; continue; }
    const auto = char === '<' && matchAt(autolink, source, pos);
    if (auto) { push({ text: auto[1].replace(/^mailto:/, ''), ...marks, href: auto[1] }); pos += auto[0].length; continue; }
    if (char === '*' || char === '_' || char === '~') {
      let length = 1;
      while (source[pos + length] === char) length += 1;
      if (char !== '~' || length === 2) {
        flush();
        const run = delimiter(source, pos, length, count++);
        if (run.canOpen || run.canClose) {
          if (last) { last.next = run; run.prev = last; } else first = run;
          last = run;
        }
        pieces.push(run);
      } else plain += source.slice(pos, pos + length);
      pos += length;
      continue;
    }
    const broken = (char === ' ' || char === '\\') && matchAt(brokenLine, source, pos);
    if (broken) { plain = trimSpaces(plain) + '\n'; pos += broken[0].length; continue; }
    if (char === '\n') { plain = trimSpaces(plain) + ' '; pos += 1; continue; }
    plain += char;
    pos += 1;
  }
  flush();
  pairDelimiters(first);

  // Walk the pieces with the marks each delimiter opens and closes; plain text under the same marks is one run.
  const runs: MarkdownRun[] = [];
  const depth = [0, 0, 0];
  let text = '';
  let shown = '';
  let textMarks: Marks = {};
  const state = () => `${depth[0] > 0 ? 1 : 0}${depth[1] > 0 ? 1 : 0}${depth[2] > 0 ? 1 : 0}`;
  const flags = (): Marks => ({
    ...(depth[1] > 0 ? { isStrong: true } : {}),
    ...(depth[0] > 0 ? { isEmphasis: true } : {}),
    ...(depth[2] > 0 ? { isStruck: true } : {}),
  });
  const emit = () => { if (text) runs.push({ text, ...textMarks }); text = ''; };
  const add = (more: string) => {
    if (!more) return;
    if (state() !== shown || !text) { emit(); shown = state(); textMarks = { ...marks, ...flags() }; }
    text += more;
  };
  for (const piece of pieces) {
    if (typeof piece === 'string') { add(piece); continue; }
    if (Array.isArray(piece)) {
      emit();
      for (const run of piece) runs.push({ ...run, ...flags() });
      continue;
    }
    for (const mark of piece.closes) depth[mark] -= 1;
    add(piece.char.repeat(piece.rest));
    for (const mark of piece.opens) depth[mark] += 1;
  }
  emit();
  return runs;
}

const heading = /^ {0,3}(#{1,6})\s+(.*?)(?:\s+#+)?\s*$/;
const rule = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
const fenced = /^ {0,3}(`{3,}|~{3,})\s*([^\s`]*)/;
const marker = /^(\s*)([-*+]|\d{1,9}[.)])(\s+)(.*)$/;
// Only a bullet or a list starting at 1, with text, may interrupt a paragraph: `1984. It was` is not a list.
const interrupts = /^\s*(?:[-*+]|1[.)])\s+\S/;
// Any number starts a list after a sentence when the next line is an item too: `Total\n2. two\n3. three`.
const orderedItem = /^\s*\d{1,9}[.)]\s+\S/;
// Quotes and lists nest at most this deep; deeper text is read as paragraphs, so a hostile source cannot exhaust the stack.
const maxDepth = 16;
const divider = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

const cells = (line: string) => line.trim().replace(/^\|/, '').replace(/\|$/, '').split(/(?<!\\)\|/).map(cell => cell.trim().replace(/\\\|/g, '|'));

/** A document's footnotes, numbered by first reference; a note never referenced is left out. */
export interface MarkdownNote { id: string; number: number; runs: MarkdownRun[] }

/**
 * Markdown as blocks: headings, paragraphs, lists with tasks, quotes, code, rules and tables, and the footnotes
 * they cite. Anything else is text.
 */
export function parseMarkdown(source: string): { blocks: MarkdownBlock[]; notes: MarkdownNote[] } {
  const lines = source.replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n');
  // A definition is its line and the indented lines under it; it leaves the text it was written in.
  const defined = new Map<string, string>();
  const kept: string[] = [];
  for (let at = 0; at < lines.length; at += 1) {
    const note = definition.exec(lines[at]);
    if (!note) { kept.push(lines[at]); continue; }
    const body = [note[2]];
    while (/^ {2,}\S/.test(lines[at + 1] ?? '')) body.push(lines[(at += 1)].trim());
    if (!defined.has(note[1])) defined.set(note[1], body.join(' '));
  }
  const notes: Notes = { order: [], known: new Set(defined.keys()) };
  const blocks = blocksOf(kept, notes);
  // A note's own text may cite a later one, which is then numbered after it.
  const out: MarkdownNote[] = [];
  for (let index = 0; index < notes.order.length; index += 1) {
    const id = notes.order[index];
    out.push({ id, number: index + 1, runs: parseInline(defined.get(id)!, {}, notes) });
  }
  return { blocks, notes: out };
}

function blocksOf(lines: readonly string[], notes: Notes, depth = 0): MarkdownBlock[] {
  const blocks: MarkdownBlock[] = [];
  if (depth > maxDepth) {
    for (let at = 0; at < lines.length; at += 1) {
      const body: string[] = [];
      for (; at < lines.length && lines[at].trim() !== ''; at += 1) body.push(lines[at].trim());
      if (body.length > 0) blocks.push({ type: 'paragraph', runs: parseInline(body.join('\n'), {}, notes) });
    }
    return blocks;
  }
  for (let at = 0; at < lines.length;) {
    const line = lines[at];
    if (line.trim() === '') { at += 1; continue; }
    const fence = fenced.exec(line);
    if (fence) {
      const body: string[] = [];
      for (at += 1; at < lines.length && !new RegExp(`^ {0,3}${fence[1][0]}{${fence[1].length},}\\s*$`).test(lines[at]); at += 1) body.push(lines[at]);
      blocks.push({ type: 'code', language: fence[2], text: body.join('\n') });
      at += 1;
      continue;
    }
    const title = heading.exec(line);
    if (title) { blocks.push({ type: 'heading', level: title[1].length, runs: parseInline(title[2], {}, notes) }); at += 1; continue; }
    if (rule.test(line)) { blocks.push({ type: 'rule' }); at += 1; continue; }
    if (/^ {0,3}>/.test(line)) {
      const body: string[] = [];
      for (; at < lines.length && /^ {0,3}>/.test(lines[at]); at += 1) body.push(lines[at].replace(/^ {0,3}> ?/, ''));
      blocks.push({ type: 'quote', blocks: blocksOf(body, notes, depth + 1) });
      continue;
    }
    const first = marker.exec(line);
    if (first) {
      const isOrdered = /\d/.test(first[2]);
      const items: { isDone?: boolean; blocks: MarkdownBlock[] }[] = [];
      while (at < lines.length) {
        const item = marker.exec(lines[at]);
        if (!item || item[1].length > first[1].length + 1 || /\d/.test(item[2]) !== isOrdered) break;
        const indent = item[1].length + item[2].length + item[3].length;
        const body = [item[4]];
        // Lines indented under the item, and blank lines between them, belong to it.
        for (at += 1; at < lines.length; at += 1) {
          const next = lines[at];
          if (next.trim() === '') { if (/^\s+\S/.test(lines[at + 1] ?? '') && (lines[at + 1].match(/^\s*/)![0].length >= indent)) body.push(''); else break; continue; }
          if (next.match(/^\s*/)![0].length < Math.min(indent, item[1].length + 2)) break;
          body.push(next.slice(Math.min(indent, next.match(/^\s*/)![0].length)));
        }
        const task = /^\[([ xX])\]\s+/.exec(body[0]);
        if (task) body[0] = body[0].slice(task[0].length);
        items.push({ ...(task ? { isDone: task[1] !== ' ' } : {}), blocks: blocksOf(body, notes, depth + 1) });
        while (at < lines.length && lines[at].trim() === '' && marker.test(lines[at + 1] ?? '')) at += 1;
      }
      blocks.push({ type: 'list', isOrdered, start: isOrdered ? parseInt(first[2], 10) : 1, items });
      continue;
    }
    if (line.includes('|') && divider.test(lines[at + 1] ?? '') && lines[at + 1].includes('-')) {
      const align = cells(lines[at + 1]).map((cell): MarkdownAlign => (cell.endsWith(':') ? (cell.startsWith(':') ? 'center' : 'end') : 'start'));
      const header = cells(line).map(cell => parseInline(cell, {}, notes));
      const rows: MarkdownRun[][][] = [];
      for (at += 2; at < lines.length && lines[at].includes('|') && lines[at].trim() !== ''; at += 1) rows.push(cells(lines[at]).map(cell => parseInline(cell, {}, notes)));
      blocks.push({ type: 'table', align, header, rows });
      continue;
    }
    const alone = matchAt(image, line.trim(), 0);
    if (alone && alone[0].length === line.trim().length && (lines[at + 1] ?? '').trim() === '') {
      blocks.push({ type: 'image', src: alone[2], alt: alone[1].replace(/\\(.)/g, '$1') });
      at += 1;
      continue;
    }
    const body = [line];
    for (at += 1; at < lines.length && lines[at].trim() !== '' && !heading.test(lines[at]) && !fenced.test(lines[at]) && !rule.test(lines[at]) && !/^ {0,3}>/.test(lines[at]) && !interrupts.test(lines[at]) && !(orderedItem.test(lines[at]) && orderedItem.test(lines[at + 1] ?? '')); at += 1) body.push(lines[at]);
    blocks.push({ type: 'paragraph', runs: parseInline(body.map(each => each.replace(/^\s+/, '')).join('\n'), {}, notes) });
  }
  return blocks;
}

/** The runs' text alone, as assistive tech names a cell or an item. */
export const plainText = (runs: readonly MarkdownRun[]) => runs.map(run => run.text).join('');
