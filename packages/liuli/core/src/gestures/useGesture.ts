import { useEnv, useLocal, useRef, useTimer, type AdjustEvent, type PointerInputEvent, type WheelInputEvent } from '@lingxia/view';
import { DOUBLE_TAP_WAIT, PAN_START, SWIPE_AXIS_RATIO, SWIPE_DISTANCE, SWIPE_FAR, SWIPE_VELOCITY } from './constants';

/** Where and what: points in the element's content box, as on `PointerInputEvent`. */
export interface GesturePoint {
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  readonly pointerType: 'touch' | 'mouse' | 'pen';
  readonly timeStamp: number;
}

export interface PanEvent extends GesturePoint {
  readonly phase: 'start' | 'move' | 'end' | 'cancel';
  /** Since the previous event, as on `PinchEvent`: add it to an offset. */
  readonly panX: number; readonly panY: number;
  /** Since the pointer went down. */
  readonly totalX: number; readonly totalY: number;
  /** On `end`, points per second. */
  readonly velocityX?: number; readonly velocityY?: number;
}

export interface SwipeEvent extends GesturePoint {
  /** Where the content was pushed, on screen. */
  readonly direction: 'up' | 'down' | 'left' | 'right';
  /** The same along the reading direction: `left` is `end` in a right-to-left page. Null for up and down. */
  readonly inline: 'start' | 'end' | null;
  /** Where the pointer went down. */
  readonly fromX: number; readonly fromY: number;
  /** Speed along `direction`, points per second; 0 for a slow, long swipe. */
  readonly velocity: number;
}

export interface HoldEndEvent extends GesturePoint {
  /** How far the pointer is from where the hold began, as on `PanEvent`. */
  readonly totalX: number; readonly totalY: number;
  /** The system or the page took the gesture: discard, do not send. */
  readonly canceled: boolean;
}

export type GestureAxis = 'x' | 'y' | 'both' | 'none';

export interface GestureOptions {
  /** The axis the element keeps from the scroll around it; `none` keeps neither and hears taps and holds only. @default 'both' */
  axis?: GestureAxis;
  /** A tap. With `onDoubleTap` it waits out the double-tap window first. */
  onTap?: (event: GesturePoint) => void;
  onDoubleTap?: (event: GesturePoint) => void;
  /** The pointer rested for the system's long-press time. The gesture is the element's from here, and a button under it does not click. */
  onHold?: (event: GesturePoint) => void;
  onHoldMove?: (event: HoldEndEvent) => void;
  onHoldEnd?: (event: HoldEndEvent) => void;
  /** A one-pointer drag on a kept axis. Not with `axis: 'none'`. */
  onPan?: (event: PanEvent) => void;
  /** A release with enough speed or distance, or a trackpad swipe as far: once per swipe. Not with `axis: 'none'`. */
  onSwipe?: (event: SwipeEvent) => void;
  /** Arrow keys on the axis and a screen reader's adjust actions: `increment` forward, `decrement` back. Needs `aria-valuenow` on the element. */
  onAdjust?: (event: AdjustEvent) => void;
  /** @default true */
  enabled?: boolean;
}

/** What to spread on the element. */
export interface GestureBindings {
  onPointer?: (event: PointerInputEvent) => void;
  onAdjust?: (event: AdjustEvent) => void;
  onWheel?: (event: WheelInputEvent) => void;
  pointerAxis?: GestureAxis;
  /** @default false */
  pointerHold?: boolean;
}

export interface Gesture {
  /** Spread on a `view`, `button`, `vector` or `canvas`. */
  readonly props: GestureBindings;
  /** True between `onHold` and `onHoldEnd`; reading it in render re-renders on change. */
  readonly holding: boolean;
}

type Phase = 'idle' | 'pressed' | 'holding' | 'panning';
interface Track { phase: Phase; fromX: number; fromY: number; lastX: number; lastY: number }

const pointOf = (event: PointerInputEvent): GesturePoint => ({
  x: event.x, y: event.y, width: event.width, height: event.height,
  pointerType: event.pointerType, timeStamp: event.timeStamp,
});

/** The swipe a release makes, or null: far enough and fast enough, or far, along one axis. */
function swipeOf(axis: GestureAxis, dx: number, dy: number, velocityX = 0, velocityY = 0): Omit<SwipeEvent, keyof GesturePoint | 'inline' | 'fromX' | 'fromY'> | null {
  if (axis === 'none') return null;
  const horizontal = axis === 'x' || (axis === 'both' && Math.abs(dx) >= Math.abs(dy));
  const [d, other, v] = horizontal ? [dx, dy, velocityX] : [dy, dx, velocityY];
  if (axis === 'both' && Math.abs(d) < SWIPE_AXIS_RATIO * Math.abs(other)) return null;
  const along = Math.sign(d) * v;
  const qualifies = (Math.abs(d) >= SWIPE_DISTANCE && along >= SWIPE_VELOCITY) || (Math.abs(d) >= SWIPE_FAR && along >= 0);
  if (!qualifies) return null;
  const direction = horizontal ? (d > 0 ? 'right' : 'left') : d > 0 ? 'down' : 'up';
  return { direction, velocity: Math.max(0, along) };
}

/**
 * Tap, double tap, hold, pan, swipe and step on one element, from its `onPointer`. One pointer is
 * one gesture: a hold never becomes a pan or a swipe, and a pan's release is never a tap.
 */
export function useGesture(options: GestureOptions): Gesture {
  const latest = useRef(options);
  latest.current = options;
  const track = useRef<Track>({ phase: 'idle', fromX: 0, fromY: 0, lastX: 0, lastY: 0 });
  const holding = useLocal(false);
  const wheel = useRef({ x: 0, y: 0, from: 0, judged: false });
  const wait = useTimer();
  const env = useEnv();
  const direction = env.direction;
  const { axis = 'both', enabled = true, onHold, onHoldMove, onHoldEnd, onAdjust } = options;
  if (!enabled) return { props: {}, holding: holding.value };

  const holdEvent = (event: PointerInputEvent, canceled: boolean): HoldEndEvent =>
    ({ ...pointOf(event), totalX: event.x - track.current.fromX, totalY: event.y - track.current.fromY, canceled });
  const pan = (event: PointerInputEvent, phase: PanEvent['phase'], dx: number, dy: number) => latest.current.onPan?.({
    ...pointOf(event), phase, panX: dx, panY: dy, totalX: event.x - track.current.fromX, totalY: event.y - track.current.fromY,
    ...(phase === 'end' ? { velocityX: event.velocityX ?? 0, velocityY: event.velocityY ?? 0 } : {}),
  });
  const swipe = (event: PointerInputEvent) => {
    const on = latest.current.onSwipe;
    const { fromX, fromY } = track.current;
    const found = on && swipeOf(axis, event.x - fromX, event.y - fromY, event.velocityX, event.velocityY);
    if (!on || !found) return;
    const inline = found.direction === 'up' || found.direction === 'down' ? null
      : (found.direction === 'right') === (direction !== 'rtl') ? 'end' : 'start';
    on({ ...pointOf(event), ...found, inline, fromX, fromY });
  };
  // A trackpad swipe arrives as wheel events: one swipe per gesture, judged on the fingers' own
  // travel when they lift (the glide starts) or the gesture ends.
  const onWheel = (event: WheelInputEvent) => {
    const w = wheel.current;
    if (event.phase === 'start') Object.assign(w, { x: 0, y: 0, from: event.timeStamp, judged: false });
    if (w.judged) return;
    if (!event.momentum) { w.x -= event.deltaX; w.y -= event.deltaY; }
    if (!event.momentum && event.phase !== 'end') return;
    w.judged = true;
    const on = latest.current.onSwipe;
    const seconds = Math.max((event.timeStamp - w.from) / 1000, 0.001);
    const found = on && swipeOf(axis, w.x, w.y, w.x / seconds, w.y / seconds);
    if (!on || !found) return;
    const inline = found.direction === 'up' || found.direction === 'down' ? null
      : (found.direction === 'right') === (direction !== 'rtl') ? 'end' : 'start';
    on({ x: event.x, y: event.y, width: event.width, height: event.height, pointerType: 'mouse', timeStamp: event.timeStamp, ...found, inline, fromX: event.x, fromY: event.y });
  };
  const tap = (event: PointerInputEvent) => {
    const { onTap, onDoubleTap } = latest.current;
    const point = pointOf(event);
    if (!onDoubleTap) return onTap?.(point);
    if (event.taps === 2) {
      wait.cancel();
      return onDoubleTap(point);
    }
    if (onTap) wait.after(DOUBLE_TAP_WAIT, () => latest.current.onTap?.(point));
  };
  const endHold = (event: PointerInputEvent, canceled: boolean) => {
    holding.set(false);
    latest.current.onHoldEnd?.(holdEvent(event, canceled));
  };

  const onPointer = (event: PointerInputEvent) => {
    const state = track.current;
    switch (event.phase) {
      case 'down':
        if (state.phase === 'holding') holding.set(false);
        track.current = { phase: 'pressed', fromX: event.x, fromY: event.y, lastX: event.x, lastY: event.y };
        return;
      case 'hold':
        if (state.phase !== 'pressed') return;
        state.phase = 'holding';
        holding.set(true);
        latest.current.onHold?.(pointOf(event));
        return;
      case 'move': {
        if (state.phase === 'holding') return latest.current.onHoldMove?.(holdEvent(event, false));
        const dx = event.x - state.lastX, dy = event.y - state.lastY;
        if (state.phase === 'panning') {
          state.lastX = event.x;
          state.lastY = event.y;
          pan(event, 'move', dx, dy);
          return;
        }
        if (state.phase !== 'pressed' || axis === 'none') return;
        const tx = event.x - state.fromX, ty = event.y - state.fromY;
        const moved = axis === 'x' ? Math.abs(tx) : axis === 'y' ? Math.abs(ty) : Math.hypot(tx, ty);
        if (moved <= PAN_START) return;
        state.phase = 'panning';
        state.lastX = event.x;
        state.lastY = event.y;
        pan(event, 'start', 0, 0);
        pan(event, 'move', tx, ty);
        return;
      }
      case 'up': {
        const phase = state.phase;
        state.phase = 'idle';
        if (phase === 'holding') return endHold(event, false);
        if (phase === 'panning') {
          pan(event, 'end', 0, 0);
          return swipe(event);
        }
        if (phase !== 'pressed') return;
        if (event.taps) return tap(event);
        return swipe(event);
      }
      case 'cancel': {
        const phase = state.phase;
        state.phase = 'idle';
        if (phase === 'holding') endHold(event, true);
        else if (phase === 'panning') pan(event, 'cancel', 0, 0);
        return;
      }
      default:
    }
  };

  const props: GestureBindings = { onPointer, pointerAxis: axis };
  if (onAdjust) props.onAdjust = event => latest.current.onAdjust?.(event);
  if (options.onSwipe && axis !== 'none') props.onWheel = onWheel;
  // Only a hold callback asks for the hold, so an element without one keeps the plain arbitration.
  if (onHold || onHoldMove || onHoldEnd) props.pointerHold = true;
  return { props, holding: holding.value };
}
