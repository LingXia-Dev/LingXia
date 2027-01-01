# LingXia View language

This is how you write a page in LingXia: TSX, much like React, styled with Tailwind classes. The build
compiles it, and the device draws it itself, without a browser.

An *lxapp* is a small app made of such pages. The *host* is the app that shows it.

If you have not made a page yet, begin with [Build your first app](https://www.lingxia.app/guide/first-app/). If you
know React, read [Coming from React](guide/coming-from-react.md) first: it is the shortest way in.

## One page

A page usually has two files. The View says what it looks like:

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
          <text role="heading" className="text-xl font-semibold">
            {note.value?.title ?? 'Loading…'}
          </text>
          <text className="text-sm text-muted whitespace-pre-line">
            {note.value?.body ?? ''}
          </text>
          <input
            bind={draft}
            aria-label="Reply"
            placeholder="Reply"
            className="px-3 py-2 rounded-lg border border-line-strong"
          />
          <button
            disabled={!draft.value}
            onClick={() => draft.set('')}
            className="px-4 py-2 rounded-lg bg-accent-solid text-on-accent-solid
              active:opacity-80"
          >
            Send
          </button>
        </view>
      </scroll>
    </page>
  );
}
```

Logic says what it does. Its types reach the View by themselves:

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  data: { id: 'n1' },
  actions: {
    async note({ id }: { id: string }) {
      return {
        title: `Note ${id}`,
        body: 'Notes load from Logic, which owns the network.',
      };
    },
  },
});
```

Here the View asks Logic for a note, shows it, and lets someone type a reply.

## Five ideas to start with

1. **Logic holds the data, the View shows it.** The View saves nothing and has no access to
   the device. It calls an *action* in Logic and shows what comes back.
2. **Small things stay in the View.** A half-typed word or an open menu goes in `useLocal`. What Logic
   reads or keeps goes in `data`.
3. **These are not HTML elements.** There is a [fixed set](reference/elements.md), such as `<view>`,
   `<text>` and `<button>`. There is no `document`, no selector and no bubbling.
4. **Styles are settled when you build.** You write Tailwind classes. The build turns each into native
   style, or tells you it cannot.
5. **The phone's own parts stay its own.** The navigation bar, the tab bar, the keyboard and the screen
   reader belong to the system. Your page is laid out inside them.

Native pages run on **Android**, **iOS**, **macOS**, **HarmonyOS** and **Windows**.

## Find your way

Almost every chapter begins with a page that works, then goes through what you may want to do. Rare cases are
at the end, under *Details*.

| Chapter | Covers |
| --- | --- |
| [Pages and components](guide/pages-and-components.md) | page config, `render`, components, props, keys |
| [Layout](guide/layout.md) | flex, grid, stack, sticky, fixed, insets, keyboard, bleed, size class, units |
| [Styling](guide/styling.md) | utilities, arbitrary values, variants, tokens, `style` |
| [Glass](guide/glass.md) | see-through bars, buttons and menus; tints, joining controls, turning it off |
| [Theme](guide/theme.md) | `theme.json`: accent, colors, charts, corners, text sizes, a host's theme |
| [Text](guide/text.md) | whitespace, fonts, numerics, rich text, links, selection |
| [Images and vectors](guide/images-and-vectors.md) | images, fit, caching, vectors, icons |
| [Canvas](guide/canvas.md) | `paint`, drawing from handlers, `paintFrame`, the 2D context, colors and fonts |
| [Video and web content](guide/video-and-web.md) | `<video>` and its player, full screen, `<webview>` and a shared live document |
| [Inputs and forms](guide/inputs-and-forms.md) | editors, styled text, paste, toggles, radios, sliders, keyboards, pickers |
| [Lists and scrolling](guide/lists-and-scrolling.md) | `<List>`, `<scroll>`, anchors, reach events, overscroll |
| [State and data](guide/state-and-data.md) | the three data hooks (`useRead`, `useAction`, `useChannel`), streams, hook keys, `useLocal`, `useRef`, `useElement`, `useEditor`, timers, `useNow`, `useConfirmLeave`, `useBackHandler`, `useMotion`, `useCompass`, unmounting |
| [Interaction](guide/interaction.md) | buttons, press states, pointers, gestures, hover, file drops, haptics, hit testing, key commands |
| [Overlays](guide/overlays.md) | dialogs, popovers, menus, sheets, the host bars |
| [Accessibility](guide/accessibility.md) | labels, roles, headings, live regions, hidden content |
| [RTL and i18n](guide/rtl-and-i18n.md) | direction, logical properties, `rtl:`, display language, a library's words, formatting numbers and dates |
| [Motion](guide/motion.md) | transitions, keyframe animations, reduced motion |
| [Diagnostics](guide/diagnostics.md) | build and runtime errors |
| [Limits and compatibility](guide/limits-and-compatibility.md) | bounds, host compatibility |
| [Coming from React](guide/coming-from-react.md) | what changes for React and DOM authors |


Look up a single name in the [reference](reference/): [elements](reference/elements.md),
[styles](reference/styles.md), [utilities](reference/utilities.md), [variants](reference/variants.md),
[limits](reference/limits.md), [errors](reference/errors.md), [environment](reference/environment.md)
and [semantics](reference/semantics.md).

Every complete page here is compiled and drawn by our tests. A block marked as refused shows code that fails,
and the error you get.

## Details

- `lingxia dev` and `lingxia build` write the types behind `./$types` to `.lingxia/types`. On a fresh
  checkout, run `lingxia gen types`. The `tsconfig.json` lists that folder in `rootDirs`.
- An action answers once, as a stream of items, or as a channel that stays open both ways: see
  [State and data](guide/state-and-data.md).
- The View has no `lx`. It does have some of the browser's globals, such as `setTimeout` and `fetch`: see
  [what it has and has not](guide/state-and-data.md#what-the-view-has-and-has-not).
- What changes only the picture, such as `<video src>`, is carried out by the host at the View's
  request. What moves between pages, changes the app's state or uses the device goes through Logic,
  including `<button to>` and `<link to>`.
- Every render is tried first. If anything in it fails, the last good picture stays on screen and the
  state changes of that render are dropped. `useRead`, `useChannel` and `useConfirmLeave` start only
  once a render is on screen.
- A page runs only on a host built with the same version of this language. Another host refuses it
  with `VIEW_COMPAT` rather than draw it wrongly.
