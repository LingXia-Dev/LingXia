# Images and vectors

Use `<image>` for photos and pictures, and `<vector>` for icons and other shapes.

```tsx
import { useLocal, type VectorPath } from '@lingxia/view';

const icons: Record<'chevron' | 'star', VectorPath[]> = {
  chevron: [
    {
      d: 'M9 6l6 6-6 6',
      fill: 'none',
      stroke: 'currentColor',
      strokeWidth: 2,
      strokeLinecap: 'round',
      strokeLinejoin: 'round',
    },
  ],
  star: [
    {
      d: 'M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7-6.3-3.9-6.3 3.9 1.7-7L2 9.5l7.1-.6z',
      fill: 'currentColor',
    },
  ],
};

function Icon({
  name,
  className,
}: {
  name: keyof typeof icons;
  className?: string;
}) {
  return <vector aria-hidden paths={icons[name]} className={className} />;
}

export function render() {
  const attempt = useLocal(0);
  const failed = useLocal(false);
  return (
    <page className="p-4 gap-4">
      <view className="grid *:col-start-1 *:row-start-1 w-full aspect-video
        rounded-xl overflow-hidden bg-line">
        <image
          src="https://images.example.com/cover.jpg"
          retryKey={String(attempt.value)}
          alt="Harbor at dusk"
          className="w-full h-full object-cover"
          onLoad={() => failed.set(false)}
          onError={e => failed.set(e.error.code === 'E_NETWORK')}
        />
        {failed.value && (
          <button
            onClick={() => attempt.set(attempt.value + 1)}
            className="self-center justify-self-center rounded-full bg-surface p-3
              text-text"
          >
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

## Show a picture

`src` is one of:

- a file in your lxapp, without a leading `/`: `images/avatar.png`
- a web address, `https://…`, if the lxapp may reach that host
- an `lx://` address that a platform API gave you

Every picture needs an `alt` (`VIEW_A11Y` otherwise). Describe what it shows, or write `alt=""` if it is only
decoration.

## Set its size

A picture without a size takes its own, one picture pixel to one px, and is empty until it has loaded. Give it
a width and a height, or one of them and `aspect-*`, so that the page does not jump.

| Class | How the picture fills its box |
| --- | --- |
| `object-cover` (default) | fills it and cuts off the rest |
| `object-contain` | fits inside it |
| `object-fill` | stretches |

`object-top`, `object-left-bottom` or `object-[25%_75%]` choose which part stays visible. Round it with
`rounded-*`.

You can use a large photo as a thumbnail: it is decoded at the size you show, so it takes only a
thumbnail's memory.

## When it does not load

`onError` tells you; show something in its place. Trying again needs a change, so raise `retryKey`, as the
first example does. `errorText(e.error)` is a sentence you can show.

`placeholder="images/blank.png"` shows another picture until this one has loaded, and if
loading fails.

`onLoad` tells you when the picture is on screen. Each fires once for a given `src` and `retryKey`.

## Put text over a picture

`bg-[url(…)]` is not supported. Put the picture and the text in the same grid cell, as in the first example:
`grid *:col-start-1 *:row-start-1`. They are drawn in order, so the text comes last.

## Icons

An icon is SVG path data. Keep the paths in one component, like `Icon` above, and color it with `text-*`.

- An icon beside a label takes `aria-hidden`.
- A button with only an icon needs `aria-label` on the button.
- An arrow that points along the reading direction needs `rtl:-scale-x-100`.

There is no `<svg>` element, and you cannot import an SVG file as an icon. Copy its path data. (`<image>` does
show SVG files.)

## Draw a shape

`<vector>` takes one or more paths, and gradients to fill them with:

```tsx
export function render() {
  return (
    <page className="p-4">
      <vector
        className="w-16 h-16"
        paths={[
          {
            d: 'M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7-6.3-3.9-6.3 3.9 1.7-7L2 9.5l7.1-.6z',
            fill: 'url(#gold)',
            stroke: '#b45309',
            strokeWidth: 0.75,
          },
        ]}
        gradients={{
          gold: {
            type: 'radial',
            fx: 0.35,
            fy: 0.3,
            stops: [
              { offset: 0, color: '#fff3b0' },
              { offset: 1, color: '#f59e0b' },
            ],
          },
        }}
      />
    </page>
  );
}
```

| Prop | Meaning |
| --- | --- |
| `paths` | 1 to 32 paths: `{ d, fill, stroke, strokeWidth, strokeDasharray, strokeDashoffset, strokeLinecap, strokeLinejoin, transform, vectorEffect }` |
| `viewBox` | `[x, y, width, height]`, `[0, 0, 24, 24]` if you leave it out |
| `gradients` | up to 8 by name: `linear`, `radial` or `conic`, up to 16 stops each; use one as `fill: 'url(#id)'` |

It is 24 × 24 until you size it.

## Charts

There is no chart element, because a chart is shapes. `@liulidesign/charts` draws bars, lines and pies with
`<vector>`, with axes, legends, a readout, keyboard steps and a spoken summary. You can draw your own the same
way.

## Details

### Files and limits

- PNG, JPEG, WebP, GIF (first frame) and SVG. Another format fails with `E_NOT_SUPPORTED`.
- A file may be up to 8 MiB, and a `src` up to 8 KiB.
- A page draws at most 64 MiB of decoded pictures at once. One beyond that shows a placeholder and gets
  `onError`. For many pictures use a `<List>`, which keeps only the rows in view.
- An SVG's text and embedded images are not drawn. Its filters are, except those with lighting, `feTurbulence`,
  `feDisplacementMap` or `feConvolveMatrix`: that content shows unfiltered, and the log says so.
- An SVG that is too costly to draw (large filters, masks, patterns) is drawn with fewer pixels in the same
  box, and the log says so. If that is still too much, it fails with `E_QUOTA`.
- Web pictures use the host's HTTP cache. They are checked again like any HTTP resource, and a cached one
  still shows offline.

### Error codes

| `error.code` | `reason` | Why |
| --- | --- | --- |
| `E_NOT_FOUND` | | there is no such file |
| `E_NETWORK` | | the network failed |
| `E_INVALID_ARG` | `sourceInvalid` | the address is refused or means nothing |
| `E_QUOTA` | `imageTooLarge` | too large, or over the page's budget |
| `E_NOT_SUPPORTED` | `imageFormatUnsupported` | an unknown format |
| `E_INVALID_DATA` | `imageDecodeFailed` | the file is damaged |

`onLoad` and `onError` come after the result is on screen. If one of them throws, it is reported and the
page stays.

### Vector drawing

- `fill` and `stroke` take any CSS color, a role (`'line-strong/65'`), `currentColor`, `none` or `url(#id)`.
  `currentColor` is the text color of the vector; gradient stops do not take it.
- `transform` is an SVG list of `translate`, `scale`, `rotate`, `skewX`, `skewY` and `matrix`.
- `vectorEffect: 'non-scaling-stroke'` keeps a line's width when the vector is scaled.
- `object-contain` (default) and `object-fill` fit the `viewBox` to the box inside the padding. Drawing is cut
  off at the border, so padding gives a line at the edge some room.
- A `<vector>` has no children.
