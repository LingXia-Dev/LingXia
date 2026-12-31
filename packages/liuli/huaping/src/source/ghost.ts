import { aimedAnew } from '../edit/aim.ts';
import { type Box, boundsOf, overlaps } from '../geometry/box.ts';
import { isTransparent } from '../geometry/outline.ts';
import { shownBounds } from '../draw/svg.ts';
import { isSameValue } from '../schema/ops.ts';
import type { ArrowElement, Drawing, DrawingElement } from '../schema/types.ts';
import { wordsOf } from '../schema/words.ts';
import { applyLate } from './late.ts';
import type { AimedSuggestion } from './types.ts';

/** An element as a person names it: by its words, else by its kind. */
export interface Named {
  readonly type: string;
  readonly words: string;
}

export type StepKind = 'add' | 'delete' | 'move' | 'resize' | 'turn' | 'words' | 'look' | 'change';

/** One change as a person would count it. */
export interface Step extends Named {
  readonly id: string;
  readonly kind: StepKind;
  /** The new words, where they change; empty when they go. */
  readonly to?: string;
  /** The address it opens from then on, where that is new. */
  readonly link?: string;
  /** What a new arrow joins that is new as well: without one of them it does not come. */
  readonly needs: readonly string[];
  /** What an arrow joins, when it joins two things. */
  readonly ends: readonly [Named, Named] | null;
  readonly box: Box;
}

/** What a waiting suggestion would put on the drawing and take off it. */
export interface Ghost {
  readonly put: readonly DrawingElement[];
  /** `put` with what stands over it and would otherwise be painted over, in the drawing's order. */
  readonly shown: readonly DrawingElement[];
  readonly gone: readonly DrawingElement[];
  /** What stands on the drawing now and would look otherwise: hidden while its new form is shown. */
  readonly replaced: ReadonlySet<string>;
  /** Of those, the ones that changed by themselves and did not just follow. */
  readonly altered: ReadonlySet<string>;
  /** What changes, as a person would count it: a label is its shape, and an arrow that only followed is left out. */
  readonly ids: readonly string[];
  /** The same changes, each with what it does. */
  readonly steps: readonly Step[];
  readonly count: number;
  readonly box: Box | null;
}

const STAMPS = ['version', 'versionNonce', 'updated', 'boundElements'];
const KEPT = [...STAMPS, 'index'];
/** Where an arrow runs follows from what it is attached to. */
const RUN = ['x', 'y', 'width', 'height', 'points', 'startBinding', 'endBinding', 'fixedSegments', 'startIsSpecial', 'endIsSpecial'];
/** Where a label stands and how it breaks follows from what it is on. */
const LAID = ['x', 'y', 'width', 'height', 'angle', 'text', 'autoResize'];

const PLACE = new Set(['x', 'y']);
const SIZE = new Set(['x', 'y', 'width', 'height', 'fontSize', 'baseFontSize', 'text', 'autoResize', 'points']);
const LOOK = new Set(['strokeColor', 'backgroundColor', 'fillStyle', 'strokeWidth', 'strokeStyle', 'roughness', 'opacity', 'roundness', 'startArrowhead', 'endArrowhead', 'elbowed', 'fontFamily', 'fontSize', 'baseFontSize', 'lineHeight', 'textAlign', 'verticalAlign']);

/** The fields that differ, without the drawing's own bookkeeping. */
function changedFields(a: DrawingElement, b: DrawingElement, kept = KEPT): string[] {
  const [was, is] = [a, b] as unknown as Record<string, unknown>[];
  return [...new Set([...Object.keys(was), ...Object.keys(is)])].filter(key => !kept.includes(key) && !isSameValue(was[key] ?? null, is[key] ?? null));
}

const endsOf = ({ startBinding, endBinding }: ArrowElement) => [startBinding?.elementId, endBinding?.elementId];

/** What a change does, from the fields it touches: its own, or its label's. */
function kindOf(own: readonly string[], label: readonly string[]): StepKind {
  const only = (fields: ReadonlySet<string>) => own.every(field => fields.has(field));
  if (label.includes('originalText') || own.includes('originalText') || own.includes('name')) return own.some(field => LOOK.has(field) && field !== 'fontSize') ? 'change' : 'words';
  if (label.length) return own.length && !only(LOOK) ? 'change' : 'look';
  if (only(PLACE)) return 'move';
  if (own.includes('width') || own.includes('height')) return only(SIZE) ? 'resize' : 'change';
  if (own.length === 1 && own[0] === 'angle') return 'turn';
  return only(LOOK) ? 'look' : 'change';
}

type ById = ReadonlyMap<string, DrawingElement>;
/** What moves with the frame it is in, by its id, and that frame. */
export function ridersIn(before: ById, after: ById): Map<string, string> {
  const riders = new Map<string, string>();
  for (const [id, is] of after) {
    const { frameId } = is;
    const was = before.get(id);
    const [from, to] = frameId ? [before.get(frameId), after.get(frameId)] : [];
    if (!frameId || !was || !from || !to || was.frameId !== frameId) continue;
    const [dx, dy] = [to.x - from.x, to.y - from.y];
    if ((dx || dy) && Math.abs(is.x - was.x - dx) < 1e-6 && Math.abs(is.y - was.y - dy) < 1e-6) riders.set(id, frameId);
  }
  return riders;
}

export function ghostOf(drawing: Drawing, { ops, at, aims = [] }: AimedSuggestion): Ghost {
  const { drawing: next, touched } = applyLate(drawing, aimedAnew(drawing, ops, aims).ops, at);
  const before = new Map(drawing.elements.filter(({ isDeleted }) => !isDeleted).map(element => [element.id, element]));
  const after = new Map(next.elements.filter(({ isDeleted }) => !isDeleted).map(element => [element.id, element]));
  // A shape only told that an arrow came or went looks as it did.
  const looksNew = (element: DrawingElement) => touched.has(element.id) && !(before.has(element.id) && !changedFields(before.get(element.id)!, element, STAMPS).length);
  const put = [...after.values()].filter(looksNew);
  const covers: Box[] = [];
  const shown = [...after.values()].filter(element => {
    const box = boundsOf(element);
    if (!looksNew(element)) return covers.some(each => overlaps(each, box));
    if (element.type === 'image' || element.type === 'stickynote' || !isTransparent(element.backgroundColor)) covers.push(box);
    return true;
  });
  const gone = [...before.values()].filter(({ id }) => touched.has(id) && !after.has(id));

  /** What changes by itself, with the fields that do; a label's stand with its shape. */
  const fields = new Map<string, { own: readonly string[]; label: readonly string[] }>();
  const following: string[] = [];
  for (const element of [...put, ...gone]) {
    const was = before.get(element.id);
    const is = after.get(element.id);
    const container = element.type === 'text' && element.containerId && (after.has(element.containerId) || before.has(element.containerId)) ? element.containerId : null;
    const all = was && is ? changedFields(was, is).filter(field => field !== 'frameId' || after.has((was as { frameId?: string | null }).frameId ?? '') || (is as { frameId?: string | null }).frameId) : null;
    if (container) {
      // A label a size follows from its paper shrinks by itself; its size as chosen is `baseFontSize`.
      const label = all ? all.filter(field => !LAID.includes(field) && !(field === 'fontSize' && !all.includes('baseFontSize') && (is as { baseFontSize?: number | null }).baseFontSize)) : ['originalText'];
      if (label.length) fields.set(container, { own: fields.get(container)?.own ?? [], label });
      continue;
    }
    if (all && !all.length) continue;
    if (all && element.type === 'arrow' && all.every(field => RUN.includes(field))) {
      following.push(element.id);
      continue;
    }
    fields.set(element.id, { own: all ?? [], label: fields.get(element.id)?.label ?? [] });
  }
  // An arrow that nothing it is attached to took along was moved itself.
  const leaders = new Set(fields.keys());
  const isLed = (id: string) => [before.get(id), after.get(id)].some(each => each?.type === 'arrow' && endsOf(each as ArrowElement).some(end => end !== undefined && leaders.has(end)));
  for (const [id, { own, label }] of fields) if (isLed(id)) fields.set(id, { own: own.filter(field => !RUN.includes(field)), label });
  for (const id of following) {
    const [was, is] = [before.get(id), after.get(id)] as ArrowElement[];
    if (!isLed(id)) fields.set(id, { own: changedFields(was, is), label: [] });
  }

  // What goes where its frame goes is the frame's change, and keeps only what else becomes of it.
  for (const id of ridersIn(before, after).keys()) {
    const { own, label } = fields.get(id) ?? { own: [], label: [] };
    const left = own.filter(field => !PLACE.has(field));
    if (left.length || label.length) fields.set(id, { own: left, label });
    else fields.delete(id);
  }

  const nameIn = { now: wordsOf(drawing.elements), then: wordsOf(next.elements) };
  const named = (id: string | undefined): Named | null => {
    const element = id === undefined ? undefined : after.get(id) ?? before.get(id);
    return element ? { type: element.type, words: (after.has(element.id) && nameIn.then(element)) || nameIn.now(element) } : null;
  };
  const steps = [...fields].map(([id, { own, label }]): Step => {
    const [was, is] = [before.get(id), after.get(id)];
    const element = (is ?? was)!;
    const arrow = element.type === 'arrow' ? (is && endsOf(is as ArrowElement).every(Boolean) ? is : was ?? is) as ArrowElement : null;
    const [from, to] = arrow ? endsOf(arrow).map(named) : [null, null];
    // What it says is named by its old words, which are the ones on the drawing.
    const words = (was && nameIn.now(was)) || nameIn.then(element);
    const [said, says] = [was ? nameIn.now(was) : '', is ? nameIn.then(is) : ''];
    const needs = !was && is?.type === 'arrow' ? endsOf(is as ArrowElement).flatMap(end => (end !== undefined && !before.has(end) ? [end] : [])) : [];
    return { id, type: element.type, words, kind: !was ? 'add' : !is ? 'delete' : kindOf(own, label), ends: from && to ? [from, to] : null, box: boundsOf(element), needs, ...(was && is && said !== says ? { to: says } : {}), ...(is?.link && is.link !== was?.link ? { link: is.link } : {}) };
  });
  const ids = steps.map(({ id }) => id);
  return {
    put, shown, gone, ids, steps,
    replaced: new Set(put.map(({ id }) => id).filter(id => before.has(id))),
    altered: new Set(ids.filter(id => before.has(id) && after.has(id))),
    count: Math.max(1, ids.length),
    box: shownBounds([...put, ...gone]),
  };
}
