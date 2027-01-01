<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# HuapingEditor

A hand-drawn whiteboard, edited: shapes, arrows, notes, pen, text and pictures, with an agent's suggestions to review. Status: preview.

```ts
import { HuapingProvider, useHuapingNav, HuapingEditor } from '@liulidesign/huaping/HuapingEditor';
```

HuapingEditor draws and changes a drawing by finger, pen or mouse. Arrows stay attached to the shapes they join, words wrap inside shapes, and pen strokes follow pressure. On a live drawing (`channel` and `drawingKey`) Logic holds the draft: it saves, undoes, settles conflicts and lets agents suggest changes, which show over the drawing until they are accepted. `defaultDrawing` edits one the page holds.

## Examples

### A sketch to change

```tsx
import { useLocal } from '@lingxia/view';
import { FILLS, STROKES, sketch } from '@liulidesign/huaping/schema';
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';

const plan = sketch()
  .shape('idea', 'ellipse', [0, 40, 150, 90], { text: 'Idea', backgroundColor: FILLS.cream })
  .shape('try', 'rectangle', [260, 40, 170, 90], { text: 'Try it', backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
  .shape('works', 'diamond', [540, 15, 180, 140], { text: 'Works?', backgroundColor: FILLS.mint, strokeColor: STROKES.green })
  .shape('note', 'stickynote', [270, 240, 170, 150], { text: 'Ask two people who have not seen it' })
  .arrow('a1', 'idea', 'try')
  .arrow('a2', 'try', 'works')
  .arrow('a3', 'note', 'try', { strokeStyle: 'dashed', strokeColor: STROKES.red })
  .drawing();

/** On a drawing the page holds; an app that saves keeps it in Logic and passes `channel` and `drawingKey`. */
export function Whiteboard() {
  const count = useLocal(plan.elements.length);
  return (
    <view className="gap-2">
      <HuapingEditor
        defaultDrawing={plan}
        onChange={({ elements }) => count.set(elements.filter(({ isDeleted }) => !isDeleted).length)}
        label="Plan"
        className="h-[36rem] rounded-container border border-line"
        data-testid="board"
      />
      <text className="text-footnote text-muted">{`${count.value} elements`}</text>
    </view>
  );
}
```

### An empty board

```tsx
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';

export function Blank() {
  return <HuapingEditor label="New drawing" className="h-[36rem] rounded-container border border-line" data-testid="blank-board" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `channel` | `HuapingChannelAction` |  | The page's `syncDrawing` action, which `HuapingSources.serve` answers in Logic: saving, agents and pictures go through it. Defaults to the one of a `HuapingProvider` around it. |
| `drawingKey` | `string` |  | Which drawing of the app's sources to edit. |
| `recoveryActions` | `Child` |  | The app's own buttons beside why the drawing cannot be shown, or that its stored file is gone: Open again. |
| `appAsks` | `readonly ("conflict" \| "unread-draft" \| "restored-draft" \| "suggestion")[]` |  | Questions your app asks in its own dialog. The editor does not ask these. Its save mark still shows that something waits. |
| `defaultDrawing` | `string \| Drawing \| null` |  | A drawing the page holds, with no source behind it: one from `parseDrawing`, or a file's text; null while it loads. The editor keeps it from then on. An empty board by default. |
| `onChange` | `((drawing: Drawing) => void)` |  | Runs with the drawing after each change. A page action takes 64 KB, which is about 100 elements: give it `onOps` instead. |
| `onOps` | `((ops: readonly DrawingOp[]) => void)` |  | Runs with what changed, for a page action that keeps the drawing: `drawing = applyOps(drawing, ops, { lenient: true }).drawing`. A large change comes in several calls, each after the one before was answered; one that failed comes again. |
| `label` | `string` |  | What the drawing is, for a screen reader: "Checkout flow". Defaults to the source label. |
| `fonts` | `Partial<Readonly<Record<FontRole, string>>>` |  | Font families the page declares, for lettering in the drawing: `{ hand: 'Kalam, sans-serif' }`. Without one the system's fonts are used. |
| `readOnly` | `boolean` | `false` | Shows the drawing without letting it be changed; the laser is beside the zoom then. A source loaded with `readOnly` does the same. |
| `tools` | `readonly HuapingEditorTool[]` |  | The tools offered, in this order, which is also that of their digit keys; Select stays, as everything goes back to it. All by default. |
| `defaultTool` | `"arrow" \| "diamond" \| "ellipse" \| "eraser" \| "frame" \| "hand" \| "laser" \| "line" \| "pen" \| "rectangle" \| "select" \| "stickynote" \| "text"` | `'select'` | The tool in hand at first, one of `tools`. |
| `defaultStyle` | `Partial<Style>` |  | How things are drawn until the person chooses otherwise: `{ strokeColor: '#1971c2', roughness: 0 }`. |
| `defaultGrid` | `boolean` |  | Whether the grid shows, and holds what is drawn, until the person chooses otherwise. By default as the file says. |
| `hasToolbar` | `boolean` | `true` | Whether the board shows its tools. Give false when the page has its own, through `nav`. |
| `hasUndo` | `boolean` | `true` | Whether the board shows its Undo and Redo buttons. Give false when the page has its own, through `nav`. |
| `hasExport` | `boolean` | `true` | Whether the board shows its export and picture copy commands. Give false when the page has its own, through `nav`. |
| `hasStylePanel` | `boolean` | `true` | Whether the board shows its style panel. Give false when the page has its own, through `nav`. |
| `toolbarActions` | `Child` |  | The app's own buttons at the end of the top: Share, Export. Small ghost `IconButton`s sit best. |
| `openAt` | `string` |  | An element to open at, once: where an agent's change landed (a tool result's `page`). The view then goes where the person moves it. |
| `elementMenu` | `((selected: readonly DrawingElement[]) => readonly MenuEntry[])` |  | Returns rows for the menu and command search, with `MenuEntry` from `@liulidesign/core/Menu`. The board passes an empty selection for its own menu and offers no rows on a read-only board. |
| `hasZoomBar` | `boolean` | `true` | Whether the board shows its zoom controls. Give false when the page has its own, through `nav`. |
| `nav` | `HuapingNavHandle` |  | From `useHuapingNav()`: moves the view, picks tools and undoes from the page's own buttons, and tells where the board stands. |
| `onSelectedIdsChange` | `((ids: readonly string[]) => void)` |  | Runs when the person selects something else, with the ids; a label counts as its shape. |
| `onLinkClick` | `((href: string, details: { readonly elementId: string; }) => void)` |  | Opens an element's link: from its menu, or with a press where the board is only read. Without it links can be set but not followed here. |
| `confirmLeave` | `boolean` | `true` | Asks before Back or Home leaves changes that nothing has saved: a source without `save`, or a `defaultDrawing` without `onChange` or `onOps`, always has some. |
| `className` | `string` |  | Its height, and its place in the page: `grow`. |
| `data-testid` | `string` |  |  |

- `channel` + `drawingKey` + `recoveryActions` + `appAsks` | `defaultDrawing` + `onChange` + `onOps`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The box of the board, on the drawing's own paper color; `className` gives it a height. |
| surface | `<view>` | yes | Takes fingers, pen, pointer and wheel; the cursor says what a press does. With the text tool a press types where it lands, and a drag sets how wide the lines get. An arrow comes off its shapes only when it is dragged away without them, a right-angled one only by its ends. A pen stroke held still at its end becomes the rectangle, ellipse, diamond, polygon, line or arrow it was meant to be; undo gives the stroke back. The laser points at things: its trail fades within a second and changes nothing, and with it in hand the arrow keys move the paper and no key but undo and redo changes the drawing. Two fingers that tap undo. |
| tools | `<view>` | no | The toolbar: every tool in a row, at the top of a board from 1,120 px and at the bottom from 728, for fingers from 600 with the laser, the picture and My shapes behind More, and below 680 the frame and the hand too; on a phone a short row within a thumb's reach, with the shapes, the lines and the rest behind a button each. For fingers the board's menu, `keep the tool` and `draw with a finger` are behind More at its end. My shapes has the drawings the person kept to use again, and opens and saves `.excalidrawlib` files; it needs a source, and with `storage` the shapes are there on the next board too. Absent when the drawing may only be read, and with `hasToolbar={false}`. |
| history | `<view>` | yes | Undo, redo, Save, and where saving stands: in words, or as an icon on a narrow board. `hasUndo={false}` leaves undo and redo to the page. |
| selection | `<view>` | no | What is done most with the selection, beside it, or at the bottom of a phone: text, duplicate, delete; connect two shapes, order, group, link and lock behind More. On a tablet and a desktop also a brush, which gives the look of the selection to all that is pressed next. On a touch screen also Pick several: while it is on, a tap adds to the selection or takes from it, a drag draws a box over more, or goes around them, and a tap on a point of the one line selected picks that point. |
| menu | `<view>` | no | All that can be done with what is under the pointer, on a secondary click, a long press or the Menu key: also copy, paste and select all, copying as a picture, Export, which shows the picture and saves it as PNG, SVG or a drawing file, the grid, and a search for any command by its name. |
| back | `<view>` | no | A button that brings the drawing back, while nothing of it is in sight. |
| style | `<view>` | no | Colors, lines, fills and lettering of the selection or of what is drawn next, and lining up several: a panel from 1,120 px, buttons down the side on a smaller one, one button beside the tools on a phone. A row says when the selection does not agree. More has fields for the width and the height of the selection, and for the angle of one shape. With `storage` on the source, the last style takes precedence over `defaultStyle` on the next board. Absent with `hasStylePanel={false}`, for a page that styles through `nav`. |
| zoom | `<view>` | no | Zoom out, the current zoom, which goes to 100%, zoom in and fit; on a narrow board only the zoom and fit, as two fingers do the rest. On a board that only shows also the laser, unless `tools` or `hasToolbar={false}` leaves it out. Absent with `hasZoomBar={false}`. |
| notice | `<view>` | no | What waits for an answer, one at a time: a lost connection, a refused change, a save conflict, a failed save, an agent's suggestion or its last change. |
| hintLine | `<view>` | no | One line about the tool in hand, where there is a mouse. |
| textField | `<textarea>` | no | The field words are typed in, where they stand and as they look. |

## What an app may override

- `className`: Its height, and its place in the page: `grow`.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--text-caption`, `--text-footnote`, `--text-callout`, `--shadow-raised`, `--radius-control`, `--radius-container`, `--radius-checkbox`.
- Color roles it paints with, set by the theme: `accent`, `danger`, `focus`, `line`, `line-strong`, `surface-overlay`, `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: selected (from the element being in the selection).
- 1 to 9, 0, or the letter in the shortcut list: Picks a tool; the digits follow the toolbar.
- Mod+Z, Mod+Shift+Z: Undoes and redoes.
- Mod+X, Mod+C, Mod+V, Mod+A: Cuts, copies, pastes a drawing, words or pictures at the pointer, and selects all. Rows from a spreadsheet become a table, the text of a Mermaid flowchart or sequence diagram its shapes and arrows, unless something in it cannot be drawn, and an address a link; one undo leaves the plain words.
- Mod+Shift+C, Mod+Shift+V: Copies the style of the selection, and gives it to another.
- Mod+Shift+P: Copies the selection, or the board, as a picture.
- Shift+H, Shift+V: Flips the selection sideways or upside down.
- Delete or Backspace: Deletes the selection, or the picked points of a line while two others remain.
- Arrow keys: Move the selection or move the paper when nothing is selected.
- Shift+Up, Shift+Down: Move the selection or paper farther.
- [, ]: Send the selection backward or bring it forward one step.
- Shift+[, Shift+]: Send the selection to the back or bring it to the front.
- Escape: Finishes a line, cancels a crop or drag, lets go of picked points, puts away the tool, leaves a group or clears the selection.
- Enter: Places a rectangle, diamond, ellipse, note, frame or text in the middle of the view with that tool and opens it for typing.
- Enter: Edits the selected text or label, starts or ends a picture crop, or finishes a line or arrow made by clicks.
- Tab, Shift+Tab: With a shape selected or its words open, follow its arrow forward or back. At the end Tab adds a shape. With nothing selected, Tab reaches the list of elements. Use the arrows to move and Enter to select.
- Shift+Enter: With a shape selected, add a connected shape below it.
- Q: Keeps the tool in hand after each thing drawn, or no longer.
- I, Shift+I: Takes the line color, or the fill, from what is pressed next.
- S, G: Open stroke or fill colors when the panel or side rail offers them.
- Space: Takes the hand to move the board; again, gives the tool back.
- Mod+K: Edits the link of the selection.
- Mod with the pointer: A press picks one of a group; a drag from what is not selected draws a box; any other drag goes without lining up or attaching.
- Shift, Alt with the pointer: A box dragged to the right selects what is wholly in it, to the left what it touches. Shift adds to the selection, picks several points of a selected line to drag together, and keeps a drag straight or its sides equal; Alt drags a copy, and from an empty place goes around what to select, as a pen does by itself.
- Mod+D: Duplicates the selection.
- Mod+Enter: Opens the words of the selected shape.
- Mod+Shift+L: Locks or unlocks the selection.
- Mod+0, Mod+1, Mod+2: Shows the drawing at 100%, all of it, or the selection.
- Mod+Shift+., Mod+Shift+,: Makes the words of the selection a step larger or smaller.
- Mod+Shift+Up, Mod+Shift+Down: Lines the selection up at the top or the bottom.
- Mod+F: Finds words on the board.
- Mod+/: Finds a command by its name and runs it.
- ?: Lists the shortcuts.
- #: Shows the grid, or no longer.
- Mod+G, Mod+Shift+G: Groups the selection, or takes a group apart.
- Mod+S: Saves, where the app can.
- + or =, -: Zoom in or out.
- Enter or Down, Shift+Enter or Up: Go to the next or previous match in Find. Escape closes Find.
- Left, Right, Enter: While reviewing individual changes, move between changes and toggle whether to keep one.
- Escape or Mod+Enter: Ends typing and keeps the words.
- With a placement tool selected, a screen reader button adds one item in the middle. Select two shapes and choose Connect from More to draw an arrow in selection order.
- The elements on screen are a list to choose from, each named by its kind and its words, up to 200 at once. Choosing one opens the same bar as pressing it.
- Notices are status regions; those about a lost connection, a conflict, a failed save or a refused change are alerts.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| selection count and saving | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |
| saving failed | `danger` on `surface-overlay` | 4.5:1 | 5.21:1 | 5.43:1 |
| notice | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| chosen color | `accent` on `surface-overlay` | 3:1 | 5.62:1 | 4.51:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Give it a height, or `grow` in a page of its own: it has none, and shows nothing without one.
- Do: Hold the drawing in Logic with `createHuapingSources` when it is saved or an agent works on it.
- Do: Pass `label` to name the board for a screen reader and saved pictures. Otherwise the editor uses the source label.
- Do: Pass a `nav` from `useHuapingNav()` for tools of the page's own; `nav.state` says whether the drawing is read-only, what is selected and what can be undone. One handle drives one board.
- Do: Declare a handwriting font in the page, such as `@liulidesign/huaping-font`, and name it in `fonts`; the hand-drawn look owes much to its lettering.
- Don't: Put it inside a `<scroll>`: one finger draws, so the page could not be scrolled past it. Show a HuapingView there and open the editor in a page of its own.
- Don't: Pass a new `defaultDrawing` to change what is shown: the editor keeps the first. Use a `channel`, or a new `key`.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Shift+Left and Shift+Right to move farther sideways | View has no key names for these combinations. | They do nothing. Hold Left or Right to keep moving. |
| Space, the middle button or the right button to pan | key releases, and the button of a pointer event | The wheel, two fingers and the hand tool (H) move the paper. |
| Resize and move cursors on the handles | cursor values for diagonal resizing and moving | A handle shows the pointer cursor. |
| A copy of any size for other apps | copy and cut events that ask for the text when it is wanted | Up to 2 MB other apps get the elements. Of more, as with a photo, they get a line such as "120 selected [huaping:…]", while the board still pastes all of it. |

## Limits

- One person draws at a time. A change made elsewhere, by an agent or another page, appears as it lands. While Logic does not answer, what is drawn stays on the page and is sent once it does; the board tries to connect again by itself.
- Letters, Delete, the arrows and the system's own Copy, Cut, Paste, Select all and Undo reach the board from the start, until another field of the page takes the keyboard; a press on the board brings them back. On a touch screen with a keyboard they start with the first digit or shortcut pressed. While an input method composes, it keeps the letters: use the digits. A board that only shows takes no letters: its laser is a button beside the zoom, or `nav.setTool('laser')`.
- A save that failed is tried again by itself with `saveMode: 'auto'`: after 2 seconds, then after twice as long each time, up to a minute. The board says so until one gets through.
- `nav.toImage` makes a PNG of up to 8,192 pixels a side; a drawing too full for one picture goes out as SVG with `drawingToSvg` from `/schema`.
- A drawing holds about 10,000 elements or 8 MB of them, and 10 MB of pictures. A larger file opens and says so: it can be changed and made smaller, and nothing that would make it larger still is taken. A pen stroke keeps 2,000 points: a longer one goes on without those that show least.
- A drawing the page holds has no picture tool: pictures come through a source.
- Leaving asks first when nothing saves the drawing: a source without `save`, or `defaultDrawing` without `onChange` or `onOps`. `confirmLeave={false}` is for a board whose drawing does not matter.
- `onChange` gives the whole drawing, which a page action takes up to 64 KB: about 100 elements. For an action pass `onOps`, which gives what changed, in calls small enough, or save through a source. When either throws or its promise is rejected, the board says that the drawing was not saved and offers to try again.
- The grid shows as `defaultGrid` says, else as the file has it, until the person turns it on or off. This leaves the file alone. Only a source with `storage` carries the choice to the next board. While it shows, things go to its lines and not to each other.

Related: HuapingView, JinshuEditor.
