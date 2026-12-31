# Motion

Fades, slides, springs and small loops. You describe the motion with classes and the device plays it,
without running your code for each frame.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const shown = useLocal(true);
  return (
    <page className="p-4 gap-4">
      <button
        onClick={() => shown.set(!shown.value)}
        className="self-start rounded-xl bg-accent-solid p-3 text-on-accent-solid
          active:scale-95 transition-transform duration-150"
      >
        {shown.value ? 'Fade out' : 'Fade in'}
      </button>
      <view
        className={`w-12 h-12 rounded-lg bg-accent transition-opacity duration-200
          ease-out ${shown.value ? 'opacity-100' : 'opacity-0'}`}
      />
      <view className="w-10 h-10 rounded-lg bg-danger motion-safe:animate-pulse
        motion-reduce:opacity-60" />
    </page>
  );
}
```

## Animate a change

Say what to animate, and for how long. When a class changes, the element moves from the old look to the
new one:

| Class | Animates |
| --- | --- |
| `transition` | all of the following |
| `transition-colors` | background, text color and border color |
| `transition-opacity` | opacity |
| `transition-transform` | `translate-*`, `scale-*`, `rotate-*` |
| `transition-shadow` | the shadow |

It runs when a render changes the class, and also for `active:`, `hover:` and `focus:`. If it changes
again on the way, it goes on from what is on screen.

`duration-*`, `delay-*` and `ease-*` set the timing. Better than milliseconds are the names of your
[theme](theme.md), because a theme can then change them everywhere at once:

- `duration-fast`, `duration-base` and `duration-slow`: 150, 200 and 300 ms unless the theme says
  otherwise.
- `ease-standard` for a change in place, `ease-enter` for what arrives, `ease-exit` for what leaves.

## Enter and exit

`starting:` is how an element looks just before it appears, and `exit:` how it looks when it has gone:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(false);
  return (
    <page className="p-4 gap-4">
      <button
        onClick={() => open.set(!open.value)}
        className="self-start rounded-xl bg-accent-solid px-4 py-2
          text-on-accent-solid"
      >
        Toggle
      </button>
      {open.value && (
        <view className="h-16 rounded-xl bg-surface-raised transition duration-200
          starting:opacity-0 starting:translate-y-2 exit:opacity-0
          exit:-translate-y-2" />
      )}
    </page>
  );
}
```

You only remove the element. It is drawn until its exit ends, but cannot be used any more, and the space
closes at once.

## Springs

A spring feels livelier than a curve. `ease-spring` does not bounce, `ease-spring-bouncy` does a little:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const on = useLocal(false);
  return (
    <page className="p-4">
      <button
        aria-label="Expand"
        onClick={() => on.set(!on.value)}
        className="w-40 rounded-full bg-surface-sunken p-1"
      >
        <view
          className={`w-8 h-8 rounded-full bg-accent transition-transform
            duration-500 ease-spring-bouncy
            ${on.value ? 'translate-x-30' : 'translate-x-0'}`}
        />
      </button>
    </page>
  );
}
```

A second tap on the way turns it around smoothly, because a spring keeps its speed.

## Open and close a box

`transition-size` lets a box grow or shrink to its new size:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(false);
  return (
    <page className="p-4 gap-2">
      <button
        onClick={() => open.set(!open.value)}
        className="h-11 rounded-lg bg-accent-solid text-on-accent-solid"
      >
        Details
      </button>
      <view
        className={`overflow-hidden rounded-lg bg-surface-raised transition-size
          duration-200 ${open.value ? 'h-24' : 'h-0'}`}
      >
        <text className="p-3">Shipped on Tuesday.</text>
      </view>
      <text className="transition-layout duration-200">Next section</text>
    </page>
  );
}
```

- Keep the content in the tree and change the box's height. Content you remove is gone before the box
  closes.
- `overflow-hidden` hides what does not fit.
- What comes after the box jumps, unless it has `transition-layout` with the same timing.

## Move rows to their new places

`transition-layout` slides an element from its old place to the new one. Put it on rows with a `key`, and
a new order, a new row or a removed one moves the others smoothly:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const rows = useLocal(['a', 'b', 'c']);
  return (
    <page className="p-4 gap-2">
      <button
        onClick={() => rows.set([...rows.value].reverse())}
        className="self-start rounded-xl bg-accent-solid px-4 py-2
          text-on-accent-solid"
      >
        Reverse
      </button>
      {rows.value.map(row => (
        <view
          key={row}
          className="h-10 rounded-lg bg-surface-raised transition-layout
            duration-200"
        />
      ))}
    </page>
  );
}
```

## Loop something

`animate-spin`, `animate-ping`, `animate-pulse` and `animate-bounce` run by themselves. `animate-none`
stops them. For your own, write `@keyframes` and an `--animate-*` token in `theme/index.css`:

```css
@theme {
  --animate-wiggle: wiggle 1s ease-in-out infinite;
  @keyframes wiggle {
    0%, 100% { transform: rotate(-3deg); }
    50% { transform: rotate(3deg); }
  }
}
```

Then `animate-wiggle` is a class.

## Change a drawing

`transition-[d]` on a `<vector>` moves its lines when `paths` changes, such as a chart that gets new
data:

```tsx
import { useLocal } from '@lingxia/view';

const weeks = [
  [12, 18, 15, 26, 22],
  [24, 14, 20, 12, 28],
];
const line = (values: number[]) =>
  values.map((v, i) => `${i ? 'L' : 'M'}${i * 25} ${40 - v}`).join(' ');

export function render() {
  const week = useLocal(0);
  return (
    <page className="p-4 gap-3">
      <vector
        viewBox={[0, 0, 100, 40]}
        className="w-full h-24 text-accent transition-[d] duration-300"
        paths={[
          {
            key: 'line',
            d: line(weeks[week.value]),
            fill: 'none',
            stroke: 'currentColor',
            strokeWidth: 2,
          },
        ]}
      />
      <button
        onClick={() => week.set(1 - week.value)}
        className="h-11 rounded-lg bg-accent-solid text-on-accent-solid"
      >
        Switch week
      </button>
    </page>
  );
}
```

A line changes smoothly when the old and the new path have the same commands in the same order.

To draw a line in, set `pathLength: 1` and `strokeDasharray: [1]`, and let `strokeDashoffset` go from
`1`, hidden, to `0`, drawn. You need not know its length. Butt caps keep a hidden line from showing a
dot.

## Respect reduced motion

Some people turn motion off in their system. Transitions then happen at once, and an animation shows the
element without it. You rarely have to do more. `motion-safe:` and `motion-reduce:` set classes for each
case, as the square in the first example does. They follow `env.reducedMotion`.

## Motion that code computes

For a game or a drawing that is different in each frame, use [`paintFrame`](canvas.md#motion-paintframe)
on a canvas. Do not move elements with a timer: `useEvery` repeats at most every 100 ms
([timers](state-and-data.md#wait-or-repeat-usetimer-and-useevery)).

## Details

### Timing

- `transition-all` animates all paint properties: opacity, transform, background, text color, border
  color and shadow.
- The defaults are 150 ms and `cubic-bezier(0.4, 0, 0.2, 1)`. `ease-[cubic-bezier(…)]` takes your own
  curve. A duration or a delay is at most 10 s.
- The theme's `duration` and `ease` are looked up on the device.
- The system's own animation speed scales every duration and delay. 0 counts as reduced motion.
- While a page is hidden, its motion pauses, and it goes on where it stopped.

### Changes that do not animate

- an element seen for the first time, without `starting:`
- a gradient background
- a shadow on an element whose corners differ
- a transform to `scale-0`, which draws nothing until it is there

Padding, margin, gap, insets and font size cannot animate:

```tsx error VIEW_CLASS_UNSUPPORTED
export function render() {
  return <page><view className="h-10 bg-accent transition-[padding]" /></page>;
}
```

### What cannot scale or rotate

A text field, a `<scroll>` or a `<slider>` cannot be scaled or rotated, nor can a box that holds one.
Move it with `translate-*`, or transform something beside it:

```tsx error VIEW_TRANSFORM
export function render() {
  return (
    <page>
      <view className="hover:scale-105">
        <input aria-label="Name" />
      </view>
    </page>
  );
}
```

This holds at rest, in a state and in a keyframe animation; the build names the class and the element.
With `starting:` and `exit:`, such a box only moves, and the build warns.

A `<webview>` stays live while it is moved. While its box fades, is masked or blurred, scales or rotates,
it shows a still picture and takes no input. That also holds for a scale or rotation the build cannot
see, such as in a computed `style`. Those it can see in class names are refused, except in `starting:`
and `exit:`.

### Spring rules

- `ease-[spring(0.4)]` sets the bounce, from 0 to 0.9. `ease-spring-bouncy` is 0.25.
- `duration-*` is how long the spring feels. It ends when it has settled.
- Transforms may go past their target. Opacity and colors do not.
- Keyframe animations take no spring.
- A `drag` element springs with the same timing:
  [Dragging an element](interaction.md#dragging-an-element).

### Entering and leaving

- `starting:` and `exit:` take paint properties only and use the element's own transition.
- A leaving element is still clipped by its old parent and scrolls with it, and a screen reader no longer
  finds it.
- Only the outermost removed element plays its exit. At most 64 play at once on a page; any more vanish.
- An element that comes back on its way out enters from where it had got to.
- On a hidden page and with reduced motion, elements come and go at once.

### Size and place

- `transition-size` covers both directions; `transition-[height]` and `transition-[width]` cover one. It
  and `transition-layout` add to the other `transition-*` classes and use the same `duration-*`,
  `delay-*` and `ease-*`.
- Layout runs once, at the new size. On the way only the background, border, shadow and clipping change,
  so text does not wrap anew.
- Taps and a screen reader see the final size from the first frame.
- `transition-layout` moves the place only. A new size is there at once. Taps follow the box where it is
  drawn.
- When more than 256 boxes move at a time, they land at once.

### Paths

- `strokeWidth`, `strokeDasharray`, `strokeDashoffset` and solid `fill` and `stroke` colors move with the
  path.
- A new path is matched with an old one by `key` when every path on both sides has one, otherwise by
  position.
- Commands are compared after arcs have become curves (`M`, `L`, `C`, …). If they differ, the new drawing
  shows at once.
- A dash list of another length, a gradient, caps, joins and the `viewBox` change at once.

### Keyframes

- They can animate opacity, transforms (translate, also in `%`, rotate and scale, written as `transform`)
  and `background-position`. Another property is refused (`VIEW_CLASS_UNSUPPORTED`).
- `background-position` takes percentages, with `from` and `to`. It moves a large gradient across its
  box: `background: linear-gradient(…) 0 0 / 250% 100%` with `bg-clip-text` makes text shimmer.
- The first and last keyframe may be left out, and each keyframe may have its own easing.
- Fill modes work as in CSS: `forwards` keeps the last keyframe, `backwards` shows the first during the
  delay, `both` does both.
- An element runs one animation. Several at once, `alternate` and `reverse` are refused.
- It starts when the element first appears on screen. A row that scrolls out of a list and back does not
  start again.
- A keyframe wins over a transition of the same property.
- With reduced motion, an animation written under `motion-safe:` or `motion-reduce:` plays when that
  variant applies.
- An inline `style.animation` fails with `VIEW_ANIMATION`. Use `animate-*`.

### Not supported

There are no shared-element transitions between pages, 3D transforms, `transition-behavior` or
scroll-driven animations.
