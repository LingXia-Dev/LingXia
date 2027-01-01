# Drawing in code

Start with `sketch()` for a new drawing, or `sketch(drawing)` to go on from one. Give each element an id of its own.
A shape, its label and an arrow are three elements. To change the label, the shape's id is enough.

```ts
// shared/plan.ts
import { FILLS, STROKES, sketch } from '@liulidesign/huaping/schema';

export const plan = sketch()
  .shape('draft', 'rectangle', [0, 0, 180, 80], { text: 'Draft', customData: { task: 42 } })
  .shape('ready', 'diamond', { place: { side: 'right', of: 'draft' } }, { text: 'Ready?' })
  .shape('send', 'ellipse', { place: { side: 'right', of: 'ready' } }, { text: 'Send', backgroundColor: FILLS.mint })
  .shape('revise', 'stickynote', { place: { side: 'bottom', of: 'ready', gap: 100 }, height: 120 }, { text: 'Ask for a second reading' })
  .arrow('check', 'draft', 'ready')
  .arrow('yes', 'ready', 'send', { text: 'Yes', strokeColor: STROKES.green })
  .arrow('no', { id: 'ready', side: 'bottom' }, 'revise', { text: 'No' })
  .drawing();
```

Give `plan` to `HuapingView` as `drawing` or to `HuapingEditor` as `defaultDrawing`.
`serializeDrawing(plan)` gives the text of a file in the open scene format.
For a file you read, check `parseDrawing(text).drawing` before using it. A file that is no drawing gives null.

## Where things go

A box is `[x, y, width, height]` in points, from its top left. Move right by increasing `x` and down by increasing `y`.
With `place`, draw what `of` names first. Put `width` and `height` beside `place`, and `gap` inside it.

| `side` | Room left by default |
| --- | --- |
| `right`, `left` | 140 points for an arrow and its words |
| `top`, `bottom` | 80 points |
| `inside` | 24 points from the edge |

`place` looks for a free spot. If nothing fits inside, it centers the new element there even if it overlaps.
Moving a shape later leaves its neighbors where they are. An arrow attached by name follows it.
Give either end as an id, as `{ id, side }` with `top`, `right`, `bottom` or `left`, or as a free point `[x, y]`.

```ts
// shared/poster.ts
import { sketch } from '@liulidesign/huaping/schema';
import { plan } from './plan';

export const poster = sketch(plan)
  .frame('process', 'Review', { around: ['draft', 'ready', 'send', 'revise', 'check', 'yes', 'no'] })
  .text('title', 'Before you send', { place: { side: 'top', of: 'process' } }, { fontSize: 32, width: 300 })
  .line('margin', [[-80, 0], [-80, 300]], { strokeStyle: 'dashed' })
  .pen('tick', [[-65, 20], [-55, 32], [-36, 5]])
  .drawing();
```

Moving a frame moves what it holds. A line joins points without attaching to anything.
For `image`, see [pictures](pictures.md#pictures-from-code).

## Options

Give these options when adding an element. Every kind also takes `link` and `customData`.
Shapes and arrows take `text` for a label. Set `textAlign` and `verticalAlign` to position its words.
For standalone text, `{ width: 180 }` wraps the words at 180 points. The lines determine the height.

<!-- options:start -->
| Option | Works on |
| --- | --- |
| `strokeColor` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `text`, `arrow`, `line`, `pen` |
| `strokeWidth` | `rectangle`, `diamond`, `ellipse`, `arrow`, `line`, `pen` |
| `strokeStyle` | `rectangle`, `diamond`, `ellipse`, `arrow`, `line` |
| `roughness` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `arrow`, `line` |
| `opacity` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `frame`, `text`, `arrow`, `line`, `pen`, `image` |
| `backgroundColor` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `line`, `pen` |
| `fillStyle` | `rectangle`, `diamond`, `ellipse`, `line`, `pen` |
| `rounded` | `rectangle`, `diamond`, `line` |
| `fontFamily` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `text`, `arrow` |
| `fontSize` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `text`, `arrow` |
| `textColor` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `text`, `arrow` |
| `textAlign` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `text`, `arrow` |
| `verticalAlign` | `rectangle`, `diamond`, `ellipse`, `stickynote`, `arrow` |
| `width` | `text` |
| `startArrowhead` | `arrow` |
| `endArrowhead` | `arrow` |
| `elbowed` | `arrow` |
<!-- options:end -->

## Word colors

Labels on shapes and arrows follow `strokeColor` and turn light on a dark solid fill.
Give `textColor` when drawing or in `style` for a color of your own.
Words that have exactly the color they would have by themselves follow the outline, even if you chose that color.
Use `plan.style('ready', { textColor: null })` to make a label follow the outline again.
For standalone text either field sets the color. If you give both, `textColor` wins. Standalone text refuses null.

## Edits

In Logic use `source.edit` on the open draft. The calls go in together as one step.
Pass `{ by: 'person' }` for a button the person pressed so their Undo takes it back.
Without it the step is the app's own. For an agent use [its handle](agents.md).

```ts
// logic/review.ts
import { FILLS } from '@liulidesign/huaping/schema';
import type { EditResult, HuapingSource } from '@liulidesign/huaping/source';

export function approve(source: HuapingSource): EditResult {
  return source.edit(plan => {
    plan.setText('ready', 'Approved').style('ready', { backgroundColor: FILLS.mint });
    plan.remove(['no', 'revise']).move('send', 60, 0);
  }, { by: 'person' });
}
```

Use the sketch the callback gets. Get anything you have to `await` before calling `edit`.
Where the change depends on an earlier look at the drawing, give that state's `revision` as `base`.
On `refused` with `changed-since`, read it again before deciding what to change.

On a page, give the editor a [nav](tools.md) and call `nav.edit` from a handler. It acts for the person.

```tsx
// pages/review/index.tsx
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import { plan } from '../../shared/plan';

export function render() {
  const nav = useHuapingNav();
  return (
    <page>
      <Button label="Ask again" onClick={() => nav.edit(board => board.setText('revise', 'Check the figures'))} />
      <HuapingEditor nav={nav} defaultDrawing={plan} label="Review" className="grow" />
    </page>
  );
}
```

### Arrange and insert

Chain [the sketch methods](schema.md#sketch-1) in the order you want them applied. For `ids`, give one id or an iterable of ids.
Use `align` and `distribute` to line things up, `flip` to mirror them and `order` to move them between layers.
`group` and `ungroup` work on the outer group. `lock` and `unlock` include the labels.
`resize` takes the fields of the box you want to change. `turn` takes clockwise radians and an optional pivot point.

```ts
// shared/copies.ts
import { sketch, type Drawing } from '@liulidesign/huaping/schema';
import { plan } from './plan';

export function copies(board: Drawing) {
  const ids = ['draft', 'ready', 'send'];
  const row = sketch(plan).align(ids, 'middle').distribute(ids, 'x').group(ids).drawing();
  return sketch(board)
    .insert(row, { prefix: 'a-' })
    .insert(row, { at: [0, 600], prefix: 'b-' })
    .setText('b-draft', 'Second draft')
    .arrow('again', 'a-send', 'b-draft')
    .drawing();
}
```

`insert(from, { at, prefix })` copies live elements on top with their connections and pictures.
Give `at` for a new top left corner. Without it the copy stays in place.
Without `prefix` each copy gets fresh ids. With `prefix: 'b-'`, `draft` becomes `b-draft` on both the page and in Logic.
If an id is taken, the error names it.

## The app's own data

Keep JSON values on an element in `customData`. They go into the file, including copies you share.
`setCustomData` replaces the whole field. Spread the old values to keep the others or pass null to clear it.
`background` sets the paper color for the whole board.

```ts
// logic/assign.ts
import { FILLS } from '@liulidesign/huaping/schema';
import type { EditResult, HuapingSource } from '@liulidesign/huaping/source';

export function assign(source: HuapingSource, id: string, owner: string): EditResult {
  const { drawing } = source.getState();
  const element = drawing.elements.find(each => !each.isDeleted && each.id === id);
  const customData = { ...element?.customData, owner };
  return source.edit(plan => plan.setCustomData(id, customData).background(FILLS.cream), { by: 'person' });
}
```

`sketch(drawing).move('draft', 0, 40).ops()` gives the changes alone.
Pass them to `source.apply(ops)` or, for a drawing you hold, to `applyOps(drawing, ops)`.
The latter gives the resulting `drawing` and any `problems`.

## When something goes wrong

An id used twice, a missing arrow end or a style a shape cannot show throws a `SketchError` in a sketch.
The calls before the mistake may already have changed that sketch. Start again from the original drawing.

```ts
// shared/rename.ts
import { type Drawing, SketchError, sketch } from '@liulidesign/huaping/schema';

export function rename(drawing: Drawing, id: string, words: string): Drawing {
  try {
    return sketch(drawing).setText(id, words).drawing();
  } catch (error) {
    if (!(error instanceof SketchError)) throw error;
    console.warn(error.code, error.elementId, error.message);
    return drawing;
  }
}
```

`source.edit` turns a `SketchError` into a [refusal](source.md#editresult). Nothing of the step goes in.
Read `reason` and `problems`. An edit that leaves everything as it was is `unchanged`.
`nav.edit` returns nothing and the editor reports the problem. An async callback is a programming error
and raises a `TypeError` in `source.edit`.
