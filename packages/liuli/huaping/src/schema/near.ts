import type { Drawing, DrawingElement, TextElement } from './types.ts';

/** Finds elements, and what hangs on them, in one state of a drawing, so that a change looks only at what it is about. */
export interface Near {
  /** Whether references and order are known to agree. */
  readonly isKnown: boolean;
  /** By id, where each stands. May be shared with a later drawing that has more on top. */
  readonly places: Map<string, number>;
  /** -1 for one that is not there. */
  place(id: string): number;
  at(place: number): DrawingElement;
  find(id: string): DrawingElement | undefined;
  /** As `find`, without those that are deleted. */
  get(id: string): DrawingElement | undefined;
  /** The ids of the arrows and labels on an element. */
  on(id: string): readonly string[];
  /** The frames that are there, from the bottom up. */
  frames(): readonly DrawingElement[];
  /** Members of a group in drawing order. */
  inGroup(id: string): readonly DrawingElement[];
  /** What is in a frame. */
  inFrame(id: string): readonly DrawingElement[];
}

const isFrame = ({ type }: DrawingElement) => type === 'frame' || type === 'magicframe';
/** What an arrow or a label is on. */
export const holdersOf = (element: DrawingElement | undefined): string[] =>
  element?.type === 'arrow' ? [element.startBinding, element.endBinding].flatMap(end => (end ? [end.elementId] : [])) : element?.type === 'text' && element.containerId ? [element.containerId] : [];

const known = new WeakMap<readonly DrawingElement[], Near>();
export const placesOf = (elements: readonly { readonly id: string }[]) => {
  const places = new Map<string, number>();
  for (let i = 0; i < elements.length; i++) places.set(elements[i].id, i);
  return places;
};

function make(elements: readonly DrawingElement[], isKnown: boolean, places: Map<string, number>): Near {
  let frames: DrawingElement[] | null = null;
  let groups: Map<string, DrawingElement[]> | null = null;
  let framed: Map<string, DrawingElement[]> | null = null;
  let hanging: Map<string, string[]> | null = null;
  const put = <T>(to: Map<string, T[]>, key: string, value: T) => {
    const list = to.get(key);
    if (list) list.push(value);
    else to.set(key, [value]);
  };
  const near: Near = {
    isKnown,
    places,
    place(id) {
      const i = places.get(id);
      return i !== undefined && elements[i]?.id === id ? i : -1;
    },
    at: i => elements[i],
    find: id => elements[near.place(id)],
    get(id) {
      const element = near.find(id);
      return element?.isDeleted ? undefined : element;
    },
    on(id) {
      if (isKnown) return (near.find(id)?.boundElements ?? []).flatMap(bound => (holdersOf(near.get(bound.id)).includes(id) ? [bound.id] : []));
      if (!hanging) {
        hanging = new Map();
        for (const element of elements) if (!element.isDeleted) for (const holder of new Set(holdersOf(element))) put(hanging, holder, element.id);
      }
      return hanging.get(id) ?? [];
    },
    frames() {
      if (!frames) {
        frames = [];
        for (const element of elements) if (isFrame(element) && !element.isDeleted) frames.push(element);
      }
      return frames;
    },
    inGroup(id) {
      if (!groups) {
        groups = new Map();
        for (const element of elements) if (!element.isDeleted) for (const group of element.groupIds) put(groups, group, element);
      }
      return groups.get(id) ?? [];
    },
    inFrame(id) {
      if (!framed) {
        framed = new Map();
        for (const element of elements) if (element.frameId && !element.isDeleted) put(framed, element.frameId, element);
      }
      return framed.get(id) ?? [];
    },
  };
  return near;
}

const others = new WeakMap<readonly DrawingElement[], Near>();
export function nearIn({ elements }: Pick<Drawing, 'elements'>): Near {
  let near = known.get(elements) ?? others.get(elements);
  if (!near) others.set(elements, (near = make(elements, false, placesOf(elements))));
  return near;
}

/** Those of a drawing that are there among these ids, in drawing order. */
export function amongIn(drawing: Pick<Drawing, 'elements'>, ids: Iterable<string>): DrawingElement[] {
  const near = nearIn(drawing);
  const places = new Set<number>();
  for (const id of ids) if (near.get(id)) places.add(near.place(id));
  return [...places].sort((a, b) => a - b).map(near.at);
}

/** The words on an element that is not words itself. */
export function labelIn(drawing: Pick<Drawing, 'elements'>, id: string): TextElement | undefined {
  const near = nearIn(drawing);
  let label: TextElement | undefined;
  for (const each of near.on(id)) {
    const element = near.get(each);
    if (element?.type === 'text' && (!label || near.place(each) > near.place(label.id))) label = element;
  }
  return label;
}

/** Says that references and order agree in these elements. */
export function know(elements: readonly DrawingElement[], places: Map<string, number> = placesOf(elements)): void {
  if (!known.has(elements)) known.set(elements, make(elements, true, places));
}

/**
 * The drawing with only what a change of these elements is about, in its order: them, what is in frames among them,
 * the arrows and labels on them, what those are on, and all frames. The one on top is always there, for what goes over it.
 */
export function narrowed(drawing: Drawing, ids: Iterable<string>): Drawing {
  const { elements } = drawing;
  const near = nearIn(drawing);
  const all = new Set<string>();
  const wanted: string[] = [];
  const add = (id: string) => {
    if (all.has(id) || near.place(id) < 0) return;
    all.add(id);
    wanted.push(id);
  };
  for (const id of ids) add(id);
  // Grows while it is gone through.
  for (let i = 0; i < wanted.length; i++) {
    const element = near.find(wanted[i])!;
    if (isFrame(element)) for (const each of near.inFrame(element.id)) add(each.id);
    // Words may change the size of what they are on.
    if (element.type === 'text' && element.containerId) add(element.containerId);
    for (const each of near.on(element.id)) add(each);
    if (wanted.length * 2 > elements.length) return drawing;
  }
  const places = new Set(wanted.map(near.place));
  for (const id of wanted) for (const holder of holdersOf(near.find(id))) if (near.place(holder) >= 0) places.add(near.place(holder));
  for (const { id } of near.frames()) places.add(near.place(id));
  if (elements.length) places.add(elements.length - 1);
  return { ...drawing, elements: [...places].sort((a, b) => a - b).map(i => elements[i]) };
}
