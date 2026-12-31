# Your own tools

Call `useHuapingNav()` once for each board and pass the handle as `nav`.
Read `nav.state` while rendering the buttons. Call the methods from their handlers.

## A page's own tool bar

`hasToolbar={false}` takes away the tools and `hasUndo={false}` the Undo and Redo buttons. The page then offers its own.
Here the person can select, draw a rectangle or draw by hand.

```tsx
// pages/paper/index.tsx
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import { STROKES } from '@liulidesign/huaping/schema';

const tools = ['select', 'rectangle', 'pen'] as const;
const names = { select: 'Select', rectangle: 'Box', pen: 'Pen' };

export function render() {
  const nav = useHuapingNav();
  const { tool, canUndo, canRedo } = nav.state;
  return (
    <page>
      <view className="flex-row flex-wrap gap-1 p-2">
        {tools.map(name => (
          <Button key={name} label={names[name]} variant={name === tool ? 'tonal' : 'ghost'} onClick={() => nav.setTool(name)} />
        ))}
        <Button label="Blue" onClick={() => nav.setStyle({ strokeColor: STROKES.blue })} />
        <Button label="Undo" disabled={!canUndo} onClick={() => nav.undo()} />
        <Button label="Redo" disabled={!canRedo} onClick={() => nav.redo()} />
      </view>
      <HuapingEditor
        nav={nav}
        tools={tools}
        defaultTool="pen"
        hasToolbar={false}
        hasUndo={false}
        hasStylePanel={false}
        label="Paper"
        className="grow"
      />
    </page>
  );
}
```

`tools` says which tools the editor offers even with its bar hidden. Select stays available.
Give `defaultTool` and `nav.setTool` a tool from that list. For `image` use `nav.pickImage()` instead.
It opens the [picker](pictures.md#pictures-on-a-board) the source supplies.

`nav.setStyle` changes the selection and what the person draws next. `nav.state.style` describes the next element.
For a color button that follows the selection, read `nav.state.selected[0]?.strokeColor`.
Use `defaultStyle` for the first stroke. Both it and `nav.setStyle` take [`textColor`](sketch.md#word-colors).
`nav.undo()` takes back the person's last step, including an accepted suggestion. An agent's direct edit stays.

`hasStylePanel={false}` hides the style panel and `hasZoomBar={false}` hides the zoom controls.
`hasExport={false}` takes the commands to export and to copy as a picture out of the menu. `nav.toImage` still works.
A manual source keeps its Save button when the tools are hidden.

## Add a button or a menu item

`toolbarActions` puts the page's buttons at the end of the top row.
`elementMenu` gets the selected elements and returns rows for the menu. It also runs with an empty list for the board itself.
It runs while the board renders, so it must not change anything. Make changes in a row's `onClick`.
The rows also appear in command search. Import `MenuEntry` from `@liulidesign/core/Menu`.
A read-only board offers none of these rows.

```tsx
// pages/layout/index.tsx
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import { plan } from '../../shared/plan';

export function render() {
  const nav = useHuapingNav();
  const { selectedIds } = nav.state;
  return (
    <page>
      <HuapingEditor
        nav={nav}
        defaultDrawing={plan}
        label="Review"
        className="grow"
        toolbarActions={
          <Button
            label={selectedIds.length ? 'Show selection' : 'Show all'}
            variant="ghost"
            size="sm"
            onClick={() => selectedIds.length ? nav.show(selectedIds) : nav.fit()}
          />
        }
        elementMenu={selected => {
          if (!selected.length) return [{ id: 'start', label: 'Show the first step', onClick: () => nav.show('draft') }];
          const ids = selected.map(element => element.id);
          return [{ id: 'down', label: 'Move down 20 points', onClick: () => nav.edit(board => board.move(ids, 0, 20)) }];
        }}
      />
    </page>
  );
}
```

`nav.edit` makes [one step](sketch.md#edits) for Undo. Use `nav.select('draft')` to select a shape,
`nav.select(['draft', 'ready'])` for several and `nav.select([])` to clear the selection.
On a read-only board `nav.select` does nothing and shows no message.
For a page that only needs to hear about a change of selection, pass `onSelectedIdsChange`.

## Show part of a drawing

These calls also work on a `HuapingView` without `onClick`.

| Call | What the person sees |
| --- | --- |
| `nav.show('ready')` | The element in the middle, at up to 100%. Missing ids are skipped. |
| `nav.show({ x: 0, y: 0, width: 400, height: 200 })` | That part of the drawing |
| `nav.setZoom(2)` | 200% about the middle. `nav.state.zoom` is 1 at 100%. |
| `nav.fit()` | The whole drawing, as it grows, until the person moves the view |

Calls run in order on the board the handler leaves on the page. You can change `drawingKey` and call
`nav.show('ready')` in one handler. The call waits for the board to load.
In that handler `nav.state` still describes the board before your calls.
For a picture of the drawing use [`nav.toImage`](pictures.md#export).
