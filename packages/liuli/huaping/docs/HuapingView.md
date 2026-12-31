<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# HuapingView

A hand-drawn whiteboard drawing, read: pan, zoom, fit and links. Status: preview.

```ts
import { HuapingProvider, useHuapingNav, HuapingView } from '@liulidesign/huaping/HuapingView';
```

HuapingView shows a drawing of shapes, arrows, notes, pen strokes, text and pictures in a hand-drawn style. It shows a drawing the page holds (`drawing`), or follows a live one that Logic serves (`channel` and `drawingKey`), so a change by a person or an agent appears as it lands. The whole drawing fits its box until the reader moves it.

## Examples

### A sketch with a link

```tsx
import { useLocal } from '@lingxia/view';
import { FILLS, STROKES, sketch } from '@liulidesign/huaping/schema';
import { HuapingView } from '@liulidesign/huaping/HuapingView';

const signIn = sketch()
  .text('title', 'Signing in', [0, -110], { fontSize: 36 })
  .shape('person', 'ellipse', [0, 20, 150, 90], { text: 'Person', backgroundColor: FILLS.cream })
  .shape('form', 'rectangle', [260, 20, 180, 90], { text: 'Sign-in form', backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
  .shape('check', 'diamond', [560, -5, 190, 140], { text: 'Known?', backgroundColor: FILLS.mint, strokeColor: STROKES.green })
  .shape('session', 'rectangle', [570, 240, 170, 84], { text: 'Session', backgroundColor: FILLS.mint, fillStyle: 'cross-hatch', strokeColor: STROKES.green, link: 'https://example.com/session' })
  .shape('note', 'stickynote', [40, 200, 180, 150], { text: 'Lock after five wrong tries' })
  .arrow('a1', 'person', 'form')
  .arrow('a2', 'form', 'check', { text: 'e-mail' })
  .arrow('a3', 'check', 'session', { text: 'yes', strokeColor: STROKES.green })
  .arrow('a4', 'note', 'form', { strokeStyle: 'dashed', strokeColor: STROKES.red })
  .drawing();

export function Whiteboard() {
  const opened = useLocal('');
  return (
    <view className="gap-2">
      <HuapingView drawing={signIn} label="Signing in" onLinkClick={(href, { elementId }) => opened.set(href + ' from ' + elementId)} className="h-96 rounded-container border border-line" data-testid="board" />
      <text className="text-footnote text-muted">{opened.value ? `Would open ${opened.value}` : 'Session is linked: press it.'}</text>
    </view>
  );
}
```

### Inside a text

```tsx
import { FILLS, STROKES, sketch } from '@liulidesign/huaping/schema';
import { HuapingView } from '@liulidesign/huaping/HuapingView';

const screens = sketch()
  .frame('home', 'Home', [0, 0, 260, 420])
  .frame('list', 'Results', [320, 0, 260, 420])
  .shape('bar', 'rectangle', [20, 20, 220, 44], { text: 'Search', strokeWidth: 1, fontSize: 16 })
  .shape('hero', 'rectangle', [20, 84, 220, 150], { text: 'Picture', backgroundColor: FILLS.sky, fillStyle: 'hachure' })
  .shape('go', 'rectangle', [20, 340, 220, 52], { text: 'Start', backgroundColor: FILLS.mint })
  .shape('first', 'rectangle', [340, 20, 220, 60], { text: 'First', strokeWidth: 1 })
  .shape('second', 'rectangle', [340, 96, 220, 60], { text: 'Second', strokeWidth: 1 })
  .shape('third', 'rectangle', [340, 172, 220, 60], { text: 'Third', strokeWidth: 1 })
  .arrow('next', 'go', 'second', { strokeColor: STROKES.red })
  .drawing();

/** One finger scrolls the page past it; two fingers zoom. */
export function InText() {
  return (
    <view className="gap-3">
      <text className="text-body text-text">The list opens from the start button. Its second row is the one people come back for.</text>
      <HuapingView drawing={screens} dragMode="scroll" label="Home and list" className="h-80 rounded-container border border-line" data-testid="board-in-text" />
      <text className="text-body text-text">Both screens keep the search at the top.</text>
    </view>
  );
}
```

### A list of drawings, each a button

```tsx
import { List, useLocal } from '@lingxia/view';
import { FILLS, sketch } from '@liulidesign/huaping/schema';
import { HuapingView } from '@liulidesign/huaping/HuapingView';

const boards = ['Draft', 'Prototype', 'Trial', 'Release', 'Review'].map(title => ({
  title,
  drawing: sketch()
    .shape('plan', 'rectangle', [0, 0, 180, 90], { text: title, backgroundColor: FILLS.sky })
    .shape('note', 'stickynote', [280, -20, 150, 130], { text: 'Two people' })
    .arrow('who', 'note', 'plan')
    .drawing(),
}));

/** Only the drawings near the screen are drawn, however many there are. */
export function Previews() {
  const opened = useLocal('');
  return (
    <view className="gap-2">
      <List
        items={boards}
        getKey={({ title }) => title}
        renderItem={({ title, drawing }) => (
          <view className="gap-1 pb-3">
            <HuapingView drawing={drawing} label={title} onClick={() => opened.set(title)} className="h-36 rounded-container border border-line overflow-hidden" data-testid={`preview-${title}`} />
            <text className="text-footnote text-text">{title}</text>
          </view>
        )}
        className="h-96"
      />
      <text className="text-footnote text-muted">{opened.value ? `Would open ${opened.value}` : 'Press one to open it.'}</text>
    </view>
  );
}
```

### Nothing drawn yet

```tsx
import { emptyDrawing } from '@liulidesign/huaping/schema';
import { HuapingView } from '@liulidesign/huaping/HuapingView';

export function Empty() {
  return <HuapingView drawing={emptyDrawing()} label="New drawing" className="h-56 rounded-container border border-line" data-testid="empty-board" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `drawing` | `string \| Drawing \| null` |  | A fixed drawing, from `parseDrawing`, or a file's text; null while it loads. |
| `channel` | `HuapingChannelAction` |  | The page's `syncDrawing` action, for a drawing that changes while it is read. Defaults to the one of a `HuapingProvider` around it. |
| `drawingKey` | `string` |  | Which drawing of the app's sources to show. |
| `recoveryActions` | `Child` |  | The app's own buttons beside why the drawing cannot be shown: Open again. |
| `label` | `string` |  | What the drawing is, for a screen reader: "Checkout flow". Defaults to the source label, then the words in the drawing. |
| `fonts` | `Partial<Readonly<Record<FontRole, string>>>` |  | Font families the page declares, for lettering in the drawing: `{ hand: 'Kalam, sans-serif' }`. Without one the system's fonts are used. |
| `className` | `string` |  | Its height, and its place in the page: `h-80`, `grow`. |
| `data-testid` | `string` |  |  |
| `dragMode` | `HuapingViewDragMode` | `'pan'` | What dragging with one finger does. `scroll` leaves it, and the wheel, to the page around a drawing that sits in a text; two fingers, or dragging with a mouse, still move it. |
| `onLinkClick` | `((href: string, details: { readonly elementId: string; }) => void)` |  | Opens the link of an element that was pressed. Without it links do nothing and are not marked. |
| `nav` | `HuapingNavHandle` |  | From `useHuapingNav()`: moves the view and takes a picture from the page's own buttons, and tells the zoom. |
| `openAt` | `string` |  | An element to open at, once: where an agent's change landed (a tool result's `page`). The view then goes where the person moves it. |
| `hasZoomBar` | `boolean` | `true` | Whether the board shows its zoom controls. Give false when the page has its own, through `nav`. |
| `onClick` | `(() => void)` |  | Makes the drawing one button: it then shows all of itself and takes no other gesture. Its name is `label`. |

- `drawing` | `channel` + `drawingKey` + `recoveryActions`: props from one side only.
- `dragMode` + `onLinkClick` + `nav` + `openAt` + `hasZoomBar` | `onClick`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The box the drawing is shown in, on the drawing's own paper color; `className` gives it a height. |
| board | `<view>` | yes | The surface that takes fingers, pointer and wheel. |
| zoom | `<view>` | no | Zoom out, the current zoom, zoom in and fit; hidden by `hasZoomBar={false}` and on an empty drawing. |
| lost | `<view>` | no | Says that a live drawing is no longer updated, with a button to connect again, or that it was deleted. |

## What an app may override

- `className`: Its height, and its place in the page: `h-80`, `grow`.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-callout`, `--shadow-raised`, `--radius-container`.
- Color roles it paints with, set by the theme: `line`, `surface-overlay`, `text`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Tab: Goes through the linked elements on screen, then the zoom buttons.
- Each element on screen is an image named by its kind and its words, in reading order, up to 200 at once; a linked one is a button.
- On a dark page the drawing's colors change places, light for dark, and keep their hue. The file keeps the colors it was drawn with.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| zoom level | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |
| link mark | `text-muted` on `surface-raised` | 4.5:1 | 5.89:1 | 5.67:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Give it a height with `className`: it has none of its own, and shows nothing without one.
- Do: Use `dragMode="scroll"` for a drawing inside a page that scrolls.
- Do: Pass `label` to name the drawing. Otherwise the reader uses the source label or the words in the drawing.
- Do: Pass a `nav` from `useHuapingNav()` for buttons of the page: `nav.show(ids)` or a box, `nav.setZoom(2)`, `nav.fit()`, `nav.toImage()`. One handle drives one board. A reader reports `nav.state.readOnly` as true.
- Do: Show many drawings as buttons (`onClick`) in the rows of a `<List>`: only those near the screen are then opened and drawn.
- Do: Handle `onLinkClick` in Logic, where the address can be checked before it is opened.
- Don't: Parse a file on every render: keep what `parseDrawing` returned.

## Limits

- Lettering uses the fonts the page declares and names in `fonts`; the package carries none, so without one a drawing is lettered in the system's.
- Web pages placed in a drawing are shown as a box with their address.
- The grid of a drawing that has one is not shown.

Related: HuapingEditor, JinshuView, Lightbox.
