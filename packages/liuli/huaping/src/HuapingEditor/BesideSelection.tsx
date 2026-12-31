import { type Local, useEnv, useLocal, useRef } from '@lingxia/view';
import type { Live } from '../edit/act';
import { globalPoints } from '../geometry/binding';
import { type Box, boundsOf, contains, grown, overlaps } from '../geometry/box';
import { useSteady } from '../internal/steady';
import { labelIn } from '../schema/near';
import type { Drawing } from '../schema/types';
import { type Camera, type Inset, type Size, onScreen } from '../internal/camera';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { SelectionBar, type SelectionBarProps } from './SelectionBar';

/** What holds the bar: it sits in the middle of it, or at the end next to the selection. */
const ROOM = 320;
/** Of the bar until it is laid out, which decides nothing but where it is measured. */
const USUAL: Size = { width: 240, height: 42 };
/** Clear of the handles around a selection, and of the pluses beside it. */
const AWAY = { fine: 48, coarse: 60 };
/** At the top a bar may come closer to the edge than the drawing does. */
const TOP_SLACK = 12;
/** Off the bottom only for a place this much clear, so that a small move changes nothing. */
const SLACK = 12;
const GAP = 8;
const OUT_OF_SIGHT = -8 * ROOM;

const PLACES = ['above', 'below', 'end', 'start'] as const;
type Place = (typeof PLACES)[number] | 'dock';

export interface BesideSelectionProps {
  readonly box: Box;
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly size: Size;
  /** What the bars at the edges cover. */
  readonly inset: Inset;
  readonly isCoarse: boolean;
  readonly live: { readonly current: Live };
  readonly step: Local<number>;
  /** What it must not cover, but for what is `selected`; arrows and their words only where nothing else is left. */
  readonly elements: Drawing['elements'];
  readonly selected: ReadonlySet<string>;
  /** Boxes on screen of the notices and the bars. */
  readonly taken?: readonly Box[];
  readonly bar: SelectionBarProps;
}

const between = (low: number, value: number, high: number) => Math.max(low, Math.min(high, value));

/** Where the bar is in each place around `on`, moved along the selection's side to stay on the board. */
function boxAt(place: Exclude<Place, 'dock'>, on: Box, { width, height }: Size, board: Box, away: number): Box {
  if (place === 'above' || place === 'below') {
    const x = between(board.x, on.x + (on.width - width) / 2, board.x + board.width - width);
    return { x, y: place === 'above' ? on.y - away - height : on.y + on.height + away, width, height };
  }
  const y = between(board.y, on.y + (on.height - height) / 2, board.y + board.height - height);
  return { x: place === 'end' ? on.x + on.width + away : on.x - away - width, y, width, height };
}

/** Only what is this close to a selection is in the way of its bar, on screen. */
const AROUND = 400;

function nearby(elements: Drawing['elements'], selected: ReadonlySet<string>, box: Box, zoom: number) {
  const near = grown(box, AROUND / zoom);
  const busy: Box[] = [];
  const arrows: Box[] = [];
  for (const element of elements) {
    if (element.isDeleted || selected.has(element.id) || (element.type === 'text' && element.containerId)) continue;
    const bounds = boundsOf(element);
    if (!overlaps(near, bounds)) continue;
    if (element.type !== 'arrow') {
      // A frame around the selection is no hindrance.
      if (!contains(bounds, box)) busy.push(bounds);
      continue;
    }
    // The box around a slanted arrow is mostly empty. Keep short pieces of it instead.
    const words = labelIn({ elements }, element.id);
    if (words) arrows.push(boundsOf(words));
    const run = globalPoints(element);
    for (let i = 1; i < run.length; i++) {
      const [[ax, ay], [bx, by]] = [run[i - 1], run[i]];
      const count = Math.min(100, Math.ceil((Math.hypot(bx - ax, by - ay) * zoom) / 32));
      for (let n = 0; n < count; n++) {
        const [from, to] = [n / count, (n + 1) / count];
        arrows.push({ x: Math.min(ax + (bx - ax) * from, ax + (bx - ax) * to), y: Math.min(ay + (by - ay) * from, ay + (by - ay) * to), width: Math.abs(bx - ax) / count, height: Math.abs(by - ay) / count });
      }
    }
  }
  return { elements, selected, box, zoom, busy, arrows };
}

function projected(box: Box, at: Camera, padding = 0): Box {
  const [x, y] = onScreen(at, [box.x, box.y]);
  return { x: x - padding, y: y - padding, width: box.width * at.zoom + padding * 2, height: box.height * at.zoom + padding * 2 };
}

/** Holds a bar beside the selection, clear of what is around it, or at the bottom where nothing is clear; out of the way while something is dragged. */
export function BesideSelection({ box, camera, rest, size, inset, isCoarse, live, step, elements: all, selected, taken = [], bar }: BesideSelectionProps) {
  void step.value;
  const { direction, textScale } = useEnv();
  const rtl = direction === 'rtl';
  // Large words need more of it, as far as the board goes.
  const room = Math.max(ROOM, Math.min(ROOM * textScale, size.width - inset.left - inset.right));
  const away = isCoarse ? AWAY.coarse : AWAY.fine;
  const laidOut = useLocal<Size | null>(null);
  const barSize = laidOut.value ?? USUAL;
  const last = useRef<{ readonly place: Place; readonly box: Box } | null>(null);
  const around = useRef<ReturnType<typeof nearby> | null>(null);
  const bounds = useSteady(box);
  const at = camera.value ?? rest;
  const { elements, carried, marquee } = live.current;
  if (elements.length || carried || marquee) return null;
  const on = projected(box, at);
  if (!overlaps(on, { x: 0, y: 0, ...size })) return null;
  const board: Box = { x: inset.left, y: inset.top - TOP_SLACK, width: size.width - inset.left - inset.right, height: size.height - inset.top - inset.bottom + TOP_SLACK };
  let cached = around.current;
  if (!cached || cached.elements !== all || cached.selected !== selected || cached.box !== bounds || cached.zoom !== at.zoom) {
    cached = nearby(all, selected, bounds, at.zoom);
    around.current = cached;
  }
  const { busy, arrows } = cached;
  const hindrances = [...busy.map(each => projected(each, at)), ...taken];
  // Another selection starts over; the same one, moved a little, still lies where it did.
  const kept = last.current && overlaps(last.current.box, box) ? last.current.place : null;
  const isClear = (place: (typeof PLACES)[number], slack: number, of: readonly Box[]) => {
    const wanted = boxAt(place, on, barSize, board, away);
    return contains(board, wanted) && !of.some(each => overlaps(each, grown(wanted, slack)));
  };
  const slack = kept === 'dock' ? SLACK : 0;
  const everything = [...hindrances, ...arrows.map(each => projected(each, at, 2))];
  const place: Place = kept && kept !== 'dock' && isClear(kept, 0, everything) ? kept
    : PLACES.find(each => isClear(each, slack, everything)) ?? (kept && kept !== 'dock' && isClear(kept, 0, hindrances) ? kept : PLACES.find(each => isClear(each, slack, hindrances))) ?? 'dock';
  if (laidOut.value) last.current = { place, box };

  let shown: Box;
  if (place === 'dock') {
    const { width, height } = barSize;
    shown = { x: board.x + (board.width - width) / 2, y: size.height - inset.bottom - height, width, height };
    // Over the hint line and whatever else stands there.
    for (const each of [...taken].sort((a, b) => b.y - a.y)) if (each.y > size.height / 2 && overlaps(each, shown)) shown = { ...shown, y: each.y - GAP - height };
  } else shown = boxAt(place, on, barSize, board, away);
  const x = place === 'end' ? shown.x : place === 'start' ? shown.x + shown.width - room : shown.x + shown.width / 2 - room / 2;
  // The drawing uses physical coordinates, but the bar aligns to the start of a line.
  const alignment = place === 'end' ? (rtl ? 'start' : 'end') : place === 'start' ? (rtl ? 'end' : 'start') : 'middle';
  // Shown before it is measured, it would jump, and a quick press meet the button beside the one that was meant.
  return (
    <view className={r.beside[alignment]} style={{ left: laidOut.value ? x : OUT_OF_SIGHT, top: shown.y, width: room }} data-place={place}>
      <view onLayout={({ width, height }) => { if (width !== laidOut.value?.width || height !== laidOut.value?.height) laidOut.set({ width, height }); }} className={r.beside.bar}><SelectionBar {...bar} /></view>
    </view>
  );
}
