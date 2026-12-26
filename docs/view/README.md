# LingXia View language

A LingXia page can render natively instead of in a WebView. Its View is written in a TSX dialect:
JSX over a fixed set of elements, styled with Tailwind utilities, compiled at build time, and laid out,
shaped and painted by the host. This guide is the complete reference for that dialect.

```tsx data={"id":"n1"}
import { useLocal, useRead } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const note = useRead(actions.note, { params: { id: data.id } });
  const draft = useLocal('');
  return (
    <page>
      <scroll className="grow">
        <view className="p-4 gap-3">
          <text role="heading" className="text-xl font-semibold">{note.value?.title ?? 'Loading…'}</text>
          <text className="text-sm text-muted whitespace-pre-line">{note.value?.body ?? ''}</text>
          <input bind={draft} aria-label="Reply" placeholder="Reply" className="px-3 py-2 rounded-lg border border-line-strong" />
          <button disabled={!draft.value} onClick={() => draft.set('')} className="px-4 py-2 rounded-lg bg-accent-solid text-on-accent-solid active:opacity-80">
            Send
          </button>
        </view>
      </scroll>
    </page>
  );
}
```

`View` is typed from the page's Logic beside it, `index.ts`:

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  data: { id: 'n1' },
  actions: {
    async note({ id }: { id: string }) {
      return { title: `Note ${id}`, body: 'Notes load from Logic, which owns the network.' };
    },
  },
});
```

`lingxia dev` and `lingxia build` write `./$types` from it under `.lingxia/types` (`lingxia gen types`
on a fresh checkout); the lxapp's `tsconfig.json` lists `.lingxia/types` in `rootDirs`.

## Mental model

- **View and Logic.** A page has a View (`index.tsx`, this language) and optionally Logic (`index.ts`,
  `definePage({ … })`). Logic owns data, network, storage and `lx.*`. The View renders `view.data` and calls
  Logic through `view.actions`: a promise, a stream of items, or a channel (`useChannel`) that carries
  messages both ways until either side closes it. The View has no `lx`, `fetch` or DOM; its only timers are `useTimer` and `useEvery`.
- **Where state lives.** What Logic reads or keeps goes in `data`; what only this piece of UI shows
  (a draft, an open menu) goes in `useLocal`.
- **Who carries out what.** The View may declare an intent that changes only its own picture, and the
  host carries it out (`<video src>`, `<webview src>`). Anything that changes the page stack or app
  state, or uses a capability, is carried out by Logic, including a `<button to>` or `<link to>`: the
  press reaches the page's Logic, which navigates. The View may send the host a hint that carries no authority and may be
  dropped.
- **No DOM.** Elements are not HTML elements. There is no `document`, no CSS file at runtime, no
  selector engine, no event bubbling. A tag you do not find in [elements](reference/elements.md) does not exist.
- **Candidate, then commit.** Every render produces a candidate frame. The host lays it out and, if
  anything fails, keeps the last good frame and discards the candidate with its state changes. Resources
  (`useRead`, `useChannel`, `useConfirmLeave`) start only once a frame commits.
- **Tailwind at build time.** The official Tailwind compiler runs when you build. Each utility is lowered
  to native style or refused with a diagnostic; nothing CSS-shaped runs on the device.
- **The host owns chrome.** Navigation bar, tab bar, status bar, safe areas, keyboard, pull-to-refresh,
  the IME and accessibility services belong to the host. The View lays out inside them.
- **One exact contract.** A page runs only on a host built from the same View contract; any other host
  refuses to start it (`VIEW_COMPAT`) instead of rendering wrongly.

## Platform status

Native rendering ships on **Android**, **iOS**, **macOS**, **HarmonyOS** and **Windows**.

## How to read this guide

Each chapter opens with a complete page that compiles; every example in the guide is compiled and
rendered by the test suite. Blocks marked `tsx error VIEW_…` show code that is refused with that code.

| Chapter | Covers |
| --- | --- |
| [Pages and components](guide/pages-and-components.md) | page config, `render`, components, props, keys |
| [Layout](guide/layout.md) | flex, grid, stack, sticky, fixed, insets, keyboard, bleed, size class, units |
| [Styling](guide/styling.md) | utilities, arbitrary values, variants, tokens, `style` |
| [Theme](guide/theme.md) | `theme.json`: accent, colors, charts, corners, text sizes, a host's theme |
| [Text](guide/text.md) | whitespace, fonts, numerics, rich text, links, selection |
| [Images and vectors](guide/images-and-vectors.md) | images, fit, caching, vectors, icons |
| [Canvas](guide/canvas.md) | `paint`, drawing from handlers, `paintFrame`, the 2D context, colors and fonts |
| [Video and web content](guide/video-and-web.md) | `<video>` and its player, full screen, `<webview>` and a shared live document |
| [Inputs and forms](guide/inputs-and-forms.md) | editors, styled text, paste, toggles, radios, sliders, keyboards, pickers |
| [Lists and scrolling](guide/lists-and-scrolling.md) | `<List>`, `<scroll>`, anchors, reach events, overscroll |
| [State and data](guide/state-and-data.md) | the three data hooks (`useRead`, `useAction`, `useChannel`), streams, hook keys, `useLocal`, `useRef`, `useElement`, `useEditor`, timers, `useNow`, `useConfirmLeave`, `useBackHandler`, unmounting |
| [Interaction](guide/interaction.md) | buttons, press states, pointers, gestures, hover, file drops, haptics, hit testing, key commands |
| [Overlays](guide/overlays.md) | dialogs, popovers, menus, sheets, the host bars |
| [Accessibility](guide/accessibility.md) | labels, roles, headings, live regions, hidden content |
| [RTL and i18n](guide/rtl-and-i18n.md) | direction, logical properties, `rtl:`, display language, a library's words, formatting numbers and dates |
| [Motion](guide/motion.md) | transitions, keyframe animations, reduced motion |
| [Diagnostics](guide/diagnostics.md) | build and runtime errors |
| [Limits and compatibility](guide/limits-and-compatibility.md) | bounds, host compatibility |
| [Coming from React](guide/coming-from-react.md) | what changes for React and DOM authors |

The [reference](reference/) is generated from the schema: [elements](reference/elements.md),
[styles](reference/styles.md), [utilities](reference/utilities.md), [variants](reference/variants.md),
[limits](reference/limits.md), [errors](reference/errors.md), [environment](reference/environment.md),
[semantics](reference/semantics.md).
