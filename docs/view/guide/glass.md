# Glass

Glass lets the content behind a floating bar or button shine through. Use it for navigation and actions
that float. Keep lists, forms and cards solid.

Menus, pickers, action sheets and alerts are glass already. For a control of your own, add one class and
no background:

| Class | For | Text |
| --- | --- | --- |
| `glass-regular` | bars and floating controls | `text-text` |
| `glass-clear` | controls over photos or video | bold; `text-on-media` over a dim layer, else `text-text` |
| `glass-prominent` | the one main action, in the accent color | `text-on-accent` |

```tsx
import { useLocal } from '@lingxia/view';

const photos = ['lake', 'forest', 'pier', 'dunes'];

export function render() {
  const saved = useLocal(false);
  return (
    <page>
      <scroll className="grow">
        <view className="gap-2 p-2 pb-24">
          {photos.map(photo => (
            <image
              key={photo}
              src={`https://images.example.com/${photo}.jpg`}
              alt={photo}
              className="w-full aspect-video rounded-xl object-cover"
            />
          ))}
        </view>
      </scroll>
      <view className="fixed bottom-4 self-center flex-row gap-2 rounded-full
        glass-regular p-2">
        <button
          className="rounded-full px-4 py-2 text-text"
          onClick={() => saved.set(false)}
        >
          Cancel
        </button>
        <button
          className="rounded-full px-4 py-2 text-text"
          onClick={() => saved.set(true)}
        >
          Save
        </button>
      </view>
    </page>
  );
}
```

This toolbar is one glass surface with transparent buttons in it.

Liuli components paint their own background, so they have a prop instead:

- `variant="glass"` or `"glass-prominent"` on `Button`, `IconButton` and `ButtonGroup`; `variant="glass"`
  on `ToggleButton`.
- `glass` on `TopBar`, `SearchField`, `Dialog`, `Popover`, `ToastRegion`, `CommandPalette` and
  `JumpToLatest`.

The device decides whether it draws glass or a solid fill, and a page cannot ask. Check that labels, focus
rings and selected states read well in both. Tests can ask for either:
`t.app.view.environment({ glass: 'solid' })` or `{ glass: 'glass' }`.

## Details

### Glass or solid

Glass is always solid with a component's `glass={false}`, a theme's `"glass": "solid"`, high contrast, and
reduced transparency where the system reports it. A test cannot turn glass on in those cases, nor on a page
drawn without a GPU.

To turn glass off in the whole lxapp, `lx.ui`'s dialogs included, write in `theme.json`:

```json
{ "glass": "solid" }
```

An lxapp without `theme.json` uses the host's theme. Adding the file replaces it, so set your accent there
too.

What a variant is for will not change. How glass looks may change in any release: its blur, light and shadow, its
solid fill, how it moves, joins and nests, how it guards contrast and which devices draw it. Do not compare
its pixels in tests.

### What is glass by itself

- Glass without asking: menus, pickers, action sheets and alerts, from Liuli and from `lx.ui`, and the panel
  of a `<select>` or of a date or time `<input>`. The field stays solid.
- It may be glass: the pressed thumb of a `Switch` or `Slider`, and an `immersive` tab bar over a GPU page.
- Everything else is solid until you ask for glass, also a toast, a tooltip and a command palette.
- A `Menu` with a `header` or `footer` is solid, because your content might not read well on glass. `glass`
  keeps it glass if that content is plain `text-text`; `glass={false}` makes any `Menu` solid.
- A `full` dialog and an inline `CommandPalette` stay solid. In a glass dialog the main button stays
  `variant="primary"`. A glass `ToggleButton` fills with the accent while it is on.

### Glass rules

- A solid `bg-*` would cover the glass; the build warns where it can tell (`VIEW_GLASS`).
- The classes go on a `<view>`, `<button>`, `<popover>` or `<dialog>`.
- `glass-tint-info`, with any role or color, tints the glass: `glass-prominent glass-tint-info text-on-accent`,
  or `glassTint="info"` in Liuli. `glass-tint-info/40` is lighter. The solid fill keeps the tint only on
  `glass-prominent`, so a tint must not be the only sign of something. Where `on-accent` would not read, it becomes black or
  white.
- Glass helps opaque text and icons to stay readable, but promises nothing. Give small labels `text-text` and
  medium weight or more. Check see-through text, gradients and images over bright and dark content. Labels
  that need opposite backgrounds need separate surfaces. Over bright photos, put a dim layer under
  `glass-clear`.
- Do not put glass on glass: it is drawn as a plain fill. So is glass in a rotated or unevenly scaled box. In a
  glass toolbar give Liuli buttons `variant="ghost"`. In a glass `TopBar` they are `ghost` unless you say
  otherwise, and a `SegmentedControl` tints the glass by itself.
- `glass-*` takes the place of `backdrop-blur-*` on the same element.
- Over a `<webview>`, glass shows the page behind it, not the web content.
- Corners look right when they share a center: give an inner control the outer radius minus the space between
  the two edges, or use `rounded-full` inside a capsule.

### Controls that join

Separate glass controls can flow together when they are close. Put `glass-merge` on their parent, beside its
`gap-*`:

- Direct children with the same variant and tint, and labels all light or all dark, join where the gap is
  under three spacing steps (12px by default). `glass-merge-<n>` sets another distance, in the steps of
  `gap-<n>`, up to `glass-merge-8`. At `glass-merge-0` only those that touch join.
- The parent is a `<view>` that holds only what joins, without glass, background or backdrop filter.
- Other mixes stay separate, and so does a group of more than eight.
- A Liuli `ButtonGroup` whose buttons are attached is one surface already. Use separate buttons when each needs its own tint.

To let one glass control turn into another in the same place, give both the same `glassId`:

```tsx
import { useId, useLocal } from '@lingxia/view';

export function render() {
  const player = useId();
  const playing = useLocal(false);
  return (
    <view className="items-center">
      {playing.value ? (
        <button
          glassId={player}
          className="rounded-full glass-regular px-6 py-3 text-text"
          onClick={() => playing.set(false)}
        >
          Pause playback
        </button>
      ) : (
        <button
          glassId={player}
          className="rounded-full glass-regular p-3 text-text"
          onClick={() => playing.set(true)}
        >
          Play
        </button>
      )}
    </view>
  );
}
```

- It works on `<view>`, `<button>`, and Liuli's `Button` and `IconButton`. The new action works at once.
- An id is up to 256 bytes without spaces, and only one element on the page may have it at a time. In a list, call
  `useId()` in each row component.
- Keep both under the same parent and in the same layer, and give the outgoing one no `exit:`. With reduced motion there is
  no transition.

### Bars over a scroll

- The host tab bar, a glass `TopBar` and a horizontal glass `ButtonGroup` soften the content that scrolls
  under them. `scrollEdgeEffect="none"` on the last two turns that off, if your scroll already has a mask.
- A `TopBar` floats only where you put it: after the scroll, in `<view className="absolute inset-x-2 top-2">`.
- For a bar of your own, add `scroll-edge-auto` to its `<view>`, make bar and scroll siblings, and put the bar
  last.
- Pad the scroll so that its first and last rows clear the bar.
