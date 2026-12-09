import { useLocal, useRef, type PinchEvent, type PointerInputEvent, type WheelInputEvent } from '@lingxia/view';
import { GLIDE, RUBBER_BAND } from './constants';
import { useGesture, type GestureAxis, type GestureEvent, type PanEvent, type SwipeEvent } from './useGesture';

export interface PanZoomState { readonly scale: number; readonly x: number; readonly y: number }

export interface PanZoomOptions {
  /** @default 1 */
  min?: number;
  /** @default 4 */
  max?: number;
  /** The scale a double tap goes to from `min`; a second returns. `false` turns it off. @default 2 */
  doubleTap?: number | false;
  /** One-finger and wheel panning by the hook. `false` when panning is a scroll's. @default true */
  pan?: boolean;
  /** A tap that was not a double tap: show or hide chrome. */
  onTap?: (event: GestureEvent) => void;
  /** A vertical swipe while not zoomed: close a viewer. The element keeps the vertical axis then, so a pager around it still pages. */
  onSwipe?: (event: SwipeEvent) => void;
  /** The gesture ended and the scale is inside its limits: commit it (a reader lays out wider). */
  onSettle?: (state: PanZoomState) => void;
  /** When it changes, the zoom returns to whole: the picture a viewer shows. */
  resetKey?: string | number;
}

export interface PanZoomBindings {
  onPinch: (event: PinchEvent) => void;
  onPointer?: (event: PointerInputEvent) => void;
  pointerAxis?: GestureAxis;
  onWheel?: (event: WheelInputEvent) => void;
}

export interface PanZoom extends PanZoomState {
  /** On the element that stands still; it needs `aria-label`. Transform a child that fills it. */
  readonly props: PanZoomBindings;
  readonly zoomed: boolean;
  /** True from a release, a double tap or a button until the next gesture moves it: apply the transition class only then. */
  readonly settling: boolean;
  /** From a handler: the visible zoom buttons call these. */
  zoomBy(factor: number): void;
  reset(): void;
}

interface Model extends PanZoomState { settling: boolean; key: string | number | undefined }

const EPSILON = 0.001;

/** `value + delta`, following only `RUBBER_BAND` of the part that goes further past `limit`. */
function follow(value: number, delta: number, limit: number) {
  const next = value + delta;
  if (Math.abs(next) <= limit || Math.abs(next) < Math.abs(value)) return next;
  const from = Math.abs(value) > limit ? value : Math.sign(next) * limit;
  return from + (next - from) * RUBBER_BAND;
}

/**
 * A scale and an offset with limits, driven by pinch, pan, wheel, double tap and the zoom keys.
 * The content fills the element at scale 1 and is transformed about its center:
 * `style={{ scale, translate: [x, y] }}`.
 */
export function usePanZoom(options: PanZoomOptions = {}): PanZoom {
  const { min = 1, max = 4, doubleTap = 2, pan = true, onTap, onSwipe, resetKey } = options;
  const latest = useRef(options);
  latest.current = options;
  const model = useRef<Model>({ scale: min, x: 0, y: 0, settling: false, key: resetKey });
  const size = useRef({ width: 0, height: 0 });
  // Only re-renders; the model above is what handlers read, so two events in one frame both count.
  const shown = useLocal<PanZoomState & { settling: boolean }>({ scale: min, x: 0, y: 0, settling: false });
  if (model.current.key !== resetKey) model.current = { scale: min, x: 0, y: 0, settling: false, key: resetKey };

  const commit = (next: Partial<Model>) => {
    model.current = { ...model.current, ...next };
    const { scale, x, y, settling } = model.current;
    shown.set({ scale, x, y, settling });
  };
  const limit = (scale: number) => ({ x: Math.max(0, ((scale - 1) * size.current.width) / 2), y: Math.max(0, ((scale - 1) * size.current.height) / 2) });
  const clamp = (value: number, bound: number) => Math.min(bound, Math.max(-bound, value));
  const settled = () => {
    const { scale, x, y } = model.current;
    latest.current.onSettle?.({ scale, x, y });
  };
  /** Scale to `next` keeping the content under `at` (a point in the box) where it is. */
  const about = (next: number, at: { x: number; y: number }) => {
    const { scale, x, y } = model.current;
    const k = next / scale;
    const cx = at.x - size.current.width / 2, cy = at.y - size.current.height / 2;
    return { scale: next, x: cx - k * (cx - x), y: cy - k * (cy - y) };
  };
  const settle = (at: { x: number; y: number }, velocity: [number, number] = [0, 0]) => {
    const scale = Math.min(max, Math.max(min, model.current.scale));
    const moved = about(scale, at);
    const bound = limit(scale);
    commit({
      scale,
      x: clamp(moved.x + velocity[0] * GLIDE, bound.x),
      y: clamp(moved.y + velocity[1] * GLIDE, bound.y),
      settling: true,
    });
    settled();
  };
  const measure = (event: { width: number; height: number }) => { size.current = { width: event.width, height: event.height }; };

  const onPinch = (event: PinchEvent) => {
    measure(event);
    if (event.phase === 'start') return commit({ settling: false });
    if (event.phase === 'move') {
      const { scale } = model.current;
      const raw = scale * event.scale;
      // Past a limit the scale follows a fraction of the fingers, in ratio.
      const past = raw > max && event.scale > 1 ? Math.max(scale, max) : raw < min && event.scale < 1 ? Math.min(scale, min) : null;
      const next = past === null ? raw : past * (raw / past) ** RUBBER_BAND;
      const from = { x: event.x - event.panX, y: event.y - event.panY };
      const moved = about(next, from);
      return commit({ scale: next, x: moved.x + event.panX, y: moved.y + event.panY, settling: false });
    }
    settle(event, event.phase === 'end' ? [event.velocityX ?? 0, event.velocityY ?? 0] : undefined);
  };

  const onPan = (event: PanEvent) => {
    measure(event);
    if (event.phase === 'start') return commit({ settling: false });
    if (event.phase === 'move') {
      const bound = limit(model.current.scale);
      return commit({ x: follow(model.current.x, event.panX, bound.x), y: follow(model.current.y, event.panY, bound.y) });
    }
    const center = { x: size.current.width / 2, y: size.current.height / 2 };
    settle(center, event.phase === 'end' ? [event.velocityX ?? 0, event.velocityY ?? 0] : undefined);
  };

  const onWheel = (event: WheelInputEvent) => {
    measure(event);
    if (event.phase === 'end') return settled();
    const bound = limit(model.current.scale);
    // A wheel's delta is a scroll distance: the content moves the other way.
    commit({ x: clamp(model.current.x - event.deltaX, bound.x), y: clamp(model.current.y - event.deltaY, bound.y), settling: false });
  };

  const reset = () => {
    commit({ scale: min, x: 0, y: 0, settling: true });
    settled();
  };
  const zoomBy = (factor: number) => {
    const next = Math.min(max, Math.max(min, model.current.scale * factor));
    if (next <= min + EPSILON) return reset();
    const { x, y, scale } = model.current;
    const bound = limit(next);
    commit({ scale: next, x: clamp((x * next) / scale, bound.x), y: clamp((y * next) / scale, bound.y), settling: true });
    settled();
  };
  const onDoubleTap = (event: GestureEvent) => {
    measure(event);
    if (doubleTap === false) return;
    if (model.current.scale > min + EPSILON) return reset();
    const moved = about(Math.min(max, Math.max(min, doubleTap)), event);
    const bound = limit(moved.scale);
    commit({ scale: moved.scale, x: clamp(moved.x, bound.x), y: clamp(moved.y, bound.y), settling: true });
    settled();
  };

  const { scale, x, y, settling } = model.current;
  const zoomed = scale > min + EPSILON;
  const panning = zoomed && pan;
  const gesture = useGesture({
    axis: panning ? 'both' : onSwipe ? 'y' : 'none',
    onTap: onTap && (event => latest.current.onTap?.(event)),
    onDoubleTap: doubleTap === false ? undefined : onDoubleTap,
    onPan: panning ? onPan : undefined,
    onSwipe: !zoomed && onSwipe ? event => latest.current.onSwipe?.(event) : undefined,
    enabled: panning || !!onTap || doubleTap !== false || !!onSwipe,
  });
  const props: PanZoomBindings = { onPinch, ...gesture.props };
  // Not zoomed, the wheel stays with the page under the cursor.
  if (panning) props.onWheel = onWheel;
  // `shown` is read so a commit re-renders; the model is the value.
  void shown.value;
  return { props, scale, x, y, zoomed, settling, zoomBy, reset };
}
