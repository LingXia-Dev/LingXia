# Limits and compatibility

```tsx
import { List, useEnv } from '@lingxia/view';

const rows = Array.from({ length: 10000 }, (_, i) => ({ id: `r${i}`, label: `Row ${i + 1}` }));

export function render() {
  const env = useEnv();
  return (
    <page>
      {env.renderer?.fallback === 'driver' && (
        <text role="status" className="px-4 py-2 text-xs bg-warning-soft">Rendering without the GPU on this device.</text>
      )}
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

A compiled page starts with a banner naming the contract it needs: the wire ABI, the highest field id
its JSX props, style keys and classes name, and the engine features it requires. The host checks the
banner before running any of the page's code:

- A host at least as new as the page runs it. Element, prop and style ids are only ever appended, so new
  hosts keep running old pages unchanged, and an older host runs a page that uses nothing newer.
- A host older than the banner refuses the page with `VIEW_COMPAT`. A newer field the banner could not see
  (a prop passed through a spread) fails the render that first writes it, with `VIEW_COMPAT` naming the
  prop. Either way the user sees "update the app"; the page itself is fine.
- An older host that lacks only accessibility details (`aria-describedby`, `aria-invalid`,
  `aria-required`, `aria-activedescendant`) runs the page without them and logs one `VIEW_COMPAT`
  warning in a dev session. Anything that changes layout, paint or behaviour needs the newer host.
- The page needs an engine that can interrupt runaway View code. Every host that renders native pages
  has one.

## Renderer fallback

Some GPU drivers crash while compiling the renderer's pipelines. The host records the device's adapter
before its first GPU frame; if that process dies, the adapter is never used again and pages render
through another GPU backend or on the CPU. `env.renderer.fallback` is `'driver'` while such a fallback
is in effect. The CPU path draws the same frames.

## Platform status

Native pages render on Android, iOS, macOS, HarmonyOS and Windows.

Known gaps, each a defect to fix rather than a rule to write against:

- HarmonyOS does not yet deliver `Shift+Enter` to an editor's `keys`, nor the arrow chords and
  `Mod+Enter` to `useKeyCommand`.
- A paste carries files only on macOS (pictures and files) and iOS (pictures); elsewhere
  `PasteEvent.files` is empty.
