import { type Aim, withAims } from '../edit/aim.ts';
import { connected } from '../edit/connect.ts';
import type { FontRole } from '../schema/defaults.ts';
import { DEFAULT_STYLE, type ShapeType, type Style, isColor, newShape, newText } from '../edit/create.ts';
import { type OrderMove, addOps, frameAround, groupOps, moveOps, orderOps, replaceOps, resizeOps, styleOps, takenOffOps, textOps, turnOps, ungroupOps } from '../edit/edit.ts';
import { type NewEnd, globalPoints, isBindable } from '../geometry/binding.ts';
import { boundsOf, boxOf, grown, middleOf, union } from '../geometry/box.ts';
import { ARROW_SIDES, type ArrowSide } from '../geometry/route.ts';
import { laidOut, roughMeter } from '../geometry/text.ts';
import { canHoldText, isKnownElement } from '../schema/defaults.ts';
import { type DrawingOp, applyOps } from '../schema/ops.ts';
import type { ArrowElement, Drawing, DrawingElement, FillStyle, Problem, StrokeStyle } from '../schema/types.ts';
import { lockedForAgents } from './locks.ts';
import { type Side, SIDES, placeAnywhere, placeBeside, usualSize } from '../geometry/place.ts';

type Fields = Readonly<Record<string, unknown>>;

/** How an edit makes things look. Colors are hex or `transparent`, as on a light page. */
export interface EditStyle {
  readonly strokeColor?: string;
  readonly textColor?: string;
  readonly backgroundColor?: string;
  readonly fillStyle?: FillStyle;
  readonly strokeWidth?: 1 | 2 | 4;
  readonly strokeStyle?: StrokeStyle;
  /** 0 neat, 1 hand-drawn, 2 loose. */
  readonly roughness?: 0 | 1 | 2;
  /** 0 to 100. */
  readonly opacity?: number;
  /** 8 to 200. */
  readonly fontSize?: number;
  /** Of its words. */
  readonly fontFamily?: FontRole;
}

/** Beside or inside an element, clear of the others. */
export interface EditPlace {
  readonly side: Side;
  readonly of: string;
  /** The room between the two, or to the edge inside. An arrow with a word or two on it fits when it is left out. */
  readonly gap?: number;
}

/** Where a thing is and how large, in the drawing's own units. */
export interface EditBox {
  readonly x?: number;
  readonly y?: number;
  readonly width?: number;
  readonly height?: number;
}

/** Adds a shape or a text. */
export interface AddEdit extends EditStyle, EditBox {
  readonly do: 'add';
  readonly type: ShapeType | 'text';
  /** A name for later edits of the same call. */
  readonly as?: string;
  /** Its label, a frame's name, or what a text says. */
  readonly text?: string;
  /** Beside something, instead of `x` and `y`. A frame without a size grows with what the same edits place in it, or beside what is in it. */
  readonly place?: EditPlace;
  /** Of a frame, instead of a place and a size: what it goes around. */
  readonly around?: readonly string[];
  /** An address it opens. */
  readonly link?: string;
}

/** An arrow attached to two elements. */
export interface ConnectEdit extends Omit<EditStyle, 'backgroundColor' | 'fillStyle'> {
  readonly do: 'connect';
  readonly from: string;
  readonly to: string;
  /** The side of `from` it leaves by. Without it, the one nearest the other end. */
  readonly fromSide?: ArrowSide;
  /** The side of `to` it arrives at. Without it, the one nearest the other end. */
  readonly toSide?: ArrowSide;
  readonly as?: string;
  readonly text?: string;
  /** @default 'end' */
  readonly heads?: 'end' | 'start' | 'both' | 'none';
  /** Right angles instead of a straight line. Left out, only where a straight line would run through something. */
  readonly elbowed?: boolean;
  /** An address it opens. */
  readonly link?: string;
}

/** Changes one element: its words, place, size, angle or look. */
export interface UpdateEdit extends Omit<EditStyle, 'textColor'>, EditBox {
  /** Null makes a label follow the outline again. */
  readonly textColor?: string | null;
  readonly do: 'update';
  readonly id: string;
  /** Empty removes a label. */
  readonly text?: string;
  /** Degrees, clockwise. */
  readonly angle?: number;
  /** An address it opens; empty takes it away. */
  readonly link?: string;
  /** Of an arrow: what an end is attached to from now on. An end left out stays where it is. */
  readonly from?: string;
  readonly to?: string;
  readonly fromSide?: ArrowSide;
  readonly toSide?: ArrowSide;
}

/** Moves elements together, by a distance or beside another. */
export interface MoveEdit {
  readonly do: 'move';
  readonly ids: readonly string[];
  readonly dx?: number;
  readonly dy?: number;
  readonly place?: EditPlace;
}

/** Removes elements, or puts them in a group or out of it. */
export interface PickedEdit {
  readonly do: 'delete' | 'group' | 'ungroup';
  readonly ids: readonly string[];
}

/** Moves elements up or down in the drawing order. */
export interface OrderEdit {
  readonly do: 'order';
  readonly ids: readonly string[];
  readonly to: OrderMove;
}

/** One edit as `huaping_edit` takes it. An id is one from the drawing, or a name that an earlier edit gave with `as`. */
export type HuapingEdit = AddEdit | ConnectEdit | UpdateEdit | MoveEdit | PickedEdit | OrderEdit;

const SHAPES: ReadonlySet<string> = new Set<ShapeType>(['rectangle', 'diamond', 'ellipse', 'stickynote', 'frame']);
const HEADS: ReadonlySet<unknown> = new Set(['end', 'start', 'both', 'none']);
const ORDERS: ReadonlySet<string> = new Set<OrderMove>(['front', 'forward', 'backward', 'back']);
const FURTHEST = 1_000_000;
const MOST_LINK = 2_000;
/** Between the edge of a frame and what it holds. */
const FRAME_ROOM = 24;

const oneOf = (...values: readonly unknown[]) => ({ enum: values });
const color = { type: 'string', description: 'Hex or transparent. Give the light-page color; a dark page maps it itself.' };
const style = {
  strokeColor: color, backgroundColor: color,
  textColor: { ...color, description: 'Hex or transparent. Labels follow the outline and turn light on dark fills unless set here. On standalone text this wins over strokeColor.' },
  fillStyle: oneOf('solid', 'hachure', 'cross-hatch', 'zigzag'),
  strokeWidth: oneOf(1, 2, 4),
  strokeStyle: oneOf('solid', 'dashed', 'dotted'),
  roughness: { ...oneOf(0, 1, 2), description: '0 neat, 1 hand-drawn, 2 loose.' },
  opacity: { type: 'number', minimum: 0, maximum: 100 },
  fontSize: { type: 'number', minimum: 8, maximum: 200 },
  fontFamily: { ...oneOf('hand', 'sans', 'code'), description: 'Of its words.' },
};
const { backgroundColor: _fill, fillStyle: _fillStyle, ...lineStyle } = style;
const sideOf = (name: string) => ({ ...oneOf(...ARROW_SIDES), description: `Side of "${name}" to attach to; the nearest when left out.` });
const id = { type: 'string' };
const link = { type: 'string', maxLength: MOST_LINK, description: 'An address it opens.' };
const ids = { type: 'array', items: id, minItems: 1 };
const place = {
  type: 'object',
  description: 'Beside or inside an element, clear of the others. Prefer it to coordinates.',
  required: ['side', 'of'],
  properties: { side: oneOf(...SIDES), of: id, gap: { type: 'number', minimum: 0, description: 'Room between the two; leave it out unless an arrow between them says more than two words.' } },
};
type EditNamed<N> = HuapingEdit extends infer E ? (E extends { readonly do: infer D } ? (N extends D ? E : never) : never) : never;
/** The schema of one edit, with a property for every field its type has. */
const edit = <N extends HuapingEdit['do']>(name: N, required: readonly string[], properties: Readonly<Record<Exclude<keyof EditNamed<N>, 'do'>, unknown>>, description: string) => ({
  type: 'object', description, required: ['do', ...required], additionalProperties: false, properties: { do: { const: name }, ...properties },
});

/** JSON Schema of one edit an agent asks for. */
export const EDIT_SCHEMA = {
  oneOf: [
    edit('add', ['type'], {
      type: oneOf(...SHAPES, 'text'),
      as: { type: 'string', description: 'A name of your own for later edits in this call to use as its id.' },
      text: { type: 'string', description: 'Its label; a frame’s name; what a text says.' },
      x: { type: 'number' }, y: { type: 'number' }, width: { type: 'number', exclusiveMinimum: 0 }, height: { type: 'number', exclusiveMinimum: 0 },
      place, around: { ...ids, description: 'Frame only, instead of a place and a size: the elements it goes around.' }, link, ...style,
    }, 'Adds a shape or text. A frame without a size grows with what the same call places in it, or beside what is in it.'),
    edit('connect', ['from', 'to'], {
      from: id, to: id, fromSide: sideOf('from'), toSide: sideOf('to'), as: { type: 'string' }, text: { type: 'string' },
      heads: { ...oneOf('end', 'start', 'both', 'none'), description: 'Default end.' },
      elbowed: { type: 'boolean', description: 'Right angles instead of a straight line. Left out: only where a straight line would run through something. Keeps clear of what is there already, so connect last.' }, link, ...lineStyle,
    }, 'Draws an arrow that stays attached to both elements.'),
    edit('update', ['id'], {
      id,
      text: { type: 'string', description: 'Empty removes a label.' },
      x: { type: 'number' }, y: { type: 'number' }, width: { type: 'number', exclusiveMinimum: 0 }, height: { type: 'number', exclusiveMinimum: 0 },
      angle: { type: 'number', description: 'Degrees, clockwise.' }, link: { ...link, description: 'An address it opens; empty takes it away.' },
      from: { ...id, description: 'Of an arrow: attaches its start here.' }, to: { ...id, description: 'Of an arrow: attaches its end here.' }, fromSide: sideOf('from'), toSide: sideOf('to'), ...style,
      textColor: { type: ['string', 'null'], description: 'Hex or transparent. Null makes a label follow the outline again.' },
    }, 'Changes one element; of an arrow also what it is attached to.'),
    edit('move', ['ids'], { ids, dx: { type: 'number' }, dy: { type: 'number' }, place }, 'Moves elements together; arrows and labels follow.'),
    edit('delete', ['ids'], { ids }, 'Removes elements with their labels.'),
    edit('group', ['ids'], { ids }, 'Groups elements.'),
    edit('ungroup', ['ids'], { ids }, 'Takes their outermost group apart.'),
    edit('order', ['ids', 'to'], { ids, to: oneOf(...ORDERS) }, 'Moves elements up or down in the drawing order.'),
  ],
};

class Refused extends Error {
  readonly problem: Problem;

  constructor(problem: Problem) {
    super(problem.message);
    this.problem = problem;
  }
}

/** A type comes from the file, and one nobody knows may be a sentence. */
const kindOf = (element: DrawingElement) => (isKnownElement(element) ? `a ${element.type}` : 'an element of an unknown type');

const refuse = (message: string): never => {
  throw new Refused({ code: 'BAD_OP', message });
};

function styleFrom(edit: Fields): Record<string, unknown> {
  const set: Record<string, unknown> = {};
  for (const [key, rule] of Object.entries(style) as [string, { enum?: readonly unknown[]; minimum?: number; maximum?: number }][]) {
    const value = edit[key];
    if (value === undefined || (edit.do === 'update' && key === 'textColor' && value === null)) continue;
    const isRight = rule.enum
      ? rule.enum.includes(value)
      : rule.minimum !== undefined && rule.maximum !== undefined
        ? typeof value === 'number' && value >= rule.minimum && value <= rule.maximum
        : isColor(value);
    if (!isRight) refuse(`"${key}" cannot be ${JSON.stringify(value)}; it is ${rule.enum ? `one of ${rule.enum.join(', ')}` : rule.minimum !== undefined ? `a number from ${rule.minimum} to ${rule.maximum}` : 'hex, such as "#1971c2", or "transparent"'}.`);
    set[key] = value;
  }
  return set;
}

function numberIn(edit: Fields, key: string): number | undefined {
  const value = edit[key];
  if (value === undefined) return undefined;
  if (typeof value !== 'number' || !Number.isFinite(value) || Math.abs(value) > FURTHEST) return refuse(`"${key}" must be a number within a million of 0.`);
  return value;
}

function sizeIn(edit: Fields, key: 'width' | 'height'): number | undefined {
  const value = numberIn(edit, key);
  return value !== undefined && value <= 0 ? refuse(`"${key}" must be above 0.`) : value;
}

function linkIn(edit: Fields): string | undefined {
  const value = wordIn(edit, 'link')?.trim();
  return value !== undefined && value.length > MOST_LINK ? refuse(`"link" must be at most ${MOST_LINK} characters.`) : value;
}

const wordIn = (edit: Fields, key: string) => (edit[key] === undefined ? undefined : typeof edit[key] === 'string' ? (edit[key] as string) : refuse(`"${key}" must be text.`));

const FIELDS = new Map(EDIT_SCHEMA.oneOf.map(({ properties }) => [(properties.do as { const: string }).const, Object.keys(properties)]));
/** What agents often write instead, by the name it has here. */
const MEANT: Readonly<Record<string, string>> = {
  startSide: 'fromSide', endSide: 'toSide', sourceSide: 'fromSide', targetSide: 'toSide',
  label: 'text', name: 'text', content: 'text', title: 'text', id: 'as', color: 'strokeColor', stroke: 'strokeColor', fill: 'backgroundColor', background: 'backgroundColor',
  font: 'fontFamily', url: 'link', href: 'link', source: 'from', target: 'to', start: 'from', end: 'to', arrowheads: 'heads', rotation: 'angle', w: 'width', h: 'height',
};

/** The edit that one without `do` most likely is, by what else it says. */
function likely(edit: Fields): HuapingEdit['do'] | null {
  if (Array.isArray(edit.ids)) return ORDERS.has(String(edit.to)) ? 'order' : ['dx', 'dy', 'place'].some(key => key in edit) ? 'move' : null;
  if (edit.id !== undefined) return 'update';
  return edit.type !== undefined ? 'add' : edit.from !== undefined && edit.to !== undefined ? 'connect' : null;
}

/** A field nobody reads would be lost without a word, so it is refused by name. */
function checkFields(edit: Fields) {
  const known = FIELDS.get(String(edit.do));
  if (edit.do === undefined) {
    const meant = likely(edit);
    return refuse(`"do" is missing, which says what the edit does: ${meant ? `here most likely "${meant}". It` : 'it'} is one of ${[...FIELDS.keys()].join(', ')}.`);
  }
  if (!known) return refuse(`There is no edit ${JSON.stringify(edit.do)}. "do" is one of: ${[...FIELDS.keys()].join(', ')}.`);
  const wrong = Object.keys(edit).find(key => !known.includes(key));
  if (wrong === undefined) return;
  const meant = MEANT[wrong];
  refuse(`"${wrong.slice(0, 40)}" is not a field of ${String(edit.do)}; ${meant && known.includes(meant) ? `use "${meant}"` : `it takes ${known.slice(1).join(', ')}`}.`);
}

/** What `editOps` made of a list of edits: nothing at all when one of them has a problem. */
export interface BuiltEdits {
  readonly ops: readonly DrawingOp[];
  /** The ids of what was added, by the name the agent gave it or its place in the list. */
  readonly added: Readonly<Record<string, string>>;
  readonly problems: readonly Problem[];
}

/** Turns edits as `huaping_edit` takes them into ops: places are worked out, and arrows, labels and frames follow. */
export function editOps(drawing: Drawing, edits: readonly HuapingEdit[]): BuiltEdits {
  const ops: DrawingOp[] = [];
  const added: Record<string, string> = {};
  const names = new Map<string, string>();
  const aims: Aim[] = [];
  const read = new Map(drawing.elements.map(element => [element.id, element]));
  let now = drawing;
  /** Frames of these edits that say no size, with what was placed in them. */
  const growing = new Map<string, Set<string>>();

  const run = (step: readonly DrawingOp[]) => {
    const applied = applyOps(now, step);
    if (applied.problems.length) throw new Refused(applied.problems[0]);
    now = applied.drawing;
    ops.push(...step);
  };
  const find = (value: unknown): DrawingElement => {
    const key = names.get(String(value)) ?? String(value);
    const element = now.elements.find(item => item.id === key && !item.isDeleted);
    if (!element) throw new Refused({ code: 'NO_ELEMENT', message: `There is no element "${String(value)}".`, elementId: String(value) });
    return element;
  };
  const change = (value: unknown): DrawingElement => {
    const element = find(value);
    if (element.locked) throw new Refused({ code: 'LOCKED_ELEMENT', message: lockedForAgents(element.id).message, elementId: element.id });
    return element;
  };
  const aroundIn = ({ around }: Fields) => (Array.isArray(around) && around.length ? around.map(item => find(item).id) : refuse('"around" must be a list of at least one id.'));
  const all = (edit: Fields) => (Array.isArray(edit.ids) && edit.ids.length ? new Set(edit.ids.map(item => change(item).id)) : refuse(`"ids" must be a list of at least one id${typeof edit.ids === 'string' ? `: [${JSON.stringify(edit.ids)}]` : ''}.`));
  const placeIn = (edit: Fields, size: { width: number; height: number }, ignored?: ReadonlySet<string>) => {
    if (edit.place === undefined) return undefined;
    const { side, of } = (edit.place ?? {}) as Fields;
    const gap = numberIn((edit.place ?? {}) as Fields, 'gap');
    if (gap !== undefined && gap < 0) refuse('"gap" must be 0 or more.');
    if (!SIDES.includes(side as Side)) return refuse(`"place" needs "of", an id, and "side", one of ${SIDES.join(', ')}.`);
    const target = find(of);
    // A frame that grows has room below what fills it.
    const room = side === 'inside' && growing.has(target.id) ? ({ ...target, width: Math.max(target.width, size.width + FRAME_ROOM * 2), height: target.height + size.height + FRAME_ROOM * 2 } as DrawingElement) : target;
    return placeBeside(now.elements, room, side as Side, size, gap, ignored);
  };
  const remember = (edit: Fields, i: number, element: DrawingElement) => {
    const name = wordIn(edit, 'as');
    if (name && (names.has(name) || read.has(name))) refuse(`"${name}" is taken; choose another name.`);
    if (name) names.set(name, element.id);
    added[name ?? String(i)] = element.id;
  };
  /** The growing frame that holds all of these. */
  const holding = (...ids: readonly string[]) => [...growing].find(([frameId, held]) => ids.every(item => held.has(item)) && now.elements.some(item => item.id === frameId && !item.isDeleted))?.[0];
  /** Puts an element in a growing frame, with its words, and makes the frame as large as that takes. */
  const hold = (frameId: string | undefined, id: string) => {
    const held = growing.get(frameId!);
    if (!frameId || !held) return;
    held.add(id);
    const inside = now.elements.filter(element => !element.isDeleted && (held.has(element.id) || (element.type === 'text' && held.has(element.containerId!))));
    const frame = find(frameId);
    run(replaceOps(now, { ...frame, ...union([boxOf(frame), grown(union(inside.map(boundsOf))!, FRAME_ROOM)])! } as DrawingElement, roughMeter));
    run(now.elements.filter(element => held.has(element.id) && element.frameId !== frameId).map(element => ({ op: 'update', id: element.id, set: { frameId } })));
  };
  const sideIn = (edit: Fields, key: 'fromSide' | 'toSide') => (edit[key] === undefined || ARROW_SIDES.includes(edit[key] as ArrowSide) ? (edit[key] as ArrowSide | undefined) : refuse(`"${key}" cannot be ${JSON.stringify(edit[key])}; it is one of ${ARROW_SIDES.join(', ')}.`));
  const holderIn = (value: unknown): DrawingElement => {
    const element = find(value);
    return isBindable(element) ? element : refuse(`An arrow cannot attach to "${element.id}", ${kindOf(element)}.`);
  };
  /** An arrow with an end or both on something else, its heads, line and words as they are. */
  const attach = (arrow: DrawingElement, edit: Fields) => {
    if (arrow.type !== 'arrow') return refuse(`"${arrow.id}" is ${kindOf(arrow)}, and only an arrow has "from" and "to".`);
    const points = globalPoints(arrow);
    const endFor = (key: 'from' | 'to'): NewEnd => {
      const side = sideIn(edit, `${key}Side`);
      if (edit[key] !== undefined) return { on: holderIn(edit[key]), side };
      const held = (key === 'from' ? arrow.startBinding : arrow.endBinding)?.elementId;
      if (held) return { on: find(held), side };
      return side ? refuse(`"${key}Side" needs "${key}": that end is on nothing.`) : { at: key === 'from' ? points[0] : points[points.length - 1] };
    };
    const [from, to] = [endFor('from'), endFor('to')];
    if ('on' in from && 'on' in to && from.on === to.on) refuse('An arrow needs two elements.');
    const made = connected(now.elements, from, to, DEFAULT_STYLE, arrow.elbowed);
    run(replaceOps(now, { ...arrow, x: made.x, y: made.y, width: made.width, height: made.height, points: made.points, startBinding: made.startBinding, endBinding: made.endBinding, ...(arrow.fixedSegments ? { fixedSegments: made.fixedSegments ?? null } : {}) }, roughMeter));
  };
  const say = (element: DrawingElement, text: string, look: Style) => run(textOps(now, element.id, text, roughMeter, container => newText(text, { x: 0, y: 0 }, look, container)));

  const one = (edit: Fields, i: number) => {
    checkFields(edit);
    const set = styleFrom(edit);
    const look: Style = { ...DEFAULT_STYLE, ...set };
    const [text, link] = [wordIn(edit, 'text'), linkIn(edit)];
    switch (edit.do) {
      case 'add': {
        const { type } = edit;
        let element: DrawingElement;
        if (type === 'text') {
          if (!text?.trim()) refuse('A text needs "text".');
          const width = sizeIn(edit, 'width');
          element = laidOut(newText(text!, { x: 0, y: 0, ...(width ? { width } : {}) }, look), roughMeter);
        } else if (SHAPES.has(String(type))) {
          const { width, height } = usualSize(String(type));
          element = newShape(type as ShapeType, { x: 0, y: 0, width: sizeIn(edit, 'width') ?? width, height: sizeIn(edit, 'height') ?? height }, look);
        } else return refuse(`There is no type ${JSON.stringify(type)} to add. "type" is one of: ${[...SHAPES, 'text'].join(', ')}.`);
        const [x, y] = [numberIn(edit, 'x'), numberIn(edit, 'y')];
        if ((x === undefined) !== (y === undefined)) refuse('"x" and "y" go together; or use "place".');
        const around = edit.around === undefined ? undefined : type !== 'frame' || x !== undefined || edit.place !== undefined || edit.width !== undefined || edit.height !== undefined ? refuse('"around" is for a frame, and stands instead of its place and size.') : frameAround(now, aroundIn(edit), look);
        const at = around ? boxOf(around) : placeIn(edit, element) ?? (x !== undefined && y !== undefined ? { x, y } : placeAnywhere(now.elements));
        element = { ...element, ...at, ...(element.type === 'frame' && text ? { name: text } : {}), ...(link ? { link } : {}) } as DrawingElement;
        run(addOps(now, [element], roughMeter));
        remember(edit, i, element);
        if (text && element.type !== 'text' && element.type !== 'frame') say(element, text, look);
        if (type === 'frame' && !around && edit.width === undefined && edit.height === undefined) growing.set(element.id, new Set());
        if (around) aims.push({ id: element.id, of: aroundIn(edit), side: 'around' });
        const { of, side } = (edit.place ?? {}) as Fields;
        if (of === undefined) return;
        const beside = find(of).id;
        aims.push({ id: element.id, of: [beside], side: side as Side });
        return hold(side === 'inside' && growing.has(beside) ? beside : holding(beside), element.id);
      }
      case 'connect': {
        const [from, to] = [holderIn(edit.from), holderIn(edit.to)];
        if (from === to) refuse('An arrow needs two elements.');
        const heads = edit.heads ?? 'end';
        if (!HEADS.has(heads)) refuse(`"heads" cannot be ${JSON.stringify(heads)}; it is one of ${[...HEADS].join(', ')}.`);
        if (edit.elbowed !== undefined && typeof edit.elbowed !== 'boolean') refuse('"elbowed" is true or false.');
        const ended: Style = { ...look, startArrowhead: heads === 'start' || heads === 'both' ? 'arrow' : null, endArrowhead: heads === 'end' || heads === 'both' ? 'arrow' : null };
        const arrow = connected(now.elements, { on: from, side: sideIn(edit, 'fromSide') }, { on: to, side: sideIn(edit, 'toSide') }, ended, edit.elbowed as boolean | undefined);
        run(addOps(now, [link ? { ...arrow, link } : arrow], roughMeter));
        remember(edit, i, arrow);
        if (text) say(arrow, text, { ...look, fontSize: (set.fontSize as number) ?? 16 });
        return hold(holding(from.id, to.id), arrow.id);
      }
      case 'update': {
        const element = change(edit.id);
        const only = new Set([element.id]);
        if (edit.textColor === null && element.type === 'text' && !element.containerId) refuse(`"${element.id}" is standalone text with no outline to follow. Give "textColor" a color.`);
        const paint = { ...set, ...(edit.textColor === null ? { textColor: null } : {}), ...(link === undefined ? {} : { link: link || null }) };
        if (Object.keys(paint).length) run(styleOps(now, only, paint, roughMeter));
        if (['from', 'to', 'fromSide', 'toSide'].some(key => edit[key] !== undefined)) attach(find(element.id), edit);
        const [width, height] = [sizeIn(edit, 'width'), sizeIn(edit, 'height')];
        if (width !== undefined || height !== undefined) {
          const from = boxOf(find(element.id));
          run(resizeOps(now, only, from, { ...from, width: width ?? from.width, height: height ?? from.height }, roughMeter));
        }
        const [x, y] = [numberIn(edit, 'x'), numberIn(edit, 'y')];
        if (x !== undefined || y !== undefined) {
          const box = boundsOf(find(element.id));
          run(moveOps(now, only, (x ?? box.x) - box.x, (y ?? box.y) - box.y));
        }
        const angle = numberIn(edit, 'angle');
        if (angle !== undefined) {
          const turned = find(element.id);
          run(turnOps(now, only, (angle * Math.PI) / 180 - turned.angle, middleOf(boxOf(turned)), roughMeter));
        }
        if (text === undefined) return;
        const named = find(element.id);
        if (named.type !== 'text' && named.type !== 'frame' && named.type !== 'magicframe' && !canHoldText(named)) refuse(`"${named.id}" is ${kindOf(named)}, which holds no text; add a text beside it.`);
        if (named.type === 'frame' || named.type === 'magicframe') run(replaceOps(now, { ...named, name: text || null }, roughMeter));
        else say(named, text, look);
        return;
      }
      case 'move': {
        const moved = all(edit);
        const boxes = [...moved].map(item => boundsOf(find(item)));
        const [left, top] = [Math.min(...boxes.map(({ x }) => x)), Math.min(...boxes.map(({ y }) => y))];
        const size = { width: Math.max(...boxes.map(({ x, width }) => x + width)) - left, height: Math.max(...boxes.map(({ y, height }) => y + height)) - top };
        const at = placeIn(edit, size, moved);
        run(moveOps(now, moved, at ? at.x - left : (numberIn(edit, 'dx') ?? 0), at ? at.y - top : (numberIn(edit, 'dy') ?? 0)));
        const { of, side } = (edit.place ?? {}) as Fields;
        // The first is placed, and the others keep to it.
        if (of !== undefined) aims.push(...[...moved].map((id, i, [first]): Aim => (i ? { id, of: [first], side: 'inside' } : { id, of: [find(of).id], side: side as Side })));
        return;
      }
      case 'delete':
        return run(takenOffOps(now, all(edit)));
      case 'group':
        return run(groupOps(now, all(edit), roughMeter));
      case 'ungroup':
        return run(ungroupOps(now, all(edit), roughMeter));
      case 'order':
        return ORDERS.has(String(edit.to)) ? run(orderOps(now, all(edit), edit.to as OrderMove)) : refuse(`"to" cannot be ${JSON.stringify(edit.to)}; it is one of ${[...ORDERS].join(', ')}.`);
      default:
        return refuse(`There is no edit "${String(edit.do)}".`);
    }
  };

  for (const [i, item] of edits.entries()) {
    try {
      // An agent may write anything.
      one((typeof item === 'object' && item !== null ? item : {}) as unknown as Fields, i);
    } catch (error) {
      if (!(error instanceof Refused)) throw error;
      return { ops: [], added: {}, problems: [{ ...error.problem, message: `Edit ${i + 1}: ${error.problem.message}` }] };
    }
  }
  return { ops: withAims(ops, aims), added, problems: [] };
}

