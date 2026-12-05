# Images and vectors

```tsx
import { useLocal, type VectorPath } from '@lingxia/view';

const icons: Record<'chevron' | 'star', VectorPath[]> = {
  chevron: [{ d: 'M9 6l6 6-6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' }],
  star: [{ d: 'M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7-6.3-3.9-6.3 3.9 1.7-7L2 9.5l7.1-.6z', fill: 'currentColor' }],
};

function Icon({ name, className }: { name: keyof typeof icons; className?: string }) {
  return <vector aria-hidden paths={icons[name]} className={className} />;
}

export function render() {
  const attempt = useLocal(0);
  const failed = useLocal(false);
  return (
    <page className="p-4 gap-4">
      <view className="grid *:col-start-1 *:row-start-1 w-full aspect-video rounded-xl overflow-hidden bg-line">
        <image
          src="https://images.example.com/cover.jpg"
          retryKey={String(attempt.value)}
          alt="Harbor at dusk"
          className="w-full h-full object-cover"
          onLoad={() => failed.set(false)}
          onError={error => failed.set(error.code === 'IMAGE_NETWORK')}
        />
        {failed.value && (
          <button onClick={() => attempt.set(attempt.value + 1)} className="self-center justify-self-center rounded-full bg-surface p-3 text-text">
            Retry
          </button>
        )}
      </view>
      <view className="flex-row items-center gap-3">
        <image src="images/avatar.png" alt="" className="w-10 h-10 rounded-full" />
        <text className="grow text-sm">Mina Park</text>
        <Icon name="star" className="w-5 h-5 text-warning" />
        <Icon name="chevron" className="w-5 h-5 text-faint rtl:-scale-x-100" />
      </view>
    </page>
  );
}
```

## `<image>`

`src` is one of:

- a path inside the lxapp package, without a leading `/` (`images/avatar.png`);
- an `lx://` URI the platform APIs hand you for managed files;
- an `http://` or `https://` URL whose host the lxapp is allowed to reach.

PNG, JPEG, WebP, GIF (its first frame) and SVG decode; another format gets `onError` with `IMAGE_FORMAT`.
Draw icons and other vector art with `<vector>`.
A resource may be up to 8 MiB encoded and its `src` up to 8 KiB.

Remote images go through the host's HTTP cache: they revalidate like any HTTP resource, and a cached
copy keeps showing when the device is offline.

### Size and fit

An unsized image is 64 × 64. Give it a size, or one dimension plus `aspect-*`. `object-cover` (fill and
crop, the default), `object-contain` (fit inside) and `object-fill` (stretch) set how the picture fills its box;
`object-top`, `object-left-bottom` or `object-[25%_75%]` align a covered or contained picture. Round or clip it with `rounded-*` and `overflow-hidden` on the image
or a parent. Images decode at the size they are painted, so a thumbnail of a large photo costs a
thumbnail's memory.

### Loading and errors

Loads are asynchronous. `onLoad` and `onError` fire once per `(src, retryKey)` pair, after the result
is on screen. `onError` receives an `ImageError`: `IMAGE_NOT_FOUND`, `IMAGE_NETWORK`, `IMAGE_SOURCE`
(refused or unresolvable), `IMAGE_TOO_LARGE`, `IMAGE_FORMAT` or `IMAGE_DECODE`, with a `message`;
`errorText(error)` words it for the person. A failed image stays failed until that pair changes: bump
`retryKey` to try again.
A thrown error inside these callbacks is reported without failing the frame.

A page paints at most 64 MiB of decoded images at once; an image past that budget gets `onError`
(`IMAGE_TOO_LARGE`) and a
placeholder. Long image lists should be virtual (`<List>`), which keeps only visible rows alive.

### Accessibility

`alt` names the image. `alt=""` marks it decorative and hides it from accessibility. `alt` is required:
leaving it out fails the build with `VIEW_A11Y`.

## `<vector>`

`<vector>` draws SVG path data natively. It is a leaf, 24 × 24 until sized.

| Prop | Meaning |
| --- | --- |
| `paths` | 1–32 paths: `{ d, fill, stroke, strokeWidth, strokeDasharray, strokeDashoffset, strokeLinecap, strokeLinejoin, transform, vectorEffect }` |
| `viewBox` | `[x, y, width, height]`, default `[0, 0, 24, 24]` |
| `gradients` | up to 8 named SVG gradients (`linear`, `radial` or `conic`, up to 16 stops), used as `fill: 'url(#id)'` |

`fill` and `stroke` take any CSS colour, a role (`'line-strong/65'`), `currentColor`, `none` or `url(#id)`; gradient stops take any colour but `currentColor`. `currentColor` is the
vector's text color, so `text-*` utilities color an icon. `transform` is an SVG transform list
(`translate`, `scale`, `rotate`, `skewX`, `skewY`, `matrix`). `vectorEffect: 'non-scaling-stroke'` keeps
stroke widths constant when the vector is scaled. `object-contain` (default) and `object-fill` map the
`viewBox` into the content box; drawing is clipped at the border box, so padding gives a stroke on an
edge point room.

```tsx
export function render() {
  return (
    <page className="p-4">
      <vector
        className="w-16 h-16"
        paths={[{ d: 'M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7-6.3-3.9-6.3 3.9 1.7-7L2 9.5l7.1-.6z', fill: 'url(#gold)', stroke: '#b45309', strokeWidth: 0.75 }]}
        gradients={{ gold: { type: 'radial', fx: 0.35, fy: 0.3, stops: [{ offset: 0, color: '#fff3b0' }, { offset: 1, color: '#f59e0b' }] } }}
      />
    </page>
  );
}
```

There is no `<svg>` element and no SVG file import; convert icons to path data at authoring time.

## Charts

`<plot>` draws a bar, line or pie chart from up to 128 values as one leaf. Axes, legends, labels and
tooltips are yours to lay out around it.

```tsx
import { useLocal } from '@lingxia/view';

const sales = [12, 18, 9, 24, 16];

export function render() {
  const picked = useLocal(-1);
  return (
    <page className="p-4 gap-2">
      <plot kind="bar" values={sales} colors={['chart-1']} aria-label="Weekly sales"
        selectedIndex={picked.value} onSelect={index => picked.set(index)} className="h-40" />
      <text className="text-sm tabular-nums">{picked.value >= 0 ? `Day ${picked.value + 1}: ${sales[picked.value]}` : 'Tap a bar'}</text>
    </page>
  );
}
```

`colors` takes 1–16 chart roles (`'chart-1'`…`'chart-5'`, the default), cycled over bars and slices; a line uses the first. Line charts take `smooth`, `area` and
`markerEmphasisScale`; bar and line charts take `domainMin`/`domainMax`, which must contain zero and every
value; pie charts take `pieLayout` (`center`, `innerRadius`, `outerRadius` as fractions of the box).
`onSelect` receives the tapped index, or `-1` when a tap outside clears the selection; keep the index in
state and pass it back as `selectedIndex`.

## Icons

Keep icons as path data in a component, as in the first example:

- Decorative icons, and icons inside a button that has text or a label, take `aria-hidden`.
- An icon-only button needs `aria-label` on the button.
- Icons that point along the reading direction (chevrons, arrows, send) mirror with `rtl:-scale-x-100`.

## Backgrounds

`bg-[url(…)]` is not supported. Put an `<image>` and the content in a `<view className="grid *:col-start-1 *:row-start-1">`:
its children share one cell and paint in order, as in the first example.
