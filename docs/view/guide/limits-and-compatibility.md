# Limits and compatibility

```tsx
import { List } from '@lingxia/view';

const rows = Array.from({ length: 10000 }, (_, i) => ({ id: `r${i}`, label: `Row ${i + 1}` }));

export function render() {
  return (
    <page>
      <List items={rows} getKey={row => row.id} renderItem={row => <text className="px-4 py-3 text-sm">{row.label}</text>}
        getItemHeight={() => 44} />
    </page>
  );
}
```

## Page limits

Both the View runtime and the host enforce fixed bounds on every frame; the current values are in
[limits](../reference/limits.md). The ones you meet first:

- **Nodes per frame.** Every rendered element counts, list rows included. A long list rendered with
  `map` inside a `<scroll>` hits it; a `<List>` renders only the rows near the viewport, so 10 000 items
  cost a screenful of nodes.
- **Depth.** Deeply nested wrapper components add depth without adding pixels; flatten them.
- **Runs per `<text>`.** Split very long rich text into several `<text>` paragraphs.
- **Item keys.** The keys `getKey` returns for all lists of a page share one byte budget; keep keys short ids, not content.
- **Images.** One resource has an encoded-size cap; a page has a budget of decoded image bytes painted at
  once, past which images get `onError` instead of failing the frame.
- **JavaScript time.** One render or callback may use a fixed amount of CPU time on the View's thread
  (twice that for a page's first render and for the one a theme, language, text-size or size-class
  change causes); a render that finishes past it is kept and warned about (`VIEW_OVERRUN`). Only a
  runaway script, interrupted at a much higher limit, stops the page with `VIEW_TIMEOUT`, and the
  page reloads when shown again. A busy machine does not count against it.

Exceeding a limit fails the frame with `VIEW_LIMIT`, `VIEW_LIST` or `VIEW_TEXT`, and the previous frame stays.
Per-element bounds (options, vector paths, gradient stops, grid tracks, shadow layers) are
stated in each chapter and checked the same way.

## Host compatibility

GPU release pages require `minRuntime` 0.41.0 or later and use the JavaScript runtime
inside the host SDK. The project still installs `@lingxia/view` for the
compiler, types and tests. Use `lingxia upgrade` to move those together.

A compiled page starts with a banner naming the exact View contract it was built for. The host runs
it only if its own contract is the same, and checks before running any of the page's code; any other
host refuses the page with `VIEW_COMPAT` and the user sees "update the app". Build the lxapp and the app
that renders it with the same LingXia version.

## Renderer fallback

Some GPU drivers crash while compiling the renderer's pipelines. The host records the device's adapter
before its first GPU frame; if two starts in a row crash there, that adapter is not used until its driver
or LingXia is updated, on Apple and Windows also until the app is. Pages draw with another graphics card
or on the CPU. The CPU draws the same frames, but there a `<webview>` and, except on Android, a `<video>`
fail with `E_NOT_SUPPORTED`, and WebGPU's `requestAdapter()` resolves null.

## Platform status

Native pages render on Android, iOS, macOS, HarmonyOS and Windows.

A paste carries pictures and files on Android, HarmonyOS, macOS and Windows, and pictures on iOS.
`player.seek()` rejects on HarmonyOS for every live stream, also one with a window to go back in.
On Android and HarmonyOS, a network file sent without a length can read as `live` until its length becomes known.
