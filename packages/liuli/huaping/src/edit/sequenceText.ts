import { shownColor } from '../draw/color.ts';
import { attached, fixedPointAt } from '../geometry/binding.ts';
import { type Box, boundsOf, middleOf, union } from '../geometry/box.ts';
import { type TextMeter, labeled, laidOut, wrapText } from '../geometry/text.ts';
import { NOTE_PAPER, ROLE_FONTS, fontOf } from '../schema/defaults.ts';
import { withOrder } from '../schema/order.ts';
import { isDrawable, repaired } from '../schema/parse.ts';
import type { Arrowhead, Binding, DrawingElement, Point } from '../schema/types.ts';
import { type Style, newId, newLinear, newShape, newText } from './create.ts';
import { axes, diagramLines, shapeOf, sizesOf, words } from './flowText.ts';

export interface Sequence {
  readonly title: string;
  /** From left to right, those of one box beside each other. */
  readonly people: readonly Person[];
  readonly boxes: readonly { readonly text: string; readonly fill: string }[];
  readonly steps: readonly Step[];
}

export interface Person {
  readonly id: string;
  readonly text: string;
  readonly isActor: boolean;
  /** Which of `boxes` it stands in. */
  readonly box: number | null;
}

interface Message {
  readonly kind: 'message';
  readonly from: string;
  readonly to: string;
  readonly text: string;
  readonly isDashed: boolean;
  readonly start: Arrowhead | null;
  readonly end: Arrowhead | null;
}

interface Note {
  readonly kind: 'note';
  readonly side: 'left' | 'right' | 'over';
  readonly of: readonly string[];
  readonly text: string;
}

type Step =
  | Message
  | Note
  | { readonly kind: 'activate' | 'deactivate'; readonly of: string }
  /** The start of a fragment, or with a `fill` of a colored ground. */
  | { readonly kind: 'open'; readonly text: string; readonly fill?: string }
  | { readonly kind: 'part'; readonly text: string }
  | { readonly kind: 'close' };

const MOST_PEOPLE = 100;
const MOST_STEPS = 1200;
const MOST_DEEP = 20;
const MOST_LETTERS = 65536;
const GROUND = '#f1f3f5';

/** Names of colors that people put behind a part of a diagram. */
const TINTS: Readonly<Record<string, string>> = {
  aqua: '#00ffff', lime: '#00ff00', gold: '#ffd700', beige: '#f5f5dc', ivory: '#fffff0', azure: '#f0ffff', lavender: '#e6e6fa', aliceblue: '#f0f8ff',
  honeydew: '#f0fff0', mintcream: '#f5fffa', mistyrose: '#ffe4e1', seashell: '#fff5ee', linen: '#faf0e6', cornsilk: '#fff8dc', whitesmoke: '#f5f5f5',
  lightblue: '#add8e6', lightskyblue: '#87cefa', lightcyan: '#e0ffff', lightgreen: '#90ee90', palegreen: '#98fb98', lightyellow: '#ffffe0', lightgray: '#d3d3d3',
  lightgrey: '#d3d3d3', lightpink: '#ffb6c1', lightsalmon: '#ffa07a', lightcoral: '#f08080', peachpuff: '#ffdab9', papayawhip: '#ffefd5', bisque: '#ffe4c4',
  moccasin: '#ffe4b5', wheat: '#f5deb3', khaki: '#f0e68c', plum: '#dda0dd', thistle: '#d8bfd8', skyblue: '#87ceeb', silver: '#c0c0c0', teal: '#008080',
};

/** The color that words begin with, as hex, and the rest of them; null when they begin with none. */
function tintIn(text: string): { readonly fill: string; readonly rest: string } | null {
  const found = /^(?:rgba?\([^)]*\)|#[\da-f]+|[a-z]+)(?=[\s;]|$)/i.exec(text)?.[0];
  if (!found) return null;
  const name = found.toLowerCase();
  const fill = name === 'transparent' ? name : (TINTS[name] ?? shownColor(name, false, 'transparent'));
  if (fill === 'transparent' && name !== fill) return null;
  return { fill, rest: text.slice(found.length).trim() };
}

// The longer ones first. A cross or an open head may also be the end of a name, so it counts only where no other arrow is.
const ARROWS = [/<<-->>|<<->>|-->>|->>|-->|->/, /--?[x)]/] as const;
const HEADS: Readonly<Record<string, Arrowhead>> = { '>>': 'triangle', x: 'bar', ')': 'arrow' };

interface Said {
  readonly from: string;
  readonly to: string;
  readonly arrow: string;
  readonly sign: string;
  readonly words: string;
}

function messageIn(part: string): Said | null {
  const colon = part.indexOf(':');
  const head = colon < 0 ? part : part.slice(0, colon);
  const found = ARROWS[0].exec(head) ?? ARROWS[1].exec(head);
  if (!found) return null;
  const from = head.slice(0, found.index).trim();
  const [, sign, to] = /^\s*([+-]?)\s*(.*)$/s.exec(head.slice(found.index + found[0].length))!;
  if (!from || !to.trim() || /[<>,]|^\(\)|\(\)$/.test(from) || /[<>,]|^\(\)|\(\)$/.test(to.trim())) return null;
  return { from, to: to.trim(), arrow: found[0], sign, words: colon < 0 ? '' : part.slice(colon + 1) };
}

type Writable<T> = { -readonly [Key in keyof T]: T[Key] };

/** What a statement was: read, not known, or one that leaves the rest without sense. */
type Reading = 'read' | 'unknown' | 'broken';

const PARTS: Readonly<Record<string, string>> = { else: 'alt', and: 'par', option: 'critical' };

function script() {
  const people = new Map<string, Writable<Person>>();
  const boxes: { text: string; fill: string }[] = [];
  const steps: Step[] = [];
  const open: string[] = [];
  let title = '';
  let counter: { next: number; readonly by: number } | null = null;
  /** What words after a semicolon still belong to. */
  let last: { text: string } | null = null;

  const said = (raw: string): string | null => {
    const text = raw.trim().replace(/^(?:no)?wrap:\s*/i, '');
    return text ? words(text) : '';
  };
  const named = (id: string): Writable<Person> | null => {
    const known = people.get(id);
    if (known) return known;
    const text = id.length <= 512 ? words(id) : null;
    if (!text || people.size >= MOST_PEOPLE) return null;
    const person = { id, text, isActor: false, box: null };
    people.set(id, person);
    return person;
  };
  const add = (step: Step): Reading => (steps.push(step) > MOST_STEPS ? 'broken' : 'read');
  const declare = (rest: string, isActor: boolean): Reading => {
    const [, names, given = '', alias] = /^([^@]*)(?:@\{([^}]*)\}\s*)?(.*)$/s.exec(rest)!;
    const as = /\sas\s/i.exec(`${names} ${alias}`);
    const id = (as ? `${names} ${alias}`.slice(0, as.index) : names).trim();
    const raw = as ? `${names} ${alias}`.slice(as.index + 4) : (/"?alias"?\s*:\s*"([^"]*)"/.exec(given)?.[1] ?? '');
    if (!id || /[<>:,]/.test(id)) return 'unknown';
    const person = named(id);
    const text = said(raw);
    if (!person || text === null) return 'broken';
    if (text) person.text = text;
    if (isActor || /"?type"?\s*:\s*"actor"/.test(given)) person.isActor = true;
    if (open[open.length - 1] === 'box') person.box ??= boxes.length - 1;
    return 'read';
  };
  const message = (found: Said): Reading => {
    const { arrow, sign } = found;
    const [from, to, text] = [named(found.from), named(found.to), said(found.words)];
    if (!from || !to || text === null) return 'broken';
    const head = HEADS[arrow.replace(/^(?:<<)?--?/, '')] ?? null;
    const step = { kind: 'message' as const, from: from.id, to: to.id, text, isDashed: arrow.includes('--'), start: arrow.startsWith('<') ? head : null, end: head };
    if (counter) {
      step.text = text ? `${counter.next}. ${text}` : `${counter.next}`;
      counter.next += counter.by;
    }
    last = step;
    if (sign && add(step) === 'broken') return 'broken';
    return add(sign === '+' ? { kind: 'activate', of: to.id } : sign === '-' ? { kind: 'deactivate', of: from.id } : step);
  };
  const note = (rest: string): Reading => {
    const place = /^(left\s+of|right\s+of|over)\s/i.exec(rest);
    const colon = rest.indexOf(':');
    if (!place || colon < 0) return 'unknown';
    const of = rest.slice(place[0].length, colon).split(',').map(id => id.trim());
    if (of.length > MOST_PEOPLE || of.some(id => !id)) return 'unknown';
    const text = said(rest.slice(colon + 1));
    if (text === null || of.some(id => !named(id))) return 'broken';
    if (!text) return 'read';
    const step = { kind: 'note' as const, side: place[1].split(/\s/)[0].toLowerCase() as Note['side'], of, text };
    last = step;
    return add(step);
  };
  const begin = (kind: string, raw: string): Reading => {
    if (open.push(kind) > MOST_DEEP || (kind === 'box' && open.length > 1)) return 'broken';
    if (kind === 'rect') return add({ kind: 'open', text: '', fill: tintIn(raw)?.fill ?? GROUND });
    const tint = kind === 'box' ? tintIn(raw) : null;
    const text = said(tint ? tint.rest : raw);
    if (text === null) return 'broken';
    if (kind === 'box') return boxes.push({ text, fill: tint?.fill ?? GROUND }) > MOST_PEOPLE ? 'broken' : 'read';
    return add({ kind: 'open', text: text ? `${kind} [${text}]` : kind });
  };
  const statement = (part: string, isFirst: boolean): Reading => {
    const found = messageIn(part);
    if (found && people.has(found.from)) return message(found);
    const word = /^[a-z_]+(?=[\s:]|$)/i.exec(part)?.[0] ?? '';
    const kind = word.toLowerCase();
    const rest = part.slice(word.length).trim();
    switch (kind) {
      case 'participant':
      case 'actor':
        if (rest) return declare(rest, kind === 'actor');
        break;
      case 'create':
        if (/^(?:participant|actor)\s/i.test(rest)) return statement(rest, isFirst);
        break;
      case 'destroy':
        if (people.has(rest)) return 'read';
        break;
      case 'activate':
      case 'deactivate':
        if (!people.has(rest)) break;
        return add({ kind, of: rest });
      case 'note': {
        const reading = note(rest);
        if (reading === 'unknown') break;
        return reading;
      }
      case 'loop':
      case 'opt':
      case 'alt':
      case 'par':
      case 'critical':
      case 'break':
      case 'rect':
      case 'box':
        return begin(kind, rest);
      case 'par_over':
        return begin('par', rest);
      case 'else':
      case 'and':
      case 'option': {
        if (open[open.length - 1] !== PARTS[kind]) {
          if (found || !isFirst) break;
          return 'broken';
        }
        const text = said(rest);
        return text === null ? 'broken' : add({ kind: 'part', text: text ? `[${text}]` : kind });
      }
      case 'end': {
        if (rest || (!open.length && !isFirst)) break;
        const closed = open.pop();
        if (closed === undefined) return 'broken';
        return closed === 'box' ? 'read' : add({ kind: 'close' });
      }
      case 'autonumber': {
        if (rest.toLowerCase() === 'off') counter = null;
        else if (/^(?:\d{1,6}(?:\s+\d{1,6})?)?$/.test(rest)) {
          const [next = 1, by = 1] = rest.split(/\s+/).filter(Boolean).map(Number);
          counter = { next, by };
        } else break;
        return 'read';
      }
      case 'title': {
        const text = said(rest.replace(/^:/, ''));
        if (text === null) return 'broken';
        title = text;
        return 'read';
      }
      // They say nothing that is drawn.
      case 'link':
      case 'links':
      case 'properties':
      case 'details':
        if (found) break;
        return 'read';
      case 'acctitle':
      case 'accdescr':
        return 'read';
    }
    return found ? message(found) : 'unknown';
  };
  const read = (part: string, isFirst: boolean): Reading => {
    const reading = statement(part, isFirst);
    if (reading !== 'unknown' || isFirst || !last) {
      if (isFirst && reading === 'unknown') last = null;
      return reading;
    }
    const more = words(part);
    if (more === null) return 'broken';
    last.text += `; ${more}`;
    return 'read';
  };
  const finish = (): Sequence | null => {
    if (open.length || !people.size) return null;
    const all = [...people.values()];
    const inOrder = all.flatMap(person => (person.box === null ? [person] : all.find(({ box }) => box === person.box) === person ? all.filter(({ box }) => box === person.box) : []));
    const letters = [title, ...boxes.map(({ text }) => text), ...all.map(({ text }) => text), ...steps.map(step => ('text' in step ? step.text : ''))];
    return letters.reduce((sum, { length }) => sum + length, 0) <= MOST_LETTERS ? { title, people: inOrder, boxes, steps } : null;
  };
  return { read, finish };
}

/** The sequence diagram in pasted words; null for any other words, and for one with something in it that would be lost. */
export function sequenceIn(text: string): Sequence | null {
  const lines = diagramLines(text);
  if (!lines || !/^\s*sequenceDiagram\s*(?:;|$)/i.test(lines[0] ?? '')) return null;
  const { read, finish } = script();
  let isSkipping = false;
  for (const raw of lines.slice(1)) {
    // In the words after a colon it is no comment.
    const line = raw.replace(/^([^:]*?)(?:^|\s)%%[^]*$/, '$1').trim();
    if (isSkipping || /^accDescr\s*\{/i.test(line)) {
      isSkipping = !line.includes('}');
      continue;
    }
    let start = 0;
    // A semicolon ends a statement, but not one that ends a character reference.
    const ends = [...line.matchAll(/&?#(?:[a-z]+|\d+|x[\da-f]+);|&(?:amp|lt|gt|quot|apos|nbsp);|;/gi)].filter(([token]) => token === ';').map(({ index }) => index!);
    for (const end of [...ends, line.length]) {
      const part = line.slice(start, end).trim();
      const reading = part ? read(part, start === 0) : null;
      start = end + 1;
      if (reading === 'broken' || reading === 'unknown') return null;
    }
  }
  return finish();
}

const BAR = 12;
/** Wide enough to be held by an arrow, and no wider, so that a press beside the lifeline is on the paper. */
const RAIL = 6;
const HEAD_GAP = 36;
const BESIDE = 20;
const INSET = 14;
const ROW = 18;
/** What an arrow shows of itself beside its words, at each end. */
const TIP = 30;
const SHADE = '#e9ecef';

const barShift = (level: number) => Math.min(level, 4) * (BAR / 2);

interface Bar {
  readonly at: number;
  readonly level: number;
  readonly top: number;
  bottom: number;
}

interface Area extends Box {
  readonly fill?: string;
  readonly tabs: readonly { readonly text: string; readonly box: Box }[];
}

/** Places on a line that are at least so far apart, each as far to the left as that allows. */
function spread(count: number) {
  const needs = Array.from({ length: count }, (): [number, number][] => []);
  const places = Array.from({ length: count }, () => 0);
  return {
    places,
    apart(a: number, b: number, by: number) {
      if (a >= 0 && b < count && a < b) needs[b].push([a, by]);
    },
    settle() {
      for (let i = 1; i < count; i++) places[i] = needs[i].reduce((most, [from, by]) => Math.max(most, places[from] + by), places[i - 1]);
    },
  };
}

function lettering(look: Style, meter: TextMeter) {
  const { fontSize, fontFamily } = look;
  const lineHeight = fontOf(ROLE_FONTS[fontFamily]).lineHeight * fontSize;
  const measure = (line: string) => meter(line, fontSize, fontFamily);
  const sizeOf = (text: string) => {
    const lines = text.split('\n');
    return { text, width: Math.max(...lines.map(line => measure(line || ' '))), height: lines.length * lineHeight };
  };
  return { em: fontSize, sizeOf, wrapped: (text: string, width: number) => sizeOf(wrapText(text, width, measure)) };
}

type Lettering = ReturnType<typeof lettering>;

/** Where everything goes, from the middle of the first lifeline and the top of the participants. */
function planOf({ people, boxes, steps }: Sequence, look: Style, meter: TextMeter) {
  const { em, sizeOf, wrapped } = lettering(look, meter);
  const numbers = new Map(people.map(({ id }, i) => [id, i]));
  const at = (id: string) => numbers.get(id)!;
  const { places, apart, settle } = spread(people.length);
  const { node } = sizesOf(look, meter, axes('down', [0, 0]), 1);
  const heads = people.map(({ id, text, isActor }) => node({ id, text, parent: null, shape: isActor ? 'ellipse' : 'rectangle', rounded: false }));
  const deepest = people.map(() => 0);
  const now = people.map(() => 0);
  for (const step of steps) {
    if (step.kind === 'activate') deepest[at(step.of)] = Math.max(deepest[at(step.of)], ++now[at(step.of)]);
    if (step.kind === 'deactivate') now[at(step.of)] = Math.max(0, now[at(step.of)] - 1);
  }
  /** How far the bars on a lifeline reach to its right. */
  const reach = deepest.map(count => (count ? BAR / 2 + barShift(count - 1) : 0));
  heads.forEach(({ width }, i) => apart(i, i + 1, (width + (heads[i + 1]?.width ?? 0)) / 2 + HEAD_GAP + (people[i].box === people[i + 1]?.box ? 0 : INSET)));

  const spanOf = (ids: readonly string[]) => {
    const all = ids.map(at);
    return [Math.min(...all), Math.max(...all)] as const;
  };
  const captions = new Map<Message, ReturnType<Lettering['sizeOf']>>();
  const notes = new Map<Note, { width: number; height: number }>();
  for (const step of steps) {
    if (step.kind === 'message') {
      const [a, b] = spanOf([step.from, step.to]);
      const caption = step.text ? wrapped(step.text, 11 * em) : { text: '', width: 0, height: 0 };
      captions.set(step, caption);
      if (a === b) apart(a, a + 1, reach[a] + loopOf(caption.width) + caption.width / 2 + BESIDE);
      else if (b === a + 1) apart(a, b, reach[a] + reach[b] + caption.width + 2 * TIP);
    } else if (step.kind === 'note') {
      const [a, b] = spanOf(step.of);
      const { width } = wrapped(step.text, (a === b ? 11 : 16) * em);
      const wide = Math.ceil(width) + 24;
      if (step.side === 'over' && a < b) apart(a, b, wide - 2 * BESIDE);
      if (step.side === 'over' ? a === b : step.side === 'left') apart(a - 1, a, step.side === 'left' ? wide + BESIDE * 2 + reach[a - 1] : wide / 2 + BESIDE);
      if (step.side === 'over' ? a === b : step.side === 'right') apart(b, b + 1, step.side === 'right' ? wide + BESIDE * 2 + reach[b] : wide / 2 + BESIDE);
      notes.set(step, { width: wide, height: 0 });
    }
  }
  settle();

  // The words of an arrow past other lifelines go between two of them, or a line would run through the words.
  const freeIn = (i: number, a: number, b: number) => [places[i] + reach[i] + (i === a ? TIP : 10), places[i + 1] - (i === b - 1 ? TIP : 10)] as const;
  const roomIn = (i: number, a: number, b: number) => {
    const [left, right] = freeIn(i, a, b);
    return right - left;
  };
  const gapFor = (a: number, b: number, width: number) => {
    const middle = (places[a] + places[b]) / 2;
    let best = a;
    const off = (i: number) => Math.abs((places[i] + places[i + 1]) / 2 - middle);
    for (let i = a + 1; i < b; i++) {
      const [fits, did] = [roomIn(i, a, b) >= width, roomIn(best, a, b) >= width];
      if (fits === did ? (fits ? off(i) < off(best) - 1 : roomIn(i, a, b) > roomIn(best, a, b)) : fits) best = i;
    }
    return best;
  };
  const far = [...captions].filter(([step, { text }]) => text && Math.abs(at(step.from) - at(step.to)) > 1);
  for (const [step, { width }] of far) {
    const [a, b] = spanOf([step.from, step.to]);
    const gap = gapFor(a, b, width);
    if (roomIn(gap, a, b) >= width) continue;
    apart(gap, gap + 1, places[gap + 1] - places[gap] + Math.ceil(width) + 1 - roomIn(gap, a, b));
    settle();
  }
  /** Where on the way the words of an arrow stand that goes past other lifelines. */
  const spots = new Map<Message, number>();
  for (const [step] of captions) {
    const [a, b] = spanOf([step.from, step.to]);
    if (a === b || !step.text) continue;
    // An arrow wraps its words at this share of its length, but not below 11 letters.
    const length = places[b] - places[a];
    const widest = Math.max(0.7 * length, 11 * em);
    if (b === a + 1) {
      captions.set(step, { ...wrapped(step.text, Math.max(0.7 * (length - reach[a] - reach[b]), 11 * em)), text: step.text });
      continue;
    }
    const { width } = sizeOf(step.text);
    const gap = gapFor(a, b, Math.min(width, widest));
    const room = roomIn(gap, a, b);
    const text = Math.min(width, widest) <= room ? step.text : wrapped(step.text, room).text;
    const [left, right] = freeIn(gap, a, b);
    spots.set(step, (left + right) / 2);
    captions.set(step, { ...wrapped(text, Math.max(0.7 * (length - reach[a] - reach[b]), 11 * em)), text });
  }

  const noteBox = (step: Note): Box => {
    const [a, b] = spanOf(step.of);
    const { width } = notes.get(step)!;
    if (step.side === 'left') return { x: places[a] - BESIDE - width, y: 0, width, height: 0 };
    if (step.side === 'right') return { x: places[b] + reach[b] + BESIDE, y: 0, width, height: 0 };
    const wide = a === b ? width : Math.max(width, places[b] - places[a] + 2 * BESIDE);
    return { x: (places[a] + places[b] - wide) / 2, y: 0, width: wide, height: 0 };
  };

  // How wide a fragment is depends on all there is in it, and how high its tabs are on how wide it is.
  const extents = new Map<Step, { left: number; right: number; tabs: Box[] }>();
  const outer: { left: number; right: number; tabs: Box[]; texts: string[] }[] = [];
  const widen = (left: number, right: number) => {
    const top = outer[outer.length - 1];
    if (top) [top.left, top.right] = [Math.min(top.left, left), Math.max(top.right, right)];
  };
  for (const step of steps) {
    if (step.kind === 'open') {
      const area = { left: Infinity, right: -Infinity, tabs: [], texts: step.text ? [step.text] : [] };
      outer.push(area);
      extents.set(step, area);
    } else if (step.kind === 'part') outer[outer.length - 1].texts.push(step.text);
    else if (step.kind === 'close') {
      const area = outer.pop()!;
      if (area.left > area.right) [area.left, area.right] = [places[0] - BESIDE, places[places.length - 1] + BESIDE];
      area.left -= INSET;
      area.right += INSET;
      for (const text of area.texts) {
        const most = Math.max(area.right - area.left - 16 - INSET, 10 * em);
        // Rather a little wider than a last line of one letter.
        const { width, height } = wrapped(text, most + 3 * em >= sizeOf(text).width ? Infinity : most);
        area.tabs.push({ x: area.left, y: 0, width: Math.ceil(width) + 16, height: Math.ceil(height) + 12 });
        area.right = Math.max(area.right, area.left + Math.ceil(width) + 16 + INSET);
      }
      widen(area.left, area.right);
    } else if (step.kind === 'message') {
      const [a, b] = spanOf([step.from, step.to]);
      const { width } = captions.get(step)!;
      widen(places[a] - BESIDE, places[b] + reach[b] + (a === b ? loopOf(width) + width / 2 : BESIDE));
    } else if (step.kind === 'note') {
      const { x, width } = noteBox(step);
      widen(x, x + width);
    }
  }

  const bars: Bar[] = [];
  const running = people.map((): Bar[] => []);
  const arrows: { readonly step: Message; readonly caption: string; readonly from: number; readonly to: number; readonly top: number; readonly bottom: number; readonly spot?: number }[] = [];
  const papers: { readonly step: Note; readonly box: Box; readonly on: number | null }[] = [];
  const areas: (Area & { height: number })[] = [];
  const inside: { area: Area & { height: number }; tabs: Box[] }[] = [];
  const headHeight = Math.max(...heads.map(({ height }) => height));
  let y = headHeight + 24;
  /** The message that an activation right after it goes with. */
  let before: { readonly ends: readonly number[]; readonly y: number } | null = null;
  const tab = (text: string) => {
    const { area, tabs } = inside[inside.length - 1];
    const box = { ...tabs.shift()!, y };
    (area.tabs as { text: string; box: Box }[]).push({ text, box });
    y += box.height + INSET;
  };
  for (const step of steps) {
    if (step.kind === 'activate' || step.kind === 'deactivate') {
      const of = at(step.of);
      const own = before?.ends.includes(of) ? before.y : y - ROW / 2;
      if (step.kind === 'activate') {
        const bar = { at: of, level: running[of].length, top: own, bottom: Infinity };
        bars.push(bar);
        running[of].push(bar);
      } else {
        const bar = running[of].pop();
        if (bar) bar.bottom = Math.max(own, bar.top + 16);
      }
      continue;
    }
    before = null;
    if (step.kind === 'message') {
      const [from, to] = [at(step.from), at(step.to)];
      const { text, height } = captions.get(step)!;
      const room = Math.max(height, 16);
      const [top, bottom] = from === to ? [y, y + Math.max(height + 28, 40)] : [y + room / 2, y + room / 2];
      arrows.push({ step, caption: text, from, to, top, bottom, spot: spots.get(step) });
      before = { ends: [from, to], y: bottom };
      y = (from === to ? bottom : y + room) + ROW;
    } else if (step.kind === 'note') {
      const box = noteBox(step);
      const { height } = wrapped(step.text, box.width - 10);
      const [a, b] = spanOf(step.of);
      papers.push({ step, box: { ...box, y, height: Math.ceil(height) + 20 }, on: a === b ? a : null });
      y += Math.ceil(height) + 20 + ROW;
    } else if (step.kind === 'open') {
      const { left, right, tabs } = extents.get(step)!;
      const area = { x: left, y, width: right - left, height: 0, fill: step.fill, tabs: [] };
      areas.push(area);
      inside.push({ area, tabs: [...tabs] });
      if (step.text) tab(step.text);
      else y += INSET;
    } else if (step.kind === 'part') tab(step.text);
    else {
      const { area } = inside.pop()!;
      area.height = y - area.y;
      y += ROW;
    }
  }
  for (const bar of bars) bar.bottom = Math.min(bar.bottom, y);
  const grounds = boxes.flatMap(({ text, fill }, number): { text: string; fill: string; box: Box }[] => {
    const own = people.flatMap(({ box }, i) => (box === number ? [i] : []));
    if (!own.length) return [];
    const [a, b] = [own[0], own[own.length - 1]];
    const left = places[a] - heads[a].width / 2 - INSET;
    const width = places[b] + heads[b].width / 2 + INSET - left;
    const above = (text ? wrapped(text, width - 12).height + 8 : 0) + INSET;
    return [{ text, fill, box: { x: left, y: -above, width, height: y + above + INSET } }];
  });
  return { places, heads, headHeight, bars, arrows, papers, areas, grounds, bottom: y };
}

/** How far out the arrow of a message to oneself goes, with its words around the far side. */
function loopOf(width: number) {
  return Math.max(40, width / 2 + 18);
}

/** A color that dark words can be read on. */
function legible(fill: string): string {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(fill.slice(i, i + 2), 16));
  return fill.length === 7 && 0.3 * r + 0.6 * g + 0.1 * b < 170 ? `${fill}33` : fill;
}

const together = (elements: readonly DrawingElement[], group: string): DrawingElement[] => elements.map(element => ({ ...element, groupIds: [group] }));

function drawn(sequence: Sequence, look: Style, meter: TextMeter): DrawingElement[] {
  const plan = planOf(sequence, look, meter);
  const { places, headHeight } = plan;
  const plain: Style = { ...look, fillStyle: 'solid', strokeStyle: 'solid', rounded: false };
  const thin: Style = { ...plain, strokeWidth: 1 };
  const box = (text: string, at: Box, style: Style) => shapeOf({ id: '', text, parent: null, shape: 'rectangle', rounded: false }, at, style, meter, null);
  const under: DrawingElement[] = [];
  const over: DrawingElement[] = [];

  for (const { text, fill, box: at } of plan.grounds) {
    const ground = newShape('rectangle', at, { ...thin, strokeColor: 'transparent', backgroundColor: legible(fill) });
    under.push(ground);
    if (text) under.push(labeled(ground, { ...newText(text, { x: 0, y: 0 }, { ...thin, textColor: look.textColor ?? look.strokeColor }, ground), verticalAlign: 'top' }, meter).text);
  }
  for (const { fill, ...at } of plan.areas) if (fill) under.push(newShape('rectangle', at, { ...thin, strokeColor: 'transparent', backgroundColor: legible(fill) }));
  for (const { fill, tabs, ...at } of plan.areas) {
    if (fill) continue;
    const group = newId();
    under.push(...together([
      newShape('rectangle', at, { ...thin, backgroundColor: 'transparent' }),
      ...tabs.slice(1).map(({ box: { y } }) => newLinear('line', [[at.x, y], [at.x + at.width, y]], { ...thin, strokeStyle: 'dashed' })),
    ], group));
    over.push(...together(tabs.flatMap(tab => box(tab.text, tab.box, { ...thin, backgroundColor: SHADE })), group));
  }

  const groups = places.map(() => newId());
  const rails = places.map((x, i): DrawingElement => ({ ...newShape('rectangle', { x: x - RAIL / 2, y: headHeight, width: RAIL, height: plan.bottom - headHeight }, { ...thin, strokeColor: 'transparent', backgroundColor: 'transparent' }), groupIds: [groups[i]] }));
  const bars = plan.bars.map(({ at, level, top, bottom }) => ({
    at, level, shape: newShape('rectangle', { x: places[at] - BAR / 2 + barShift(level), y: top, width: BAR, height: bottom - top }, { ...thin, backgroundColor: look.backgroundColor === 'transparent' ? SHADE : look.backgroundColor }),
  }));
  sequence.people.forEach(({ text, isActor }, i) => {
    const { width, height } = plan.heads[i];
    const head = shapeOf({ id: '', text, parent: null, shape: isActor ? 'ellipse' : 'rectangle', rounded: false }, { x: places[i] - width / 2, y: headHeight - height, width, height }, look, meter, null);
    const line = newLinear('line', [[places[i], headHeight], [places[i], plan.bottom]], { ...thin, strokeStyle: 'dashed' });
    under.push(rails[i], ...together([line, ...head, ...bars.filter(({ at }) => at === i).map(({ shape }) => shape)], groups[i]));
  });

  for (const { step, box: at, on } of plan.papers) {
    const note = box(step.text, at, { ...thin, backgroundColor: NOTE_PAPER });
    over.push(...(on === null ? note : together(note, groups[on])));
  }

  /** An end is on the bar that runs there, else on the lifeline. */
  const endAt = (person: number, y: number, isRight: boolean): { readonly at: Point; readonly on: DrawingElement } => {
    const [bar] = bars.filter(({ at, shape }) => at === person && y >= shape.y - 0.5 && y <= shape.y + shape.height + 0.5).sort((a, b) => b.level - a.level);
    return bar ? { at: [bar.shape.x + (isRight ? BAR : 0), y], on: bar.shape } : { at: [places[person], y], on: rails[person] };
  };
  const held = ({ on, at }: ReturnType<typeof endAt>): Binding => ({ elementId: on.id, mode: 'inside', fixedPoint: fixedPointAt(on, at) });
  for (const { step, caption, from, to, top, bottom, spot } of plan.arrows) {
    const start = endAt(from, top, to >= from);
    const end = endAt(to, bottom, from >= to);
    const words = caption ? lettering(look, meter).wrapped(caption, 11 * look.fontSize).width : 0;
    const side = Math.max(start.at[0], end.at[0]) + loopOf(words);
    const points: Point[] = from === to ? [start.at, [side, top], [side, bottom], end.at] : [start.at, end.at];
    const line = newLinear('arrow', points, { ...plain, elbowed: false, strokeStyle: step.isDashed ? 'dashed' : 'solid', startArrowhead: step.start, endArrowhead: step.end });
    if (line.type !== 'arrow') continue;
    const arrow = attached({ ...line, startBinding: held(start), endBinding: held(end) }, new Map([start.on, end.on].map(on => [on.id, on])));
    over.push(arrow);
    if (!caption) continue;
    const middle = spot === undefined ? null : (spot - start.at[0]) / (end.at[0] - start.at[0]);
    over.push(labeled(arrow, { ...newText(caption, { x: 0, y: 0 }, plain, arrow), labelPosition: middle }, meter).text);
  }

  const elements = [...under, ...over];
  if (sequence.title) {
    const { x, y, width } = union(elements.map(boundsOf))!;
    const style = { ...plain, fontSize: look.fontSize * 1.4, textAlign: 'center' as const };
    const most = Math.max(width, 20 * style.fontSize);
    const natural = lettering(style, meter).sizeOf(sequence.title).width;
    const title = laidOut(newText(sequence.title, { x: 0, y: 0, ...(natural > most ? { width: most } : {}) }, style), meter);
    elements.push({ ...title, x: x + (width - title.width) / 2, y: y - title.height - 24 });
  }
  return elements;
}

/** Its shapes about a point: participants over their lifelines, each a group with its bars and notes, and messages attached to them. */
export function sequenceOf(sequence: Sequence, at: Point, look: Style, meter: TextMeter): DrawingElement[] {
  if (!sequence?.people?.length || sequence.people.length > MOST_PEOPLE || sequence.steps.length > MOST_STEPS) return [];
  let elements = drawn(sequence, look, meter);
  // A lifeline can get longer than the file will keep.
  for (const scale of [0.5, 0.25, 0.1, 0.05]) {
    if (elements.every(element => (element.type !== 'line' && element.type !== 'arrow') || isDrawable(element))) break;
    elements = drawn(sequence, { ...look, fontSize: look.fontSize * scale }, meter);
  }
  const [x, y] = middleOf(union(elements.map(boundsOf))!);
  return [...withOrder(repaired(elements.map(element => ({ ...element, x: element.x + at[0] - x, y: element.y + at[1] - y }))))];
}
