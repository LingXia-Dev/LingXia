/**
 * Whether what was made of pasted HTML says what the plain text of the same copy says, letter by letter and in its
 * order. Only spaces may differ, and what `Said` marks: what the text draws around an item, or leaves out.
 */
import { isRecord } from './fields.ts';
import { plainly, UNKNOWN } from './pastedWords.ts';
import { visitBlocks } from './visit.ts';
import type { Inline, JinshuBlock } from './types.ts';

/** A place where the text may say something else than the letters that follow. */
type Mark =
  /** The letters up to `to` may be missing from the text; `part` is noted where they are in it. */
  | { readonly kind: 'maybe'; to: number; readonly part?: unknown }
  /**
   * A line starts, which the text may draw a bullet before, or where `isNumbered` a number: beside a list some apps
   * number what is no item too. `isTicked`: whether the item is, null where it has no box; unknown when absent.
   */
  | { readonly kind: 'line'; readonly isItem: boolean; readonly isNumbered: boolean; readonly isTicked?: boolean | null }
  | { readonly kind: 'cell'; readonly column: number; readonly width: number }
  /** The text may say `letters` here besides: the head of a table again, the numbers of lines. */
  | { readonly kind: 'also'; readonly letters: string }
  /** A link up to `to`, which the text may say by its address. */
  | { readonly kind: 'link'; readonly address: string; to: number }
  | { readonly kind: 'linked'; readonly address: string }
  /** A formula, drawn with some of these letters in any order, most likely in one of these `ways`. */
  | { readonly kind: 'drawn'; readonly letters: string; readonly ways: readonly string[] };

/** As it is read, whatever quotes, capitals and spaces it is drawn with. */
const lettersOf = (text: string): string => plainly(text).replace(/[‘’‚‛′`´]/g, "'").replace(/[“”„‟″«»]/g, '"').replace(/\ufffc/g, '');

/** What is said, a letter a step (with a space before it where one was), and the marks between. */
export class Said {
  readonly steps: (string | Mark)[] = [];
  private hasGap = true;

  add(text: string): void {
    const letters = lettersOf(text);
    let end = 0;
    for (const { 0: word, index } of letters.matchAll(/\S+/gu)) {
      if (index > end) this.hasGap = true;
      for (const letter of word) {
        this.steps.push(this.hasGap ? ` ${letter}` : letter);
        this.hasGap = false;
      }
      end = index + word.length;
    }
    if (letters.length > end) this.hasGap = true;
  }

  gap(): void {
    this.hasGap = true;
  }

  mark(mark: Mark): void {
    this.steps.push(mark);
  }

  /** What `say` adds, which the text may leave out. */
  maybe(say: () => void, part?: unknown): void {
    const mark: Mark = { kind: 'maybe', to: 0, part };
    this.steps.push(mark);
    say();
    mark.to = this.steps.length;
  }

  link(address: string, say: () => void): void {
    const letters = lettersOf(address);
    const mark: Mark = { kind: 'link', address: letters, to: 0 };
    this.steps.push(mark);
    say();
    this.steps.push({ kind: 'linked', address: letters });
    mark.to = this.steps.length;
  }

  /** The formula `tex`, which a page draws in one of `ways`. */
  drawn(tex: string, ways: readonly string[]): void {
    const all = [...new Set([tex, ...ways].map(way => lettersOf(way).replace(/\s/g, '')))];
    this.steps.push({ kind: 'drawn', letters: `$$$$${all.join('')}`, ways: all });
  }

  /** Its letters alone, without what may be missing. */
  get text(): string {
    return this.steps.map(step => (typeof step === 'string' ? step : '')).join('');
  }
}

/** What reading a page left out or wrote in another way. */
export interface Unsaid {
  /** The numbers of the lines of a code. */
  readonly numbers: Map<string, string>;
  /** How the page draws a formula, by its LaTeX without spaces. */
  readonly formulas: Map<string, readonly string[]>;
  /** What a word processor draws before an item. */
  readonly markers: string[];
  /** What goes in that the text of a copy need not have: the names of pictures, the quotes of a quotation. */
  readonly names: string[];
}

export const newUnsaid = (): Unsaid => ({ numbers: new Map(), formulas: new Map(), markers: [], names: [] });

/** What `blocks` say. */
export function saidBy(blocks: readonly JinshuBlock[], { numbers, formulas, names }: Unsaid = newUnsaid()): Said {
  const lists = new Set<unknown>();
  visitBlocks(blocks, { block: ({ type, style }) => void (type === 'list' && lists.add(style)) });
  const said = new Said();
  const nameRe = names.length > 0 ? new RegExp(`(${[...new Set(names)].sort((a, b) => b.length - a.length).map(name => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`) : undefined;
  const words = (text: string) => {
    if (!nameRe) return said.add(text);
    text.split(nameRe).forEach((part, i) => (i % 2 === 1 ? said.maybe(() => said.add(part)) : said.add(part)));
  };
  const formula = (tex: string) => said.drawn(tex, formulas.get(tex.replace(/\s/g, '')) ?? []);
  const start = (isItem = false, isTicked: boolean | null = null) => {
    said.gap();
    if (lists.size > 0) said.mark({ kind: 'line', isItem, isNumbered: lists.has('ordered'), isTicked });
  };
  const line = (runs: readonly Inline[]) => {
    for (const run of runs) {
      if ('math' in run) formula(run.math);
      else if (!('text' in run)) start();
      else if (run.link) said.link(run.link, () => words(run.text));
      else words(run.text);
    }
  };
  const all = (inner: readonly JinshuBlock[]) => {
    for (const block of inner) {
      start();
      switch (block.type) {
        case 'list':
          for (const item of block.items) {
            start(true, block.style === 'task' ? item.checked === true : null);
            line(item.runs);
            all(item.blocks ?? []);
          }
          break;
        case 'code': {
          const beside = numbers.get(block.code.replace(/\n+$/, ''))?.split('\n');
          if (beside) said.mark({ kind: 'also', letters: beside.join('') });
          block.code.split('\n').forEach((text, i) => {
            start();
            if (beside) said.mark({ kind: 'also', letters: beside[i] ?? '' });
            said.add(text);
          });
          break;
        }
        case 'math':
          formula(block.latex);
          break;
        case 'table': {
          const head = new Said();
          for (const { runs } of block.rows[0]?.cells ?? []) for (const run of runs) if ('text' in run) head.add(run.text);
          const repeated: Mark = { kind: 'also', letters: head.text.replace(/\s/g, '') };
          for (const { cells } of block.rows) {
            said.gap();
            if (block.headerRow) said.mark(repeated);
            cells.forEach(({ runs }, column) => {
              said.gap();
              said.mark({ kind: 'cell', column, width: cells.length });
              line(runs);
            });
          }
          break;
        }
        case 'image':
          said.maybe(() => said.add(block.alt ?? ''));
          said.gap();
          line(block.caption ?? []);
          break;
        default:
          for (const value of Object.values(block)) {
            if (!Array.isArray(value) || !value.every(isRecord)) continue;
            if (value.some(part => 'type' in part || 'blocks' in part)) all(value as unknown as JinshuBlock[]);
            else line(value as unknown as Inline[]);
          }
      }
    }
  };
  all(blocks);
  return said;
}

/** The text of a copy, without its spaces. */
export class Copy {
  letters = '';
  /** Whether a space stands before a letter. */
  private readonly gaps: boolean[] = [];
  /** Whether its line, or its cell, starts there. */
  private readonly starts: boolean[] = [];
  /** The cell of its line that a letter is in, and the number of cells in that line. */
  private readonly cells: (readonly [column: number, width: number])[] = [];

  /** What a word processor draws before an item. */
  markers: readonly string[] = [];

  constructor(text: string) {
    for (const line of text.split(/\r\n?|[\n\u2028\u2029]/)) {
      const parts = line.split('\t');
      parts.forEach((part, column) => {
        const at = [column, parts.length] as const;
        let isStart = true;
        for (const [word] of lettersOf(part).matchAll(/\S+/gu)) {
          this.letters += word;
          const first = word.codePointAt(0)! > 0xffff ? 2 : 1;
          for (let i = 0; i < word.length; i++) {
            this.gaps.push(i < first);
            this.starts.push(isStart && i < first);
            this.cells.push(at);
          }
          isStart = false;
        }
      });
    }
  }

  /** Whether `step` is the letter at `at`. Two numbers next to each other are not one. */
  has(at: number, step: string): boolean {
    const letter = step.length === 1 ? step : step.trimStart();
    if (letter.length === 1 ? this.letters[at] !== letter : !this.letters.startsWith(letter, at)) return false;
    return !(/\d/.test(letter) && /\d/.test(this.letters[at - 1] ?? '')) || this.gaps[at] === (step !== letter);
  }

  isAtCell(at: number, column: number, width: number): boolean {
    const [of, among] = this.cells[at] ?? [column, width];
    return (this.gaps[at] ?? true) && (among !== width || of === column);
  }

  /** How many letters at `at` can be what is drawn before a line. */
  drawnBefore(at: number, { isItem, isNumbered, isTicked }: { readonly isItem: boolean; readonly isNumbered: boolean; readonly isTicked?: boolean | null }): readonly number[] {
    if (!this.starts[at]) return [];
    const rest = this.letters.slice(at, at + 16);
    const box = isItem && isTicked !== null ? /^[-*+•]?(?:\[x?\]|[☐☑☒✅✓✔])/.exec(rest)?.[0] : undefined;
    const drawn = [
      box !== undefined && (isTicked === undefined || isTicked !== /\[\]|☐/.test(box)) ? box : undefined,
      isItem ? (this.markers.find(marker => rest.startsWith(marker)) ?? /^[-*+o]/.exec(rest)?.[0]) : undefined,
      isNumbered ? /^\(?(?:\d{1,9}|[a-z]|[ivxlcdm]{1,8})[.)]/.exec(rest)?.[0] : undefined,
      /^[•◦▪▫‣⁃·∙●○■□§➢]/.exec(rest)?.[0],
    ];
    return drawn.flatMap(mark => (mark !== undefined && (this.gaps[at + mark.length] ?? true) ? [mark.length] : []));
  }
}

const ANY_ITEM = { isItem: true, isNumbered: true };

/** As many letters as an item is known by. */
const KNOWN_BY = 12;

/** The most steps taken for each letter and mark to find what of a page a text says. */
const MOST_STEPS = 8;

interface Way {
  readonly at: number;
  readonly step: number;
  readonly taken?: { readonly part: unknown; readonly before: Way['taken'] };
}

interface Rules {
  /** What a word processor draws before an item. */
  readonly markers?: readonly string[];
  /** What the items in cells say, which hold no list. */
  readonly items?: readonly string[];
  /** Whether `said` may say more than the text. */
  readonly allowsMore?: boolean;
}

/** The parts of `said` noted by `maybe` that `text` says; undefined where it says something else, or less. */
export function partsIn(text: string | Copy, said: Said, { markers = [], items = [], allowsMore = false }: Rules = {}): readonly unknown[] | undefined {
  const copy = typeof text === 'string' ? new Copy(text) : text;
  copy.markers = markers.map(marker => lettersOf(marker).replace(/\s/g, '')).filter(marker => marker !== '');
  const { steps } = said;
  const starts = new Set(items.map(item => lettersOf(item.slice(0, 80)).replace(/\s/g, '').slice(0, KNOWN_BY)));
  const isItem = (at: number) => Array.from({ length: KNOWN_BY }, (_, i) => copy.letters.slice(at, at + i + 1)).some(start => starts.has(start));
  const seen = new Set<number>();
  const ways: Way[] = [{ at: 0, step: 0 }];
  for (let left = 10_000 + MOST_STEPS * (steps.length + copy.letters.length); ways.length > 0 && left > 0; ) {
    let { at, step, taken } = ways.pop()!;
    const orElse = (to: number, next: number) => ways.push({ at: to, step: next, taken });
    walk: for (; left > 0; step++, left--) {
      const next = steps[step];
      if (next === undefined) {
        if (at < copy.letters.length) {
          for (const length of copy.drawnBefore(at, ANY_ITEM)) orElse(at + length, step);
          break;
        }
        const parts: unknown[] = [];
        for (; taken; taken = taken.before) parts.push(taken.part);
        return parts;
      }
      if (typeof next === 'string') {
        if (copy.letters[at] === UNKNOWN) {
          for (let length = 3; length > 0; length--) if (steps.slice(step, step + length).every(letter => typeof letter === 'string')) orElse(at + 1, step + length);
          break;
        }
        if (!copy.has(at, next)) {
          const length = copy.drawnBefore(at, ANY_ITEM).find(drawn => isItem(at + drawn) && copy.has(at + drawn, ` ${next.trimStart()}`));
          if (length !== undefined) at += length;
          else if (allowsMore) continue;
          else break;
        }
        at += next.length === 1 ? 1 : next.trimStart().length;
        continue;
      }
      const key = at * (steps.length + 1) + step;
      if (seen.has(key)) break;
      seen.add(key);
      switch (next.kind) {
        case 'maybe':
          orElse(at, next.to);
          if (next.part !== undefined) taken = { part: next.part, before: taken };
          break;
        case 'line':
          // Several, where the items before are empty.
          for (const length of copy.drawnBefore(at, next)) orElse(at + length, step);
          break;
        case 'cell':
          if (typeof steps[step + 1] === 'string' && !copy.isAtCell(at, next.column, next.width)) break walk;
          break;
        case 'also':
          if (next.letters !== '' && copy.letters.startsWith(next.letters, at)) orElse(at + next.letters.length, step + 1);
          break;
        case 'link':
          if (next.address !== '' && copy.letters.startsWith(next.address, at)) orElse(at + next.address.length, next.to);
          break;
        case 'linked': {
          const open = /^[(<[]?/.exec(copy.letters.slice(at, at + 1))![0].length;
          if (next.address !== '' && copy.letters.startsWith(next.address, at + open)) orElse(at + open + next.address.length + (open > 0 ? 1 : 0), step + 1);
          break;
        }
        case 'drawn': {
          const spare = new Map<string, number>();
          for (const letter of next.letters) spare.set(letter, (spare.get(letter) ?? 0) + 1);
          let most = 0;
          for (let letter = copy.letters[at]; (spare.get(letter) ?? 0) > 0; letter = copy.letters[at + ++most]) spare.set(letter, spare.get(letter)! - 1);
          const likely = next.ways.filter(way => way !== '' && copy.letters.startsWith(way, at)).map(way => way.length).sort((a, b) => a - b);
          // The last is tried first.
          for (let length = 0; length <= most; length++) if (!likely.includes(length)) orElse(at + length, step + 1);
          for (const length of likely) orElse(at + length, step + 1);
          break walk;
        }
      }
    }
  }
  return undefined;
}
