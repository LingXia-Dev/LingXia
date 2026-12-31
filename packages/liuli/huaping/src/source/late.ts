import { type ById, attached, globalPoints } from '../geometry/binding.ts';
import { DEFAULT_STYLE, newText } from '../edit/create.ts';
import { reframed } from '../edit/edit.ts';
import { boundsOf, distance, holds, middleOf } from '../geometry/box.ts';
import { labelAngle, labelPlace, labelRoom, labeled, laidOut, placeUnder, roughMeter, saysItsWords } from '../geometry/text.ts';
import { type Near, holdersOf, nearIn } from '../schema/near.ts';
import { type Applied, type DrawingOp, applyOps, isSameValue, opsBetween, writtenIn } from '../schema/ops.ts';
import { isDrawable } from '../schema/parse.ts';
import type { ArrowElement, Drawing, DrawingElement, LinearElement, Point, Problem, TextElement } from '../schema/types.ts';

/** An arrow, a label or what is in a frame, then what it hangs on, as they stood together. */
type Joint = readonly DrawingElement[];
export type Joints = ReadonlyMap<string, Joint>;

const jointOf = (element: DrawingElement, byId: ById): Joint => [element, ...holdersOf(element).flatMap(id => byId.get(id) ?? [])];

/** Elements that are there among these ids and all that is on them or in them, in drawing order. */
function withWhatHangs(ids: Iterable<string>, near: Near): DrawingElement[] {
  const all = new Set<number>();
  const add = (id: string) => void (near.get(id) && all.add(near.place(id)));
  for (const id of ids) {
    add(id);
    near.on(id).forEach(add);
    if (isFrame(near.get(id))) for (const each of near.inFrame(id)) add(each.id);
  }
  return [...all].sort((a, b) => a - b).map(near.at);
}
const isFrame = (element: DrawingElement | undefined) => element?.type === 'frame' || element?.type === 'magicframe';

/** How the arrows, labels and things in frames stood that a change touches, or whose shapes or frames it does. */
export function jointsOf(drawing: Drawing, touched: ReadonlySet<string>): Joints {
  const near = nearIn(drawing);
  const joints = new Map<string, Joint>();
  for (const element of withWhatHangs(touched, near)) {
    const holders = holdersOf(element);
    if (holders.length && [element.id, ...holders].some(id => touched.has(id))) joints.set(element.id, jointOf(element, near));
    const frame = element.frameId && !isLabel(element) && (touched.has(element.id) || touched.has(element.frameId)) ? near.get(element.frameId) : undefined;
    if (frame) joints.set(homeKey(element.id), [element, frame]);
  }
  return joints;
}

type Fields = Readonly<Record<string, unknown>>;
const isAlike = (a: DrawingElement, b: DrawingElement, keys: readonly string[]) => keys.every(key => isSameValue((a as unknown as Fields)[key] ?? null, (b as unknown as Fields)[key] ?? null));

/** What says where an arrow meets a shape. */
const PLACE = ['type', 'x', 'y', 'width', 'height', 'angle', 'points'];
const standsAs = (a: DrawingElement, b: DrawingElement | undefined) => a === b || (b !== undefined && a.id === b.id && isAlike(a, b, PLACE));
const SHAPE = PLACE.filter(key => key !== 'x' && key !== 'y');
/** Whether they all stand as they did, or went the same way together. */
function standAs(joint: Joint, before: (id: string) => DrawingElement | undefined): boolean {
  const first = before(joint[0].id);
  if (!first) return false;
  const [dx, dy] = [joint[0].x - first.x, joint[0].y - first.y];
  return joint.every(each => {
    const was = before(each.id);
    return each === was ? !dx && !dy : was !== undefined && Math.abs(each.x - was.x - dx) < 1e-6 && Math.abs(each.y - was.y - dy) < 1e-6 && isAlike(each, was, SHAPE);
  });
}
/** Whether it is in a frame that would hide the middle of it. */
const isOutside = (element: DrawingElement, frame: DrawingElement) => !holds(boundsOf(frame), middleOf(boundsOf(element)));
/** Whether it is words that were on something, which no frame cuts off as long as they are on an arrow. */
const isLoose = (element: DrawingElement, was: DrawingElement | undefined) => element.type === 'text' && !element.containerId && was?.type === 'text' && was.containerId !== null;
/** Whether it is on nothing it was not on then. What only came loose leaves the rest where it is. */
const hangsAs = (a: DrawingElement, b: DrawingElement | undefined) =>
  a === b || (b !== undefined && isAlike(a, b, ['startBinding', 'endBinding', 'containerId', 'frameId'].filter(key => (a as unknown as Fields)[key])));

/** Closer than this, an end is where it belongs. */
const NEAR = 0.5;
const isNear = (a: Point, b: Point) => distance(a, b) < NEAR;
function meet(a: LinearElement, b: LinearElement): boolean {
  const [from, to] = [globalPoints(a), globalPoints(b)];
  return isNear(from[0], to[0]) && isNear(from[from.length - 1], to[to.length - 1]);
}

/** Under this key a joint is an element and the frame it is in. */
const homeKey = (id: string) => `${id} in its frame`;
const isLabel = (element: DrawingElement): element is TextElement => element.type === 'text' && element.containerId !== null;
const isReworded = (text: TextElement, was: DrawingElement | undefined) => was?.type !== 'text' || was.text !== text.text || was.originalText !== text.originalText;
/** Text measured elsewhere, with the fonts there are, may be this much larger than it is here. */
const ROOM_SLACK = 2;
function fits(container: DrawingElement, text: TextElement): boolean {
  const room = labelRoom(container, text);
  return text.width <= room.width + ROOM_SLACK && text.height <= room.height + ROOM_SLACK;
}

/**
 * What a change left apart, brought together again: words that are drawn as they were before they were rewritten, arrows and
 * labels away from their shapes, and what stands outside the frame it is in, which would hide it. What stands
 * just as it did in `past` is left. Only what the change `touched` can be apart.
 */
function mended(before: Drawing, { drawing: next, touched }: Applied, past?: Joints): DrawingOp[] {
  const [was, is] = [nearIn(before), nearIn(next)];
  const changed = new Set(touched);
  const about = withWhatHangs(touched, is);
  if (!about.some(element => element.frameId || element.type === 'arrow' || element.type === 'text')) return [];
  /** What is put right, over what is there. */
  const right = new Map<string, DrawingElement>();
  const now: ById = { get: id => right.get(id) ?? is.get(id) };
  /** Whether what hangs together does as before the change, or as in `past`. */
  const isKept = (joint: Joint, key = joint[0].id) => {
    const [element] = joint;
    if (hangsAs(element, was.get(element.id)) && standAs(joint, was.get)) return true;
    const then = past?.get(key);
    return then?.length === joint.length && hangsAs(element, then[0]) && joint.every((each, i) => standsAs(each, then[i]));
  };

  for (const text of about) {
    if (text.type !== 'text') continue;
    const isStale = isReworded(text, was.get(text.id)) && !saysItsWords(text);
    if (text.containerId === null) {
      if (isStale) right.set(text.id, laidOut(text, roughMeter));
      continue;
    }
    const container = now.get(text.containerId!);
    if (!container || !(touched.has(text.id) || touched.has(container.id)) || (!isStale && (fits(container, text) || isKept([text, container])))) continue;
    const laid = labeled(container, text, roughMeter);
    right.set(text.id, laid.text);
    if (laid.container === container) continue;
    right.set(container.id, laid.container);
    changed.add(container.id);
  }
  for (const { id, type } of withWhatHangs(changed, is)) {
    if (type !== 'arrow') continue;
    const arrow = now.get(id) as ArrowElement;
    if (!changed.has(id) && !holdersOf(arrow).some(each => changed.has(each))) continue;
    const joint = jointOf(arrow, now);
    if (joint.length < 2 || isKept(joint)) continue;
    const run = attached(arrow, now);
    if (meet(arrow, run)) continue;
    changed.add(id);
    // Longer than a line may be, it stays as it is and comes off.
    right.set(id, isDrawable(run) ? run : { ...arrow, startBinding: null, endBinding: null });
  }
  const away = new Set(about.filter(each => {
    const { id, frameId } = each;
    if (!frameId || isLabel(each) || !(touched.has(id) || touched.has(frameId))) return false;
    const [element, frame] = [now.get(id)!, now.get(frameId)];
    return frame && isOutside(element, frame) && (isLoose(element, was.get(id)) || !isKept([element, frame], homeKey(id)));
  }).map(({ id }) => id));
  if (away.size) for (const element of reframed([...is.frames().map(({ id }) => now.get(id)!), ...[...away].flatMap(id => (isFrame(is.get(id)) ? [] : [now.get(id)!]))], away)) right.set(element.id, element);
  for (const { id } of withWhatHangs([...changed, ...away], is)) {
    const text = now.get(id)!;
    if (!isLabel(text)) continue;
    const container = now.get(text.containerId!);
    if (!container || !(changed.has(id) || changed.has(container.id) || away.has(container.id))) continue;
    // Words are in the frame their shape is in: left in another, that one would cut them off. How a file has it is left.
    const isAsItWas = [text, container].every(each => was.get(each.id)?.frameId === each.frameId) && hangsAs(text, was.get(id));
    if (text.frameId !== container.frameId && !isAsItWas) right.set(id, { ...text, frameId: container.frameId });
    if (isKept([text, container])) continue;
    const place = { ...labelPlace(container, text), angle: labelAngle(container) };
    if (!isNear([text.x, text.y], [place.x, place.y]) || text.angle !== place.angle) right.set(id, { ...now.get(id)!, ...place } as DrawingElement);
  }
  const places = [...right.keys()].map(is.place).sort((a, b) => a - b);
  const olds = places.map(is.at);
  return opsBetween({ ...next, elements: olds }, olds.map(({ id }) => right.get(id)!));
}

/** Words that were to be in an element, as a text of their own right by it. */
function beside(words: string, element: DrawingElement, byId: ById): TextElement {
  const { strokeColor, frameId } = element;
  const shape = isLabel(element) ? (byId.get(element.containerId!) ?? element) : element;
  const style = element.type === 'text' ? { fontSize: element.fontSize, fontFamily: element.fontFamily, lineHeight: element.lineHeight } : {};
  const made = laidOut({ ...newText(words, { x: 0, y: 0 }, DEFAULT_STYLE, null), ...style, strokeColor, frameId, originalText: words } as TextElement, roughMeter);
  let id = `${element.id}-${element.version}`;
  while (byId.get(id)) id += '+';
  const placed = { ...made, id, ...placeUnder(shape, made) };
  const frame = placed.frameId ? byId.get(placed.frameId) : undefined;
  return frame && isOutside(placed, frame) ? { ...placed, frameId: null } : placed;
}

/** The words that ops would put in an element that is not to change, beside it. */
export function wordsBeside(drawing: Drawing, ops: readonly DrawingOp[], element: DrawingElement): DrawingOp[] {
  const words = ops.flatMap(op => (op.op === 'update' && op.id === element.id ? [op.set.originalText ?? op.set.name] : [])).pop();
  return typeof words === 'string' && words.trim() && words !== writtenIn(element) ? [{ op: 'add', elements: [beside(words, element, nearIn(drawing))] }] : [];
}

/** What was written since where new words go that were made without seeing it: it stands beside them from now on. */
function besides(drawing: Drawing, applied: Applied, ops: readonly DrawingOp[]): DrawingOp[] {
  const [was, is] = [nearIn(drawing), nearIn(applied.drawing)];
  const seen = new Set<string>();
  const texts = ops.flatMap((op): TextElement[] => {
    if (op.op !== 'update' || op.wordsBefore === undefined || seen.has(op.id)) return [];
    seen.add(op.id);
    const [before, after] = [was.get(op.id), is.get(op.id)];
    const words = before ? writtenIn(before) : '';
    if (!after || !words.trim() || words === op.wordsBefore || words === writtenIn(after)) return [];
    return [beside(words, after, is)];
  });
  return texts.length ? [{ op: 'add', elements: texts }] : [];
}

/** The ops without taking off words that were put aside, where what goes back to them has changed since: they would be nowhere. */
function leavingWords(ops: readonly DrawingOp[], { drawing }: Applied): readonly DrawingOp[] {
  if (!ops.some(op => op.op === 'delete' && op.wordsBefore)) return ops;
  const is = nearIn(drawing);
  const missed = new Set<unknown>();
  for (const [at, op] of ops.entries()) {
    if (op.op !== 'update') continue;
    const words = op.set.originalText ?? op.set.name;
    const element = is.get(op.id);
    // Words of a step before this one go with what they were written on, once that is taken off too.
    const isTakenOff = !element && ops.slice(at + 1).some(each => each.op === 'delete' && each.ids.includes(op.id));
    if (words && !isTakenOff && !(element && writtenIn(element) === words)) missed.add(words);
  }
  return !missed.size ? ops : ops.map(op => (op.op === 'delete' && op.wordsBefore ? { ...op, ids: op.ids.filter(id => !missed.has(op.wordsBefore![id])) } : op));
}

/** What came of ops that others may have come before. */
export interface Late extends Applied {
  /** What did it, to be applied with `lenient` where `isLate`. */
  readonly ops: readonly DrawingOp[];
  readonly isLate: boolean;
  /** Why some of it, though not all, could not be done. */
  readonly missed?: Problem;
}

/** Applies ops made for a drawing that may have changed since: what no longer fits is skipped, what others wrote stays, and arrows, labels and what is in frames keep to where they belong. */
export function applyLate(drawing: Drawing, asked: readonly DrawingOp[], at: number, past?: Joints): Late {
  const first = applyOps(drawing, asked, { at, lenient: true });
  const ops = leavingWords(asked, first);
  const applied = ops === asked ? first : applyOps(drawing, ops, { at, lenient: true });
  const more = applied.drawing === drawing ? [] : [...mended(drawing, applied, past), ...besides(drawing, applied, ops)];
  if (!more.length) return { ...applied, ops, isLate: true };
  const all = [...ops, ...more];
  return { ...applyOps(drawing, all, { at, lenient: true }), ops: all, isLate: true };
}

/** What a change took out of its frame, or left behind by it, and would now be hidden by it. */
export function awayFromFrame(before: Drawing, { drawing: next, touched }: Pick<Applied, 'drawing' | 'touched'>): Set<string> {
  const [was, now] = [nearIn(before), nearIn(next)];
  return new Set(withWhatHangs(touched, now).filter(element => {
    const frame = element.frameId && !isLabel(element) && (touched.has(element.id) || touched.has(element.frameId)) ? now.get(element.frameId) : undefined;
    return frame && isOutside(element, frame) && (isLoose(element, was.get(element.id)) || !(was.get(element.id)?.frameId === element.frameId && standAs([element, frame], was.get)));
  }).map(({ id }) => id));
}

const MEANWHILE: ReadonlySet<string> = new Set<Problem['code']>(['STALE_ELEMENT', 'NO_ELEMENT']);

/**
 * Applies what a person did, perhaps without seeing what others did meanwhile: as it is where it fits, else field by
 * field, the person's being the later word. Only what they did to an element that is gone is a problem.
 */
export function applyPersons(drawing: Drawing, ops: readonly DrawingOp[], at: number): Late {
  const applied = applyOps(drawing, ops, { at });
  const { problems } = applied;
  if (problems.length ? !problems.every(({ code }) => MEANWHILE.has(code)) : !mended(drawing, applied).length && !besides(drawing, applied, ops).length) return { ...applied, ops, isLate: false };
  const unwanted = new Set(ops.flatMap(op => (op.op === 'delete' ? op.ids : [])));
  const missed = problems.find(({ code, elementId }) => code === 'NO_ELEMENT' && !unwanted.has(elementId!));
  const done = applyLate(drawing, ops, at);
  return !missed ? done : done.drawing === drawing ? { ...done, problems: [missed] } : { ...done, missed };
}
