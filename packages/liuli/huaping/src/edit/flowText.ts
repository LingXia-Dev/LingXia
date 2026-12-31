import { attached, globalPoints, joined } from '../geometry/binding.ts';
import { type Box, boxAround, union } from '../geometry/box.ts';
import { type TextMeter, labeled, shareAlong, wrapText } from '../geometry/text.ts';
import { LABEL_PADDING, ROLE_FONTS, STROKE_WIDTHS, fontOf } from '../schema/defaults.ts';
import { withOrder } from '../schema/order.ts';
import { isDrawable, repaired } from '../schema/parse.ts';
import type { Arrowhead, DrawingElement, Point } from '../schema/types.ts';
import { type Style, isColor, newLinear, newShape, newText } from './create.ts';

export interface Flow {
  readonly way: 'down' | 'up' | 'right' | 'left';
  readonly nodes: readonly FlowNode[];
  readonly links: readonly FlowLink[];
  readonly groups: readonly FlowGroup[];
}

interface Colors {
  readonly fill?: string;
  readonly stroke?: string;
  readonly color?: string;
}

export interface FlowGroup extends Colors {
  readonly id: string;
  readonly text: string;
  readonly parent: string | null;
}

export interface FlowNode extends FlowGroup {
  readonly shape: 'rectangle' | 'diamond' | 'ellipse';
  readonly rounded: boolean;
}

export interface FlowLink {
  readonly from: string;
  readonly to: string;
  readonly text: string;
  readonly dotted: boolean;
  readonly thick: boolean;
  readonly start: Arrowhead | null;
  readonly end: Arrowhead | null;
}

const MOST_NODES = 300;
const MOST_LINKS = 600;
const ID = /^[\p{L}\p{N}_](?:[\p{L}\p{N}\p{M}_.]|-(?=[\p{L}\p{N}_]))*/u;
const NAMED = new Map(Object.entries({
  amp: '&', quot: '"', apos: "'", lt: '<', gt: '>', nbsp: ' ', lpar: '(', rpar: ')', lsqb: '[', rsqb: ']',
  lbrace: '{', rbrace: '}', colon: ':', semi: ';', vert: '|', num: '#', copy: '©', reg: '®', mdash: '—', ndash: '–',
}));

/** Words as they are meant, with their breaks and character references; null when they are too long or name no character. */
export function words(raw: string): string | null {
  if (!raw || raw.length > 2048) return null;
  let valid = true;
  const text = raw.replace(/<br\s*\/?\s*>/gi, '\n').replace(/(?:&?#|&)([a-z]+|\d+|x[\da-f]+);/gi, (_, name: string) => {
    const letter = NAMED.get(name.toLowerCase());
    if (letter) return letter;
    const n = /^x[\da-f]+$/i.test(name) ? parseInt(name.slice(1), 16) : Number(name);
    if (n > 0 && n <= 0x10ffff && !(n >= 0xd800 && n <= 0xdfff)) return String.fromCodePoint(n);
    valid = false;
    return '';
  });
  return valid ? text : null;
}

/** The lines of a pasted diagram without its fence, front matter and first comments; null when they cannot be one. */
export function diagramLines(text: string): string[] | null {
  if (typeof text !== 'string' || text.length > 262144 || /[\0\p{Cs}]/u.test(text)) return null;
  const lines = text.trim().replace(/\r\n?/g, '\n').split('\n');
  if (/^```(?:\s*\w+)?\s*$/.test(lines[0])) {
    lines.shift();
    if (lines.pop()?.trim() !== '```') return null;
  }
  let first = 0;
  while (first < lines.length && /^(?:%%|$)/.test(lines[first].trim())) first++;
  if (lines[first]?.trim() === '---') {
    first++;
    while (first < lines.length && lines[first].trim() !== '---') first++;
    if (first === lines.length) return null;
    first++;
  }
  return lines.slice(first);
}

function statements(lines: readonly string[]): string[] | null {
  const parts: string[] = [];
  for (const line of lines) {
    let start = 0;
    const isStyle = () => /^\s*(?:style|classDef|linkStyle)\s/.test(line.slice(start));
    let style = isStyle();
    for (const part of line.matchAll(/"(?:[^"\\]|\\.)*"|"|%%|;|&?#(?:[a-z]+|\d+|x[\da-f]+);|&(?:amp|lt|gt|quot|apos|nbsp);/gi)) {
      const token = part[0];
      if (token === '"') return null;
      if (token.startsWith('"')) continue;
      if (token === '%%') {
        parts.push(line.slice(start, part.index).trim());
        start = line.length;
        break;
      }
      const end = part.index! + token.length;
      // A color at the end of a style can look like a character reference.
      if (token !== ';' && !style) continue;
      parts.push(line.slice(start, end - 1).trim());
      start = end;
      style = isStyle();
    }
    parts.push(line.slice(start).trim());
  }
  return parts.filter(Boolean);
}

const FORMS = [
  ['(((', /\)\)\)/], ['((', /\)\)/], ['([', /\]\)/], ['[[', /\]\]/], ['[(', /\)\]/], ['{{', /}}/],
  ['[/', /[\\/]\]/], ['[\\', /[\\/]\]/], ['[', /\]/], ['(', /\)/], ['{', /}/], ['>', /\]/],
] as const;

function reader(line: string) {
  let rest = line;
  const skip = (n: number) => { rest = rest.slice(n).trimStart(); };
  const take = (pattern: RegExp) => {
    const found = pattern.exec(rest)?.[0];
    if (found) skip(found.length);
    return found;
  };
  const label = (end: RegExp) => {
    const quote = take(/^"(?:[^"\\]|\\.)*"/);
    const stop = end.exec(rest.slice(0, 4096));
    if (!stop || (quote && stop.index)) return null;
    const raw = quote ? quote.slice(1, -1).replace(/\\"/g, '"') : rest.slice(0, stop.index).trim();
    if (!quote && /["\[\]{}()]/.test(raw)) return null;
    skip(stop.index + stop[0].length);
    return words(raw);
  };
  const node = (parent: string | null): FlowNode | null => {
    const id = take(ID);
    if (!id || id.length > 512 || id === 'end') return null;
    const form = FORMS.find(([open]) => rest.startsWith(open));
    if (!form) return { id, parent, text: '', shape: 'rectangle', rounded: false };
    const [open, close] = form;
    skip(open.length);
    const text = label(close);
    if (!text) return null;
    const shape = open === '{' ? 'diamond' : open.startsWith('((') ? 'ellipse' : 'rectangle';
    return { id, parent, text, shape, rounded: open === '(' || open === '([' };
  };
  const link = (): Omit<FlowLink, 'from' | 'to'> | null => {
    const mark = take(/^(?:<--+>|--+[>ox]|---+|-\.+->?|==+>|===+)/);
    const begin = mark ?? take(/^(?:--|-\.|==)/);
    if (!begin) return null;
    const dotted = begin.startsWith('-.');
    const thick = begin.startsWith('=');
    let text: string | null = '';
    if (!mark) text = label(dotted ? /\.+->/ : thick ? /==+>/ : /--+>/);
    else if (take(/^\|/)) text = label(/\|/);
    if (text === null) return null;
    const start = begin.startsWith('<') ? 'arrow' : null;
    const end = !mark || mark.endsWith('>') ? 'arrow' : mark.endsWith('o') ? 'circle' : mark.endsWith('x') ? 'bar' : null;
    return { text, dotted, thick, start, end };
  };
  return { take, node, link, label, left: () => rest };
}

function styles() {
  const definitions = new Map<string, Colors>();
  const direct = new Map<string, Colors>();
  const classes = new Map<string, string[]>();
  const assign = (id: string, name: string) => {
    const names = classes.get(id) ?? [];
    names.push(name);
    classes.set(id, names);
  };
  const read = (kind: string, line: ReturnType<typeof reader>) => {
    if (kind === 'linkStyle' || kind === 'click') return /^\S+\s+\S/.test(line.left());
    const ids: string[] = [];
    do {
      const id = line.take(ID);
      if (!id) return false;
      ids.push(id);
    } while (line.take(/^,/));
    if (kind === 'class') {
      const name = line.take(ID);
      if (!name || line.left()) return false;
      for (const id of ids) assign(id, name);
      return true;
    }
    const colors: Colors = {};
    if (!/^[\w-]+\s*:\s*\S/.test(line.left()) || /[:,]$/.test(line.left())) return false;
    for (const part of line.left().split(',')) {
      const field = /^(fill|stroke|color)\s*:\s*(#\w+)$/i.exec(part.trim());
      if (field && isColor(field[2])) Object.assign(colors, { [field[1].toLowerCase()]: field[2] });
    }
    const map = kind === 'style' ? direct : definitions;
    for (const id of ids) map.set(id, { ...map.get(id), ...colors });
    return true;
  };
  const colorsOf = (id: string) => {
    const colors = { ...definitions.get('default') };
    for (const name of classes.get(id) ?? []) Object.assign(colors, definitions.get(name));
    return { ...colors, ...direct.get(id) };
  };
  return { read, assign, colorsOf };
}

function groupIn(line: ReturnType<typeof reader>, parent: string | null): FlowGroup | null {
  const id = line.take(ID);
  if (!id || id === 'end') return null;
  const text = line.take(/^\[/) ? line.label(/\]/) : id;
  return text && !line.left() ? { id, text, parent } : null;
}

function graph() {
  const nodes = new Map<string, FlowNode>();
  const groups = new Map<string, FlowGroup>();
  const links: FlowLink[] = [];
  const stack: string[] = [];
  const style = styles();
  const parent = () => stack[stack.length - 1] ?? null;
  const ends = (line: ReturnType<typeof reader>) => {
    const ids: string[] = [];
    do {
      const node = line.node(parent());
      if (!node || ids.length >= MOST_LINKS) return null;
      const { id } = node;
      const was = nodes.get(id);
      if (groups.has(id)) {
        if (node.text) return null;
      } else {
        if (was?.text && node.text && (was.text !== node.text || was.shape !== node.shape || was.rounded !== node.rounded)) return null;
        const owner = node.text ? node.parent ?? was?.parent : was?.parent ?? node.parent;
        nodes.set(id, { ...(node.text ? node : was ?? node), parent: owner ?? null });
        // A bare id may turn out to be a reference to a frame declared later.
        if (nodes.size + groups.size > 2 * MOST_NODES) return null;
      }
      while (line.take(/^:::/)) {
        const name = line.take(ID);
        if (!name) return null;
        style.assign(id, name);
      }
      ids.push(id);
    } while (line.take(/^&/));
    return ids;
  };
  const read = (part: string): boolean => {
    if (part === 'end') return stack.pop() !== undefined;
    const line = reader(part);
    if (line.take(/^subgraph(?=\s|$)/)) {
      const group = groupIn(line, parent());
      if (!group || groups.has(group.id) || nodes.get(group.id)?.text || groups.size >= MOST_NODES) return false;
      nodes.delete(group.id);
      groups.set(group.id, group);
      stack.push(group.id);
      return true;
    }
    const kind = line.take(/^(?:style|classDef|class|linkStyle|click)(?=\s|$)/);
    if (kind) return style.read(kind, line);
    let first = ends(line);
    if (!first) return false;
    while (line.left()) {
      const link = line.link();
      if (!link) return false;
      const next = ends(line);
      if (!next || links.length + first.length * next.length > MOST_LINKS) return false;
      for (const from of first) for (const to of next) links.push({ ...link, from, to });
      first = next;
    }
    return true;
  };
  const finish = (way: Flow['way']): Flow | null => {
    if (stack.length || !nodes.size || nodes.size > MOST_NODES) return null;
    const parents = new Set([...nodes.values(), ...groups.values()].map(item => item.parent));
    for (const id of groups.keys()) if (!parents.has(id)) return null;
    const styled = <T extends FlowGroup>(item: T) => ({ ...item, text: item.text || item.id, ...style.colorsOf(item.id) });
    const flow = { way, nodes: [...nodes.values()].map(styled), groups: [...groups.values()].map(styled), links };
    // A single long caption can be copied to every link of a many-to-many step.
    const size = [...flow.nodes, ...flow.groups, ...links].reduce((n, item) => n + item.text.length, 0);
    return size <= 65536 ? flow : null;
  };
  return { read, finish };
}

/** The flowchart in pasted words; null for any other words, and for a flowchart with something in it that would be lost. */
export function flowIn(text: string): Flow | null {
  const lines = diagramLines(text);
  const parts = lines && statements(lines);
  if (!parts?.length) return null;
  const head = /^(?:graph|flowchart)(?:\s+(TB|TD|BT|LR|RL))?$/i.exec(parts[0]);
  if (!head) return null;
  const way = head[1]?.toUpperCase();
  const flow = graph();
  for (const part of parts.slice(1)) if (!flow.read(part)) return null;
  return flow.finish(way === 'LR' ? 'right' : way === 'RL' ? 'left' : way === 'BT' ? 'up' : 'down');
}

// Work across and down the ranks. Only the sizes going in and the points coming out depend on direction.
interface Size {
  readonly width: number;
  readonly height: number;
}

export function axes(way: Flow['way'], [x, y]: Point, zoom = 1) {
  const horizontal = way === 'right' || way === 'left';
  const sign = way === 'left' || way === 'up' ? -1 : 1;
  const size = (width: number, height: number) => horizontal ? { width: height, height: width } : { width, height };
  const point = ([u, v]: Point): Point => horizontal ? [x + sign * v * zoom, y + u * zoom] : [x + u * zoom, y + sign * v * zoom];
  return { size, point, across: horizontal ? 'bottom' : 'right', along: horizontal ? (sign > 0 ? 'right' : 'left') : (sign > 0 ? 'bottom' : 'top') } as const;
}

type Axes = ReturnType<typeof axes>;

export function sizesOf(look: Style, meter: TextMeter, axes: Axes, zoom: number) {
  const { fontSize, fontFamily } = look;
  const measure = (line: string) => meter(line, fontSize, fontFamily) / zoom;
  const em = fontSize / zoom;
  const lineHeight = fontOf(ROLE_FONTS[fontFamily]).lineHeight * em;
  const padding = (2 * LABEL_PADDING + 2) / zoom;
  const widest = (text: string) => Math.max(...text.split('\n').map(line => measure(line || ' ')));
  const node = ({ shape, text }: FlowNode) => {
    const scale = shape === 'diamond' ? 2 : shape === 'ellipse' ? Math.SQRT2 : 1;
    const lines = wrapText(text, 12 * em, measure);
    const width = Math.max(72, widest(lines) + Math.max(32, padding));
    const height = lines.split('\n').length * lineHeight + Math.max(24, padding);
    return axes.size(Math.ceil(width * scale), Math.ceil(height * scale));
  };
  const caption = (text: string) => {
    if (!text) return { width: 0, height: 0 };
    // The arrow's final length can let its words spread out to their full width.
    const lines = wrapText(text, 11 * em, measure);
    return axes.size(widest(text), lines.split('\n').length * lineHeight);
  };
  return { node, caption, title: (text: string) => axes.size(widest(text) + 32, 0) };
}

interface Tile {
  readonly item: FlowGroup;
  readonly children: Tile[];
  readonly edges: Edge[];
  readonly before: Tile[];
  readonly after: Tile[];
  rank: number;
  x: number;
  y: number;
  width: number;
  height: number;
  depth: number;
  extra: number;
  top: number;
  bottom: number;
}

interface Edge {
  readonly link: FlowLink;
  readonly from: readonly Tile[];
  readonly to: readonly Tile[];
  readonly caption: Size;
  offset: number;
  y: number;
  via?: number;
}

function tile(item: FlowGroup, size: Size): Tile {
  return { item, ...size, children: [], edges: [], before: [], after: [], rank: 0, x: 0, y: 0, depth: 0, extra: 0, top: 0, bottom: 0 };
}

function treeOf(flow: Flow, sizes: ReturnType<typeof sizesOf>) {
  const root = tile({ id: '', text: '', parent: null }, { width: 0, height: 0 });
  const paths = new Map<string, Tile[]>();
  const add = (child: Tile) => {
    const path = paths.get(child.item.parent ?? '') ?? [root];
    path[path.length - 1].children.push(child);
    paths.set(child.item.id, [...path, child]);
  };
  for (const group of flow.groups) add(tile(group, sizes.title(group.text)));
  for (const node of flow.nodes) add(tile(node, sizes.node(node)));
  const pairs = new Map<string, Edge[]>();
  for (const link of flow.links) {
    const a = paths.get(link.from);
    const b = paths.get(link.to);
    if (!a || !b) return null;
    // Each link orders the two branches where its ends first part company.
    let i = 1;
    while (i + 1 < Math.min(a.length, b.length) && a[i] === b[i]) i++;
    const edge: Edge = { link, from: a.slice(i), to: b.slice(i), caption: sizes.caption(link.text), offset: 0, y: 0 };
    a[i - 1].edges.push(edge);
    if (a[i] !== b[i]) {
      a[i].after.push(b[i]);
      b[i].before.push(a[i]);
    }
    const key = [link.from, link.to].sort().join(' ');
    const pair = pairs.get(key) ?? [];
    pair.push(edge);
    pairs.set(key, pair);
  }
  for (const pair of pairs.values()) pair.forEach((edge, i) => { edge.offset = (i - (pair.length - 1) / 2) * 32; });
  return root;
}

function ranksOf(children: readonly Tile[]) {
  const seen = new Set<Tile>();
  const order: Tile[] = [];
  const visit = (tile: Tile) => {
    if (seen.has(tile)) return;
    seen.add(tile);
    tile.after.forEach(visit);
    order.push(tile);
  };
  children.filter(tile => !tile.before.length).forEach(visit);
  children.forEach(visit);
  // An edge back to an earlier visit in this order closes a cycle.
  for (const tile of order.reverse()) {
    seen.delete(tile);
    for (const next of tile.after) if (seen.has(next)) next.rank = Math.max(next.rank, tile.rank + 1);
  }
  const ranks: Tile[][] = [];
  for (const tile of children) (ranks[tile.rank] ??= []).push(tile);
  return ranks;
}

function median(values: number[], fallback: number) {
  if (!values.length) return fallback;
  values.sort((a, b) => a - b);
  return (values[Math.floor((values.length - 1) / 2)] + values[Math.floor(values.length / 2)]) / 2;
}

function spread(rank: Tile[], target: (tile: Tile) => number) {
  const aim = new Map(rank.map(tile => [tile, target(tile)]));
  rank.sort((a, b) => aim.get(a)! - aim.get(b)!);
  // Pool neighbors whose preferred positions would make them overlap.
  const runs: { first: number; count: number; shift: number }[] = [];
  let left = 0;
  rank.forEach((tile, i) => {
    tile.x = left + tile.width / 2;
    left += tile.width + tile.extra + 52;
    let run = { first: i, count: 1, shift: aim.get(tile)! - tile.x };
    while (runs.length && runs[runs.length - 1].shift > run.shift) {
      const last = runs.pop()!;
      const count = last.count + run.count;
      run = { first: last.first, count, shift: (last.shift * last.count + run.shift * run.count) / count };
    }
    runs.push(run);
  });
  for (const run of runs) for (let i = run.first; i < run.first + run.count; i++) rank[i].x += run.shift;
}

function align(ranks: readonly Tile[][]) {
  for (const rank of ranks) spread(rank, () => 0);
  for (let i = 0; i < 3; i++) {
    for (const rank of ranks) spread(rank, tile => median(tile.before.filter(t => t.rank < tile.rank).map(t => t.x), tile.x));
    for (const rank of [...ranks].reverse()) spread(rank, tile => median(tile.after.filter(t => t.rank > tile.rank).map(t => t.x), tile.x));
  }
}

const loop = (edge: Edge) => edge.from[0] === edge.to[0];
const earlier = (edge: Edge) => Math.min(edge.from[0].rank, edge.to[0].rank);
const later = (edge: Edge) => Math.max(edge.from[0].rank, edge.to[0].rank);

function wayOut(path: readonly Tile[], down: boolean): Point[] {
  let x = path.reduce((n, tile) => n + tile.x, 0);
  let y = path.reduce((n, tile) => n + tile.y, 0);
  const run: Point[] = [[x, y]];
  for (let i = path.length - 1; i > 0; i--) {
    const tile = path[i];
    x -= tile.x;
    y -= tile.y;
    // If another rank blocks the exit, leave along the inside margin of the frame.
    const gap = down ? tile.bottom : tile.top;
    if (Number.isFinite(gap)) {
      const side = x + path[i - 1].width / 2 - 16;
      run.push([run[run.length - 1][0], y + gap], [side, y + gap]);
    }
  }
  return run;
}

function ports(edge: Edge) {
  const forward = edge.from[0].rank < edge.to[0].rank;
  const a = wayOut(forward ? edge.from : edge.to, true);
  const b = wayOut(forward ? edge.to : edge.from, false);
  const x = a[a.length - 1][0];
  const end = b[b.length - 1][0];
  const center = edge.via === undefined ? (x + end) / 2 + edge.offset : (x + edge.via) / 2;
  return { forward, a, b, x, end, center };
}

function detour(edge: Edge, ranks: readonly Tile[][]) {
  const { x, end } = ports(edge);
  let left = Infinity;
  let right = -Infinity;
  for (let i = earlier(edge) + 1; i < later(edge); i++) {
    const row = ranks[i];
    const last = row[row.length - 1];
    left = Math.min(left, row[0].x - row[0].width / 2);
    right = Math.max(right, last.x + last.width / 2 + last.extra);
  }
  const room = 36 + Math.abs(edge.offset);
  return edge.offset < 0 || (!edge.offset && x + end < left + right) ? left - room : right + room;
}

function betweenRanks(edges: readonly Edge[], top: number) {
  const lanes: { right: number; height: number; edges: Edge[] }[] = [];
  const places = edges.map(edge => {
    const { center } = ports(edge);
    const half = edge.caption.width / 2 + 8;
    return { edge, left: center - half, right: center + half };
  });
  for (const { edge, left, right } of places.sort((a, b) => a.left - b.left)) {
    if (!edge.link.text && !edge.offset) continue;
    const lane = lanes.find(row => row.right < left) ?? { right: -Infinity, height: 0, edges: [] };
    if (!lane.edges.length) lanes.push(lane);
    lane.edges.push(edge);
    lane.right = right;
    lane.height = Math.max(lane.height, edge.caption.height + 16, 32);
  }
  let y = top + 32;
  for (const lane of lanes) {
    for (const edge of lane.edges) edge.y = y + lane.height / 2;
    y += lane.height;
  }
  const bottom = Math.max(top + 88, y + 32);
  for (const edge of edges) if (!edge.link.text && !edge.offset) edge.y = (top + bottom) / 2;
  return bottom;
}

function placeRanks(ranks: readonly Tile[][], edges: readonly Edge[]) {
  const after = ranks.map((): Edge[] => []);
  const loops = ranks.map((): Edge[] => []);
  for (const edge of edges) {
    if (!loop(edge)) {
      after[earlier(edge)].push(edge);
      continue;
    }
    const tile = edge.from[0];
    loops[tile.rank].push(edge);
    tile.extra += 44 + edge.caption.width;
    edge.via = tile.width / 2 + tile.extra - edge.caption.width / 2;
  }
  align(ranks);
  for (const edge of edges) if (later(edge) > earlier(edge) + 1) edge.via = detour(edge, ranks);

  let top = 0;
  let before = -Infinity;
  ranks.forEach((rank, i) => {
    const height = Math.max(...rank.map(tile => tile.height));
    for (const tile of rank) {
      tile.depth = height;
      tile.y = top + height / 2;
      tile.top = before;
    }
    let bottom = top + height;
    for (const edge of loops[i]) {
      edge.via = edge.via! + edge.from[0].x;
      edge.y = bottom + 40 + edge.caption.height;
      bottom = edge.y;
    }
    top = i + 1 === ranks.length ? bottom : betweenRanks(after[i], bottom);
    before = i + 1 === ranks.length ? Infinity : (top + bottom) / 2;
    for (const tile of rank) tile.bottom = before;
  });
  return top;
}

function arrange(parent: Tile) {
  const { children, edges } = parent;
  if (!children.length) return;
  children.forEach(arrange);
  const height = placeRanks(ranksOf(children), edges);
  const boxes = children.map(t => ({ x: t.x - t.width / 2, y: t.y - t.height / 2, width: t.width + t.extra, height: t.height }));
  for (const edge of edges) {
    if (loop(edge)) continue;
    const { center } = ports(edge);
    boxes.push({ x: center - edge.caption.width / 2, y: edge.y, width: edge.caption.width, height: 0 });
    if (edge.via !== undefined) boxes.push({ x: edge.via, y: edge.y, width: 0, height: 0 });
  }
  const bounds = union(boxes)!;
  const dx = bounds.x + bounds.width / 2;
  const dy = height / 2;
  parent.width = Math.max(parent.width, bounds.width + 80);
  parent.height = Math.max(parent.height, height + 80);
  for (const tile of children) {
    tile.x -= dx;
    tile.y -= dy;
    tile.top -= dy;
    tile.bottom -= dy;
  }
  for (const edge of edges) {
    edge.y -= dy;
    if (edge.via !== undefined) edge.via -= dx;
  }
}

function route(edge: Edge): { bends: Point[]; label: Point } {
  const { a, b, forward, x, end, center } = ports(edge);
  const { via, y } = edge;
  const label: Point = [center, y];
  const turns: Point[] = [];
  if (via !== undefined) {
    const near = (forward ? edge.to : edge.from)[0].top;
    turns.push([x, y], [via, y], [via, near], [end, near]);
  } else if (x !== end || edge.offset) {
    // A taller neighbor can stand beside the sloping segment past the end of the shape itself.
    const clear = (path: readonly Tile[]) => {
      const tile = path[0];
      return path.length === 1 && Math.abs(center - tile.x) * tile.depth < (tile.width + 40) * Math.abs(tile.y - y);
    };
    if (clear(edge.from) && clear(edge.to)) {
      turns.push(label);
    } else if (edge.offset) {
      turns.push([x, y - 16], label, [end, y + 16]);
    } else {
      turns.push([x, y], [end, y]);
    }
  }
  const bends = [...a.slice(1), ...turns, ...b.slice(1).reverse()];
  return { bends: forward ? bends : bends.reverse(), label };
}

function around(edge: Edge): { bends: Point[]; label: Point } {
  const tile = edge.from[0];
  const side = edge.via!;
  const out = wayOut(edge.from.length > 1 ? edge.from : edge.to, true);
  const bends: Point[] = [[side, tile.y], [side, edge.y], [out[out.length - 1][0], edge.y], ...out.slice(1).reverse()];
  return { bends: edge.from.length > 1 ? bends.reverse() : bends, label: [side, (tile.y + edge.y) / 2] };
}

function arrowStyle(look: Style, link: FlowLink): Style {
  const thicker = STROKE_WIDTHS.find(width => width > look.strokeWidth) ?? look.strokeWidth;
  return {
    ...look, rounded: false, elbowed: false, startArrowhead: link.start, endArrowhead: link.end,
    strokeWidth: link.thick ? thicker : look.strokeWidth, strokeStyle: link.dotted ? 'dashed' : 'solid',
  };
}

function arrowOf(edge: Edge, shapes: ReadonlyMap<string, DrawingElement>, axes: Axes, look: Style, meter: TextMeter, frameId: string | null): DrawingElement[] {
  const { link } = edge;
  const from = shapes.get(link.from)!;
  const to = shapes.get(link.to)!;
  const { bends, label } = loop(edge) ? around(edge) : route(edge);
  // A loop needs two distinct spots on the outline, even though both ends aim at one shape.
  const start = loop(edge) ? (edge.from.length === 1 ? axes.across : axes.along) : undefined;
  const end = loop(edge) ? (edge.to.length === 1 && from !== to ? axes.across : axes.along) : undefined;
  const { points, ...bindings } = joined({ on: from, side: start }, { on: to, side: end }, false);
  const line = newLinear('arrow', [points[0], ...bends.map(axes.point), points[1]], arrowStyle(look, link));
  if (line.type !== 'arrow') return [];
  const placed = attached({ ...line, ...bindings, frameId }, new Map([[from.id, from], [to.id, to]]));
  // The file measures a line from its relative points, which may round differently.
  const { width, height } = boxAround(placed.points);
  const arrow = { ...placed, width, height };
  if (!link.text) return [arrow];
  const text = newText(link.text, { x: 0, y: 0 }, look, arrow);
  const labelPosition = shareAlong(globalPoints(arrow), axes.point(label));
  return [arrow, labeled(arrow, { ...text, labelPosition }, meter).text];
}

/** A node with its words in it, or a group as a frame. */
export function shapeOf(item: FlowGroup | FlowNode, box: Box, look: Style, meter: TextMeter, frameId: string | null): DrawingElement[] {
  if (!('shape' in item)) {
    const frame = newShape('frame', box, look);
    if (frame.type !== 'frame') return [];
    return [{ ...frame, frameId, name: item.text, strokeColor: item.stroke ?? frame.strokeColor, backgroundColor: item.fill ?? frame.backgroundColor }];
  }
  const style = { ...look, rounded: item.rounded, strokeColor: item.stroke ?? look.strokeColor, backgroundColor: item.fill ?? look.backgroundColor };
  const shape = { ...newShape(item.shape, box, style), frameId };
  const text = newText(item.text, { x: 0, y: 0 }, style, shape);
  const pair = labeled(shape, { ...text, strokeColor: item.color ?? text.strokeColor }, meter);
  return [pair.container, pair.text];
}

function drawn(flow: Flow, at: Point, look: Style, meter: TextMeter, zoom: number): DrawingElement[] {
  const root = treeOf(flow, sizesOf(look, meter, axes(flow.way, at), zoom));
  if (!root) return [];
  arrange(root);
  const elements: DrawingElement[] = [];
  const shapes = new Map<string, DrawingElement>();
  const draw = (parent: Tile, origin: Point, frameId: string | null) => {
    const local = axes(flow.way, origin, zoom);
    for (const child of parent.children) {
      const center = local.point([child.x, child.y]);
      const { width, height } = local.size(child.width * zoom, child.height * zoom);
      const box = { x: center[0] - width / 2, y: center[1] - height / 2, width, height };
      const made = shapeOf(child.item, box, look, meter, frameId);
      shapes.set(child.item.id, made[0]);
      elements.push(...made);
      if (child.children.length) draw(child, center, made[0].id);
    }
    for (const edge of parent.edges) elements.push(...arrowOf(edge, shapes, local, look, meter, frameId));
  };
  draw(root, at, null);
  return elements;
}

/** Its shapes about a point: laid out in ranks, words in the shapes, arrows attached to them, groups as frames. */
export function flowOf(flow: Flow, at: Point, look: Style, meter: TextMeter): DrawingElement[] {
  if (!flow?.nodes?.length || flow.nodes.length > MOST_NODES || flow.groups.length > MOST_NODES || flow.links.length > MOST_LINKS) return [];
  let elements = drawn(flow, at, look, meter, 1);
  // A return arrow across a long chart can exceed the length the file will keep.
  for (const scale of [0.75, 0.5, 0.33, 0.16, 0.08, 0.04, 0.02, 0.01]) {
    if (elements.every(e => e.type !== 'arrow' || isDrawable(e))) break;
    elements = drawn(flow, at, { ...look, fontSize: look.fontSize * scale }, meter, Math.max(0.33, scale));
  }
  return [...withOrder(repaired(elements))];
}
