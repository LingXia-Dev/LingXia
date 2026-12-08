# Gestures

```ts
import { useGesture, usePanZoom, zone, zoomAbout } from '@liulidesign/core/gestures';
```

Two hooks over the View's `onPointer`, `onPinch` and `onWheel`. They run in the View, with the
element's box and one event per frame; Logic hears the outcome as an action.

## `useGesture(options)`

What one pointer does on one element: tap, double tap, hold, pan, swipe, and the keyboard and
screen-reader steps. Spread `g.props` (`onPointer`, `pointerAxis`, `pointerHold`) on a `view`,
`button`, `vector` or `canvas`; add `onPinch`, `onWheel` or `onContextMenu` yourself if needed.

```tsx
import { useEnv } from '@lingxia/view';
import { useGesture, zone } from '@liulidesign/core/gestures';

// A page of a vertical feed: the snapping scroll around it pages; this hears taps and holds.
export function FeedPage({ onToggle, onSeek, onFast }: { onToggle: () => void; onSeek: (by: number) => void; onFast: (on: boolean) => void }) {
  const env = useEnv();
  const g = useGesture({
    axis: 'none',
    onTap: onToggle,
    onDoubleTap: e => onSeek(zone(e, { columns: 2, direction: env.direction }).column === 0 ? -10 : 10),
    onHold: () => onFast(true),
    onHoldEnd: () => onFast(false),
  });
  return <view {...g.props} className="size-full" />;
}
```

| Option | Hears |
| --- | --- |
| `axis` | What the element keeps from the scroll around it: `x`, `y`, `both` (default) or `none` (taps and holds only) |
| `onTap` | A tap. With `onDoubleTap` it runs 300 ms later, if no second tap came |
| `onDoubleTap` | A second tap at the same place within 300 ms |
| `onHold`, `onHoldMove`, `onHoldEnd` | A press resting for the system's long-press time, with a haptic; then moves (`totalX`, `totalY` from the hold) and the end, `cancelled` when the system took it. A button under it does not click |
| `onPan` | `start`, `move` (`panX`, `panY` since the last; `totalX`, `totalY`), `end` with velocity, or `cancel`, once past 8 pt on a kept axis |
| `onSwipe` | A release 24 pt long at 400 pt/s, or 96 pt long at any speed not against it, within about 27° of a kept axis. `direction` is on screen, `inline` along the reading direction |
| `onAdjust` | `increment` or `decrement` from the arrow keys on the axis and a screen reader's adjust; needs `aria-valuenow` on the element |
| `enabled` | `false` returns no props |

A hold never becomes a pan or a swipe, and a pan's release is never a tap. `g.holding` is true
during a hold. `pointerHold` is set only with a hold callback.

## `usePanZoom(options)`

A scale and an offset with limits, driven by pinch (fingers, trackpad, Ctrl + wheel, `+`/`-`, a
screen reader's zoom actions), a one-finger pan and the wheel while zoomed, and a double tap.
Spread `z.props` on the element that stands still (it needs `aria-label`) and transform a child
that fills it:

```tsx
const z = usePanZoom({ max: 4 });
<view {...z.props} aria-label={alt} className="size-full overflow-hidden">
  <image src={src} alt="" style={{ scale: z.scale, translate: [z.x, z.y] }}
    className={z.settling ? 'size-full transition-transform duration-slow' : 'size-full'} />
</view>
```

| Option | Default | |
| --- | --- | --- |
| `min`, `max` | 1, 4 | Past either, and past an edge, it follows a third of the movement and springs back on release |
| `doubleTap` | 2 | The scale a double tap goes to, about the point; a second returns. `false` turns it off |
| `pan` | true | `false` when a scroll pans |
| `onTap` | | A tap that was not a double tap |
| `onSwipe` | | A vertical swipe while not zoomed (close a viewer); the element keeps the vertical axis |
| `onSettle` | | The gesture ended inside the limits: `{ scale, x, y }` |
| `resetKey` | | When it changes, it returns to whole (the picture shown) |

`z.zoomed`; `z.settling` is true from a release, double tap or button until the next gesture
moves it. `z.zoomBy(factor)` and `z.reset()` are for the visible zoom buttons. Not zoomed, the
element keeps no axis and no wheel, so a pager around it pages and the page scrolls.

## `zone` and `zoomAbout`

`zone(point, { columns, rows, direction })` is the grid cell a point is in, column 0 at the
reading side. `zoomAbout(at, start, scale, next)` is a zoomed range's new start that keeps the
fraction `at` of the view in place, for a chart's `onPinch`.

## Rules

- Every swipe has a visible control that does the same; a hold has a press-once toggle on the
  same `<button>` (`aria-pressed`); a double tap is a shortcut for a control.
- A sequence a swipe steps through gives the element `aria-valuenow`, `aria-valuemin`,
  `aria-valuemax` and `aria-valuetext`, and passes `onAdjust`.
- A feed of full-screen pages is a `snap-y` scroll, not a swipe: content follows the finger.
- Not on a `drag` element: its drag is native.
- A trackpad's two-finger swipe is the wheel, never a swipe.
