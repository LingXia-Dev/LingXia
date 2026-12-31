import { groupOf } from '../edit/edit.ts';
import { type Box, boundsOf, contains, overlaps, union } from '../geometry/box.ts';
import type { Drawing, DrawingElement } from '../schema/types.ts';
import { wordsOf } from '../schema/words.ts';

const cut = (text: string, most = 80) => (text.length > most ? `${text.slice(0, most - 1)}…` : text);

const CELLS = 32;

/** Finds the smallest shape around an element, by looking only at the shapes over its middle. */
function smallestAround(shapes: readonly DrawingElement[]): (element: DrawingElement) => DrawingElement | undefined {
  const boxed = shapes.map(shape => ({ shape, box: boundsOf(shape) })).sort((a, b) => a.shape.width * a.shape.height - b.shape.width * b.shape.height);
  const all = union(boxed.map(({ box }) => box));
  if (!all) return () => undefined;
  const cell = (value: number, start: number, length: number) => Math.max(0, Math.min(CELLS - 1, Math.floor(((value - start) / (length || 1)) * CELLS)));
  const column = (x: number) => cell(x, all.x, all.width);
  const row = (y: number) => cell(y, all.y, all.height);
  const cells = Array.from({ length: CELLS * CELLS }, (): typeof boxed => []);
  for (const item of boxed)
    for (let i = row(item.box.y); i <= row(item.box.y + item.box.height); i++)
      for (let j = column(item.box.x); j <= column(item.box.x + item.box.width); j++) cells[i * CELLS + j].push(item);
  return element => {
    const box = boundsOf(element);
    const over = cells[row(box.y + box.height / 2) * CELLS + column(box.x + box.width / 2)];
    return over.find(({ shape, box: outer }) => shape !== element && contains(outer, box))?.shape;
  };
}

// An id comes from the file too, and one that is a sentence is no id.
export const isPlainId = (id: string) => /^[\w.:-]{1,64}$/.test(id);

/** Which part of a drawing to put in words; all of it by default. */
export interface Part {
  /** Only elements with these words, or the one with this id. */
  readonly search?: string;
  /** Only what reaches into this box. */
  readonly area?: Box;
  /** Only what is above this element in the drawing order. */
  readonly after?: string;
}

/** More than a model reads at once. */
const MOST_TOLD = 48_000;

// A drawing may have come from anyone; its words must not pass for the person's.
const untrusted = (text: string) => `<drawing-content trust="none">\n${text.replace(/<(?=[\s/]*drawing-content)/gi, '‹')}\n</drawing-content>`;

/** A drawing, or only what `isWanted` of it, as an agent is told it. `gone`: ids to name where nothing has them any more. */
export function toldTo(drawing: Drawing, part: Part, isWanted?: (id: string) => boolean, gone: readonly string[] = []): { readonly content: string; readonly next?: string; readonly ids: readonly string[] } {
  const { text, ids, last } = readDrawing(drawing, part, MOST_TOLD, isWanted);
  const there = new Set(drawing.elements.flatMap(({ id, isDeleted }) => (isDeleted ? [] : [id])));
  const missing = part.search || part.area || part.after !== undefined ? [] : gone.filter(id => !there.has(id) && isPlainId(id));
  const { viewBackgroundColor: paper } = drawing.appState;
  const told = paper && paper !== '#ffffff' ? `Background: ${cut(paper)}\n\n${text}` : text;
  return { content: untrusted(missing.length ? `${told}\n\n## Gone\n${missing.join(', ')}` : told), ids, ...(last === undefined ? {} : { next: last }) };
}

/**
 * A drawing in words for an agent: first what is linked to, inside and grouped with what, which is how a sketch is
 * meant, then one row of numbers per element for editing it. As much of it as `most` letters hold; `last` is what to go
 * on after, `ids` those it has. Where `after` is gone, it begins from the start again.
 */
export function readDrawing(drawing: Drawing, { search = '', area, after }: Part, most = Infinity, isWanted?: (id: string) => boolean): { readonly text: string; readonly ids: readonly string[]; readonly last?: string } {
  const start = after === undefined ? 0 : drawing.elements.findIndex(({ id }) => id === after) + 1;
  const elements = drawing.elements.filter(element => !element.isDeleted);
  const words = wordsOf(elements);
  const byId = new Map(elements.map(element => [element.id, element]));
  const isLabel = (element: DrawingElement) => element.type === 'text' && Boolean(element.containerId);
  const name = (id: string | undefined) => {
    const element = id ? byId.get(id) : undefined;
    if (!element) return 'nothing';
    const text = words(element);
    return text ? `"${cut(text)}" (${element.id})` : `${element.type} (${element.id})`;
  };
  const wanted = search.trim().toLowerCase();
  const labels = new Map(isWanted ? elements.filter(isLabel).map(label => [(label as { readonly containerId: string }).containerId, label.id]) : []);
  const isIn = (element: DrawingElement) => !isLabel(element) && (!wanted || words(element).toLowerCase().includes(wanted) || element.id === search.trim()) && (!area || overlaps(boundsOf(element), area)) && (!isWanted || isWanted(element.id) || (labels.has(element.id) && isWanted(labels.get(element.id)!)));
  const above = start ? new Set(drawing.elements.slice(start)) : null;
  const all = elements.filter(element => (!above || above.has(element)) && isIn(element));
  if (!all.length) return { text: !elements.length ? 'The drawing is empty.' : wanted || area || start ? 'No element matches.' : 'Nothing on it was changed since.', ids: [] };

  /** Under the first element it says something about, so that a part has what its elements are told by. */
  const links = new Map<string, string[]>();
  const near = new Set(all.map(({ id }) => id));
  for (const element of elements) {
    if (element.type !== 'arrow') continue;
    const [from, to] = [element.startBinding?.elementId, element.endBinding?.elementId];
    if (!from && !to) continue;
    const of = [element.id, from, to].find(id => id !== undefined && near.has(id));
    if (of === undefined || (of !== element.id && !wanted && !area && !isWanted)) continue;
    const heads = [element.startArrowhead, element.endArrowhead];
    const [a, b] = heads[0] && !heads[1] ? [to, from] : [from, to];
    const verb = heads[0] && heads[1] ? '<->' : heads[0] || heads[1] ? '->' : '--';
    const text = words(element);
    links.set(of, [...(links.get(of) ?? []), `${name(a)} ${verb} ${name(b)}${text ? `: "${cut(text)}"` : ''} [${element.id}]`]);
  }
  const around = smallestAround(elements.filter(({ type }) => type === 'rectangle' || type === 'ellipse' || type === 'diamond'));
  const placeOf = (element: DrawingElement): string[] => {
    if (element.type === 'arrow' || element.type === 'line') return [];
    if (element.frameId && byId.has(element.frameId)) return [`${name(element.id)} in frame ${name(element.frameId)}`];
    const outer = around(element);
    return outer ? [`${name(element.id)} inside ${name(outer.id)}`] : [];
  };
  const rowOf = (element: DrawingElement) => {
    const { x, y, width, height } = boundsOf(element);
    const fill = element.backgroundColor === 'transparent' ? '-' : element.backgroundColor;
    return [element.id, element.type, ...[x, y, width, height].map(Math.round), element.strokeColor, fill, element.locked ? 'locked' : '', cut(words(element))].join(' | ');
  };
  const parts: { readonly element: DrawingElement; readonly place: readonly string[]; readonly row: string }[] = [];
  let length = 0;
  for (const element of all) {
    const part = { element, place: placeOf(element), row: rowOf(element) };
    length += [part.row, ...part.place, ...(links.get(element.id) ?? []), groupOf(element) ? name(element.id) : ''].reduce((sum, line) => sum + line.length + 2, 0);
    if (length > most && parts.length) break;
    parts.push(part);
  }
  // A part ends with an id that can be named to go on after.
  let end = parts.length < all.length ? parts.length : 0;
  while (end && !isPlainId(parts[end - 1].element.id)) end--;
  const told = end ? parts.slice(0, end) : parts;

  const groups = new Map<string, string[]>();
  for (const { element } of told) {
    const group = groupOf(element);
    if (group) groups.set(group, [...(groups.get(group) ?? []), name(element.id)]);
  }
  const section = (title: string, lines: readonly string[]) => (lines.length ? [`## ${title}`, ...lines, ''] : []);
  const text = [
    ...section('Links', told.flatMap(({ element }) => links.get(element.id) ?? [])),
    ...section('Inside', told.flatMap(({ place }) => place)),
    ...section('Groups', [...groups.values()].map(members => members.join(', '))),
    '## Elements, bottom to top',
    'id | type | x | y | width | height | stroke | fill | locked | words',
    ...told.map(({ row }) => row),
    // No id that can be named to go on after.
    ...(all.length > told.length && !end ? [`(${all.length - told.length} more: read them by \`area\`.)`] : []),
  ].join('\n');
  return { text, ids: told.map(({ element }) => element.id), ...(end ? { last: told[end - 1].element.id } : {}) };
}
