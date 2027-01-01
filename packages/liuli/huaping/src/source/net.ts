import { boundsOf, overlaps } from '../geometry/box.ts';
import { type DrawingOp, KEPT, isSameValue } from '../schema/ops.ts';
import type { Drawing, DrawingElement, Problem } from '../schema/types.ts';
import { type Hiding, type Sight, hidingOf, isFull, sightOf } from './sight.ts';
import type { Origin } from './types.ts';

/**
 * A net under undo, redo, late changes and accepted suggestions. It looks at the drawing before and after, knows nothing
 * of how the one became the other, and finds what somebody put there that would be gone, hidden or there twice.
 */

/** What a person or an agent puts in an element and nobody could make again: `kind` stands for the element itself, `start`, `end` and `on` for what it is attached to. */
export type Name = 'kind' | 'words' | 'link' | 'picture' | 'start' | 'end' | 'on' | 'data';
export type Pieces = Readonly<Partial<Record<Name, string>>>;
const NAMES: readonly Name[] = ['kind', 'words', 'link', 'picture', 'start', 'end', 'on', 'data'];
const TIES: ReadonlySet<Name> = new Set<Name>(['start', 'end', 'on']);

/** What a change put in and took out, by element: only those it changed, without the ones that were or are not there. */
export interface Change {
  readonly was: ReadonlyMap<string, Pieces>;
  readonly is: ReadonlyMap<string, Pieces>;
  /** What could not be seen before it. */
  readonly hidden: readonly string[];
  /** What it changed or took off although it was locked. */
  readonly locked: readonly string[];
  /** What cannot be seen any more after it, by a look that somebody chose, and what that held. */
  readonly hides: ReadonlyMap<string, Pieces>;
}

function piecesOf(element: DrawingElement, { files }: Drawing): Pieces {
  const words = element.type === 'text' ? element.originalText : element.type === 'frame' || element.type === 'magicframe' ? (element.name ?? '') : '';
  const picture = element.type === 'image' && element.fileId && files[element.fileId] ? element.fileId : '';
  const [start, end] = element.type === 'arrow' ? [element.startBinding?.elementId, element.endBinding?.elementId] : [];
  return {
    kind: element.type,
    ...(words.trim() ? { words } : {}),
    ...(element.link ? { link: element.link } : {}),
    ...(picture ? { picture } : {}),
    ...(start ? { start } : {}),
    ...(end ? { end } : {}),
    ...(element.type === 'text' && element.containerId ? { on: element.containerId } : {}),
    ...(element.customData && Object.keys(element.customData).length ? { data: JSON.stringify(element.customData) } : {}),
  };
}

/** Whether both hold the very same pieces, as after a move: thousands may move with every step of a hand. */
function isSameInside(a: DrawingElement, b: DrawingElement): boolean {
  const [one, two] = [a, b] as unknown as Readonly<Record<string, any>>[];
  return a.type === b.type && one.originalText === two.originalText && one.name === two.name && a.link === b.link && one.fileId === two.fileId && a.customData === b.customData
    && one.containerId === two.containerId && one.startBinding?.elementId === two.startBinding?.elementId && one.endBinding?.elementId === two.endBinding?.elementId;
}

/** An element as it was and as it is; null where there is or was none. */
type Pair = readonly [was: DrawingElement | null, is: DrawingElement | null];
/** The elements that are not the same object in both. */
function pairsOf({ elements: a }: Drawing, { elements: b }: Drawing): Map<string, Pair> {
  const [old, now] = [new Map<string, DrawingElement>(), new Map<string, DrawingElement>()];
  // Something taken out or put in moves all above it, which is the same from the top down.
  let [from, i, j] = [0, a.length, b.length];
  while (from < i && from < j && a[from] === b[from]) from++;
  while (i > from && j > from && a[i - 1] === b[j - 1]) [i, j] = [i - 1, j - 1];
  for (let at = from; at < Math.max(i, j); at++) {
    const [was, is] = [at < i ? a[at] : undefined, at < j ? b[at] : undefined];
    if (was === is) continue;
    if (was && !was.isDeleted) old.set(was.id, was);
    if (is && !is.isDeleted) now.set(is.id, is);
  }
  const pairs = new Map<string, Pair>();
  for (const [id, element] of old) if (now.get(id) !== element) pairs.set(id, [element, now.get(id) ?? null]);
  for (const [id, element] of now) if (!old.has(id)) pairs.set(id, [null, element]);
  return pairs;
}

/** The elements that are not alike in both, and those that only one of them has. */
export const changedIn = (before: Drawing, after: Drawing): string[] => {
  const isAlike = (a: DrawingElement, b: DrawingElement) => {
    const [was, is] = [a, b] as unknown as Readonly<Record<string, unknown>>[];
    return Object.keys({ ...was, ...is }).every(key => KEPT.has(key) || isSameValue(was[key] ?? null, is[key] ?? null));
  };
  return [...pairsOf(before, after)].filter(([, [was, is]]) => !was || !is || !isAlike(was, is)).map(([id]) => id);
};

/** What an element is attached to, or in. */
export const attachedTo = (element: object | undefined): string[] => {
  const { startBinding, endBinding, containerId, frameId } = (element ?? {}) as { readonly startBinding?: { readonly elementId?: string } | null; readonly endBinding?: { readonly elementId?: string } | null; readonly containerId?: string | null; readonly frameId?: string | null };
  return [startBinding?.elementId, endBinding?.elementId, containerId, frameId].filter(id => typeof id === 'string');
};

/** More that is painted full than this is not looked at one by one. */
const MOST_FILLS = 24;
/** Those, and what a change to them may hide or show: what is in a frame that changed, all labels on one shape, and what is over or under a full one. */
function lookedAt(changed: ReadonlySet<string>, sight: Sight, isRepainted: boolean): Set<string> {
  const { find, labelsOn } = sight;
  const all = new Set(changed);
  const fills = [...changed].flatMap(id => find.get(id) ?? []).filter(isFull).map(boundsOf);
  if (isRepainted || fills.length) for (const [id, element] of find) if (!all.has(id) && (isRepainted || fills.length > MOST_FILLS || fills.some(each => overlaps(each, boundsOf(element))))) all.add(id);
  const isFrameChanged = [...all].some(id => ['frame', 'magicframe'].includes(find.get(id)?.type ?? ''));
  if (isFrameChanged) for (const { id, frameId } of find.values()) if (frameId && changed.has(frameId)) all.add(id);
  for (const id of changed) {
    const element = find.get(id);
    for (const label of labelsOn(element?.type === 'text' && element.containerId ? element.containerId : id)) all.add(label.id);
  }
  return all;
}

/** Whether somebody made it look so, as nothing that went wrong does. */
const isByLook = (hiding: Hiding | null) => hiding === 'own' || hiding === 'around';

export function changeOf(before: Drawing, after: Drawing): Change {
  const [a, b] = [sightOf(before), sightOf(after)];
  const was = new Map<string, Pieces>();
  const is = new Map<string, Pieces>();
  const locked: string[] = [];
  const pairs = pairsOf(before, after);
  for (const [id, [old, now]] of pairs) {
    if (old?.locked) locked.push(id);
    if (old && now && isSameInside(old, now)) continue;
    if (old) was.set(id, piecesOf(old, before));
    if (now) is.set(id, piecesOf(now, after));
  }
  const ids = new Set(pairs.keys());
  const looked = lookedAt(ids, a, a.paper !== b.paper);
  for (const id of lookedAt(ids, b, false)) looked.add(id);
  const hidden = [...looked].filter(id => a.find.has(id) && hidingOf(a.find.get(id)!, a));
  const hides = new Map<string, Pieces>();
  for (const id of looked) {
    const [old, now] = [a.find.get(id), b.find.get(id)];
    if (old && now && isByLook(hidingOf(now, b)) && !isByLook(hidingOf(old, a))) hides.set(id, piecesOf(old, before));
  }
  return { was, is, hidden, locked, hides };
}

/** What a change may take away, and what it has to bring. */
export interface Rights {
  /** Whether it may take this from an element. */
  mayGo(id: string, name: Name, value: string): boolean;
  /** What was hidden before the step that is taken back, and so may be again. */
  readonly hidden: ReadonlySet<string>;
  /** Whether it may give an element that holds this by now a look, or something around it, that hides it: its author saw all of it, and did so. */
  mayHide?(id: string, holds: Pieces, frameId: string | null, how: Hiding): boolean;
  /** What it brings, by element. */
  readonly brings: ReadonlyMap<string, Pieces>;
  /** Elements that are to go. */
  readonly drops?: readonly string[];
  /** Words it put on an element itself and is to take away again. */
  readonly takes?: ReadonlyMap<string, string>;
  /** What an element said when the step was done: only while it still does may it go back on a shape. */
  readonly said?: ReadonlyMap<string, string | undefined>;
}

const only = (pieces: Pieces | undefined, isKept: (name: Name) => boolean): Pieces => Object.fromEntries(NAMES.filter(name => pieces?.[name] !== undefined && isKept(name)).map(name => [name, pieces![name]]));

/** What a step may take away that takes others back: only what those wrote, as far as it still says that. */
export function takingBack(changes: readonly Change[]): Rights {
  const steps = new Map<string, Map<Name, { was?: string; is?: string }>>();
  for (const { was, is } of changes)
    for (const id of new Set([...was.keys(), ...is.keys()]))
      for (const name of NAMES) {
        const [from, to] = [was.get(id)?.[name], is.get(id)?.[name]];
        const own = steps.get(id) ?? new Map<Name, { was?: string; is?: string }>();
        const last = own.get(name);
        if (from === to && !last) continue;
        // Somebody wrote in between: the step is taken back to what that one wrote.
        own.set(name, last && last.is === from ? { was: last.was, is: to } : { was: from, is: to });
        steps.set(id, own);
      }
  const brings = new Map([...steps].map(([id, own]) => [id, Object.fromEntries([...own].flatMap(([name, { was, is }]) => (was !== undefined && was !== is ? [[name, was]] : []))) as Pieces] as const).filter(([, pieces]) => Object.keys(pieces).length));
  return {
    mayGo: (id, name, value) => {
      const own = steps.get(id)?.get(name);
      return own !== undefined && own.is === value && own.was !== value;
    },
    hidden: new Set(changes.flatMap(({ hidden }) => hidden)),
    brings,
    drops: [...steps].filter(([, own]) => own.get('kind')?.is !== undefined && own.get('kind')!.was === undefined).map(([id]) => id),
    takes: new Map([...steps].flatMap(([id, own]) => {
      const words = own.get('words');
      return words?.is !== undefined && words.is !== words.was ? [[id, words.is] as const] : [];
    })),
    said: new Map(changes.flatMap(({ is }) => [...is].map(([id, { words }]) => [id, words] as const))),
  };
}

/** What an accepted suggestion may take away: what its author saw and changed. `isPart`: whether an element is in the part that is taken. */
export const asSuggested = ({ was, is, hides }: Change, isPart: (id: string) => boolean = () => true): Rights => ({
  mayGo: (id, name, value) => (isPart(id) || (TIES.has(name) && isPart(value))) && was.get(id)?.[name] === value && is.get(id)?.[name] !== value,
  hidden: new Set(),
  mayHide: (id, holds) => {
    const saw = hides.get(id);
    return saw !== undefined && NAMES.every(name => TIES.has(name) || saw[name] === holds[name] || is.get(id)?.[name] === holds[name]);
  },
  brings: new Map([...is].filter(([id]) => isPart(id)).map(([id, pieces]) => [id, only(pieces, name => was.get(id)?.[name] !== pieces[name])] as const).filter(([, pieces]) => Object.keys(pieces).length)),
});

const FIELDS: Readonly<Record<string, Name>> = { originalText: 'words', text: 'words', name: 'words', link: 'link', fileId: 'picture', startBinding: 'start', endBinding: 'end', containerId: 'on', customData: 'data', type: 'kind' };
const fieldsOf = (name: Name) => Object.keys(FIELDS).filter(key => FIELDS[key] === name);

/** What can leave nothing of an element to be seen. */
const LOOKS = ['opacity', 'strokeColor', 'backgroundColor', 'fontSize', 'width', 'height'];

/** What ops may take away that were made for the drawing as somebody saw it: what they name, unless it was written since. */
export function asWritten(ops: readonly DrawingOp[], isUnseen: (id: string, name: Name, value: string) => boolean): Rights {
  const gone = new Set<string>();
  const set = new Set<string>();
  const faded = new Set<string>();
  const brings = new Map<string, Pieces>();
  const bring = (id: string, words: unknown) => {
    if (typeof words === 'string' && words.trim()) brings.set(id, { words });
  };
  for (const op of ops)
    if (op.op === 'delete') for (const id of op.ids) gone.add(id);
    else if (op.op === 'update') {
      for (const key of Object.keys(op.set)) if (FIELDS[key]) set.add(`${op.id} ${FIELDS[key]}`);
      if (LOOKS.some(key => key in op.set)) faded.add(op.id);
      bring(op.id, op.set.originalText ?? op.set.name);
    } else if (op.op === 'add') for (const element of op.elements) bring(element.id, element.type === 'text' ? element.originalText : 'name' in element ? element.name : '');
  for (const id of gone) brings.delete(id);
  return {
    mayGo: (id, name, value) => (gone.has(id) || set.has(`${id} ${name}`) || (TIES.has(name) && gone.has(value))) && !isUnseen(id, name, value),
    hidden: new Set(),
    // What they see go behind what they move is theirs to see to.
    mayHide: (id, holds, frameId, how) => how === 'around' || (faded.has(id) || (frameId !== null && faded.has(frameId))) && NAMES.every(name => holds[name] === undefined || TIES.has(name) || !isUnseen(id, name, holds[name])),
    brings,
  };
}

/** Something that would be lost, and what to leave alone so that it is not. */
export interface Harm {
  readonly what: 'gone' | 'hidden' | 'twice';
  readonly id: string;
  readonly name: Name;
  readonly value: string;
  readonly keep: readonly { readonly id: string; /** Only this of it; all of it without. */ readonly name?: Name }[];
}

/** What a change would lose that it has no right to take. */
export function harmOf(before: Drawing, after: Drawing, { mayGo, hidden, mayHide, brings, takes, said }: Rights): Harm[] {
  const pairs = pairsOf(before, after);
  const [a, b] = [sightOf(before), sightOf(after)];
  const harms: Harm[] = [];
  /** Words that may go, and went. */
  const dropped: string[] = [];
  const wordsOf = (element: DrawingElement | null) => (element ? piecesOf(element, before).words : undefined);
  const saysIn = ({ find }: Sight, id: string) => wordsOf(find.get(id) ?? null);
  // Words may move to an element of their own when others go where they were: by element, since others may say the same.
  const arrived = new Map<string, string[]>();
  for (const [id, [was, is]] of pairs) {
    const words = wordsOf(is);
    if (words !== undefined && words !== wordsOf(was) && !hidingOf(is!, b)) arrived.set(words, [...(arrived.get(words) ?? []), id]);
  }
  /** Where something with these words went, once for each that went. */
  const leave = (words: string) => arrived.get(words)?.shift();
  // What the change itself brings is nothing that moved, though it may have come under another id.
  const brought = new Set<string>();
  for (const [id, { words }] of brings) {
    const ids = words === undefined ? undefined : arrived.get(words);
    // Where its own id was taken by then, it is there under another.
    const own = ids?.find(each => each === id) ?? ids?.find(each => !a.find.has(each) && (each.startsWith(`${id}-`) || saysIn(b, id) !== words));
    if (own === undefined) continue;
    ids!.splice(ids!.indexOf(own), 1);
    brought.add(words!);
  }
  for (const [id, [was, is]] of pairs) {
    if (!was) continue;
    if (!is)
      for (const bound of was.boundElements ?? []) {
        const left = pairs.has(bound.id) ? undefined : b.find.get(bound.id);
        const now: Pieces = left ? piecesOf(left, after) : {};
        const name = (['start', 'end', 'on'] as const).find(each => now[each] === id);
        if (name) harms.push({ what: 'gone', id: bound.id, name, value: id, keep: [{ id }] });
      }
    if (is && isSameInside(was, is)) continue;
    const [old, now]: Pieces[] = [piecesOf(was, before), is ? piecesOf(is, after) : {}];
    if (now.on && !old.on && said?.has(id) && said.get(id) !== old.words) harms.push({ what: 'gone', id, name: 'words', value: old.words ?? '', keep: [{ id, name: 'on' }] });
    for (const name of NAMES) {
      const value = old[name];
      // Words that come off their shape are still there to be read.
      if (value === undefined || name === 'on' || now[name] === value) continue;
      if (mayGo(id, name, value)) {
        if (name === 'words') dropped.push(value);
        continue;
      }
      if (name === 'words' && leave(value) !== undefined) continue;
      const labels = (of: string) => a.labelsOn(of).map(label => ({ id: label.id }));
      const isTargetGone = TIES.has(name) && a.find.has(value) && !b.find.has(value);
      harms.push({ what: 'gone', id, name, value, keep: isTargetGone ? [{ id }, { id: value }, ...labels(value)] : name === 'link' || name === 'data' || name === 'picture' ? [{ id, ...(is ? { name } : {}) }, ...(is ? [] : labels(id))] : [{ id }, ...labels(id)] });
    }
  }
  if (before.files !== after.files)
    for (const element of after.elements)
      if (element.type === 'image' && !element.isDeleted && element.fileId && before.files[element.fileId] && !after.files[element.fileId]) harms.push({ what: 'gone', id: element.id, name: 'picture', value: element.fileId, keep: [] });
  const looked = lookedAt(new Set(pairs.keys()), b, a.paper !== b.paper);
  for (const id of lookedAt(new Set(pairs.keys()), a, false)) looked.add(id);
  for (const id of looked) {
    const [was, is] = [a.find.get(id), b.find.get(id)];
    const how = is && !hidden.has(id) ? hidingOf(is, b) : null;
    if (!is || !how || (was && hidingOf(was, a)) || (isByLook(how) && mayHide?.(id, piecesOf(is, after), is.frameId, how))) continue;
    harms.push({ what: 'hidden', id, name: is.type === 'text' ? 'words' : 'kind', value: is.type === 'text' ? is.originalText : is.type, keep: [{ id }, ...(is.frameId ? [{ id: is.frameId }] : [])] });
  }
  const twice = (id: string, value: string) => harms.push({ what: 'twice', id, name: 'words', value, keep: [] });
  // Those that may go come last: where only one of two went on, it is the one that may not.
  for (const words of dropped) leave(words);
  // What nothing left a place for is a second one of what is still there.
  for (const [words, ids] of arrived) for (const id of ids) if (after.elements.some(each => each.id !== id && !each.isDeleted && a.find.has(each.id) && wordsOf(each) === words)) twice(id, words);
  // Words that go back to where they were have to be gone from where they went, unless something else is written there by now.
  for (const [id, words] of takes ?? []) if (brought.has(words) && saysIn(a, id) === words && saysIn(b, id) === words) twice(id, words);
  return harms;
}

/** What a change was to bring and did not, or to take off and left. What comes back beside something with its id has another. */
export function missingFrom(before: Drawing, after: Drawing, { brings, drops = [] }: Pick<Rights, 'brings' | 'drops'>, names: readonly Name[] = NAMES): { readonly id: string; readonly name: Name }[] {
  const { find } = sightOf(after);
  const old = new Set(before.elements.filter(({ isDeleted }) => !isDeleted).map(({ id }) => id));
  const fresh = new Set([...find.keys()].filter(id => !old.has(id)));
  const missing: { readonly id: string; readonly name: Name }[] = drops.filter(id => find.has(id)).map(id => ({ id, name: 'kind' }));
  for (const [id, pieces] of brings) {
    const wanted = names.filter(name => pieces[name] !== undefined);
    const element = find.get(id);
    const own: Pieces = element ? piecesOf(element, after) : {};
    const lost = wanted.filter(name => own[name] !== pieces[name]);
    if (!lost.length) continue;
    const other = [...fresh].find(each => {
      const theirs = piecesOf(find.get(each)!, after);
      return each !== id && wanted.every(name => TIES.has(name) || theirs[name] === pieces[name]);
    });
    if (other !== undefined) fresh.delete(other);
    else missing.push(...lost.map(name => ({ id, name })));
  }
  return missing;
}

/** The ops without what is to be left alone; null when they have nothing to do with it. */
export function sparing(ops: readonly DrawingOp[], kept: Harm['keep']): DrawingOp[] | null {
  const whole = new Set(kept.flatMap(({ id, name }) => (name ? [] : [id])));
  const parts = new Map<string, Set<string>>();
  for (const { id, name } of kept) if (name) parts.set(id, new Set([...(parts.get(id) ?? []), ...fieldsOf(name)]));
  let isLess = false;
  const left = ops.flatMap((op): DrawingOp[] => {
    if (op.op === 'delete' || op.op === 'reorder') {
      const ids = op.ids.filter(id => !whole.has(id) && !(op.op === 'delete' && parts.has(id)));
      if (ids.length === op.ids.length) return [op];
      isLess = true;
      return ids.length ? [{ ...op, ids }] : [];
    }
    if (op.op !== 'update') return [op];
    const fields = parts.get(op.id);
    const set = whole.has(op.id) ? {} : Object.fromEntries(Object.entries(op.set).filter(([key]) => !fields?.has(key)));
    if (Object.keys(set).length === Object.keys(op.set).length) return [op];
    isLess = true;
    return Object.keys(set).length ? [{ ...op, set }] : [];
  });
  return isLess ? left : null;
}

const CALLED: Readonly<Record<Name, string>> = { kind: 'the element', words: 'the words', link: 'the link', picture: 'the picture', start: 'the start of the arrow', end: 'the end of the arrow', on: 'the shape', data: 'the data' };
/** The problem to tell: whose work it is, when that is known. */
export function othersWork({ id, name }: Pick<Harm, 'id' | 'name'>, by: Origin | undefined): Problem {
  const who = by?.label ?? by?.id;
  return {
    code: 'OTHERS_WORK',
    message: `This would take away or hide what ${who ? `"${who}"` : 'another change'} put there, or could not all be done because of it: ${CALLED[name]} of "${id}".`,
    elementId: id,
    ...(by?.kind === 'agent' && by.label ? { by: by.label } : {}),
  };
}
