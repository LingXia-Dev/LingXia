# Limits and compatibility

A page has limits so that one mistake cannot freeze or crash an app. You will rarely meet them. The one people
do meet is too many elements, and a `<List>` solves it:

```tsx
import { List } from '@lingxia/view';

const rows = Array.from({ length: 10000 }, (_, i) => ({
  id: `r${i}`,
  label: `Row ${i + 1}`,
}));

export function render() {
  return (
    <page>
      <List
        items={rows}
        getKey={row => row.id}
        renderItem={row => <text className="px-4 py-3 text-sm">{row.label}</text>}
        getItemHeight={() => 44}
      />
    </page>
  );
}
```

## The limits you may meet

| Limit | What to do |
| --- | --- |
| Elements on a page | Use `<List>` for long lists. It makes only the rows near the screen, so 10,000 items cost one screenful |
| Depth | Remove wrappers that add nothing |
| Parts of one `<text>` | Split a very long rich text into paragraphs |
| Keys of all lists together | Use short ids as keys, not content |
| Pictures drawn at once | Use `<List>`; one picture too many gets `onError`, and the page stays |
| Time for one render or handler | Do heavy work in Logic |

With too many elements, too much depth, text or keys, the frame fails with `VIEW_LIMIT`, `VIEW_LIST` or
`VIEW_TEXT` and the last good picture stays. One picture too many only gets `onError`, and a slow render is kept
with a warning. The numbers are in [limits](../reference/limits.md).

## Which app can show a page

A page and the app that shows it must be built with the same LingXia version. Otherwise the app refuses the page
before any of it runs, and people see "update the app" (`VIEW_COMPAT`).

A released lxapp with native pages needs `minRuntime` 0.41.0 or later. `lingxia upgrade` moves the packages of your
project together.

## Where pages run

Android, iOS, macOS, HarmonyOS and Windows. The differences:

- Pasting brings pictures and files on Android, HarmonyOS, macOS and Windows, and pictures on iOS.
- On HarmonyOS, `player.seek()` fails for every live stream, even one with a window to go back in.
- On Android and HarmonyOS, a file from the network that does not state its length can read as `live` until the
  length is known.

## Details

### Page size

Each side of a page can be 1 to 8192 device pixels. A 2560 × 1440 window at 2× uses
5120 × 2880 device pixels. For a size outside that range, `VIEW_VIEWPORT` gives the size and the limit.
A graphics device may have a lower limit. The page then shows nothing and reports `VIEW_SURFACE`.

The GPU reserves room for two frames. A small effect can still fit on a large page.
If a glass panel runs out of room, it keeps its solid fill. Glass returns when there is
1 MiB to spare. The frame report gives `size` as the reason when this turns all glass of the page,
or of the host's bar, solid.
Other groups can lose their opacity, mask or blur. If two frames cannot fit, the page
draws without backdrop filters.

A large backdrop may blur at lower resolution. A saturation-only filter runs at full
resolution or is skipped. A blur or a canvas shadow is also skipped if the picture with its spread is much
larger than the page or larger than the device allows, and the content draws without it.

### Render time

- One render or handler may use a fixed amount of processor time on the View's thread. The first render has
  twice that, and so does one caused by a new theme, language, text size or size class.
- A render that finishes late is kept, with a warning (`VIEW_OVERRUN`). Only code that does not stop, at a much
  higher limit, ends the page with `VIEW_TIMEOUT`. It loads again when it is next shown. A busy device does not count against you.

### Other limits

Options, vector paths, gradient stops, grid tracks and shadow layers have limits per element, given in
their chapters. The View and the host both check every frame.

### How versions are compared

A compiled page begins with the exact version of the View language it was built for. The host compares it with
its own. The JavaScript runtime is part of the app; the `@lingxia/view` package in your project is for the
compiler, types and tests.

`lingxia dev` is the exception: it runs the View runtime of your project's package. A fix in a newer patch of
`@lingxia/view` can therefore show in `dev` and be missing in a released app that was built with an older patch.

### Without a graphics processor

Some graphics drivers crash. If two starts in a row crash while the first page is prepared, that driver is
not used again until it or LingXia is updated (on Apple and Windows also until the app is). Pages are then drawn
by another graphics card or by the processor.

The processor draws the same picture, with these exceptions:

- Glass is a solid fill.
- On a page with a backdrop filter, nested groups can lose their opacity, mask or blur sooner than on the GPU,
  because each group takes room for a whole frame.
- A `<video>` fails with `E_NOT_SUPPORTED` except on Android.
- WebGPU's `requestAdapter()` gives null.

An app can also be built without the graphics part, with `gpu: false` under a platform in `lingxia.yaml`. The
same exceptions hold for it on every device; Android plays a video file, but not a stream the app pushes. On
macOS and Windows the terminal is left out too. The build names the pages that use a video or WebGPU.
Show `errorText(event.error)` from `onError`, or another way to the content.
