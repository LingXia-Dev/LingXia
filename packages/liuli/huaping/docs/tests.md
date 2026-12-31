# Tests

## A page with a board

Give the editor a `data-testid`. Its parts take that name with a suffix.
Here the page counts rectangles after each change. A label is an element too, so counting every element
would give a different answer on a shape with words.

```tsx
// pages/pad-test/index.tsx
import { useLocal } from '@lingxia/view';
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';

export function render() {
  const boxes = useLocal(0);
  return (
    <page>
      <text data-testid="boxes">{String(boxes.value)}</text>
      <HuapingEditor
        data-testid="board"
        label="Pad"
        className="grow"
        onChange={({ elements }) => boxes.set(elements.filter(e => !e.isDeleted && e.type === 'rectangle').length)}
      />
    </page>
  );
}
```

Register the page as `pad-test`. With the app running, run `lxdev test tests/pages/pad.test.ts`.
Wait for the surface before choosing a tool. On a narrow board the rectangle is in the shapes menu.

```ts
// tests/pages/pad.test.ts
import { expect, test } from '@lingxia/test';

test('one drag draws one box and one undo removes it', { start: { page: 'pad-test' } }, async t => {
  const { view } = t.app;
  const surface = view.testId('board-surface');
  await expect(surface).toBeVisible();
  await view.settled();
  const shapes = view.testId('board-tool-shapes');
  if (await shapes.count()) await shapes.click();
  await view.testId('board-tool-rectangle').click();
  const { width, height } = await surface.boundingBox();
  await view.scrub(surface, { from: [width * 0.3, height * 0.4], to: [width * 0.7, height * 0.6] });
  await expect(view.testId('boxes')).toHaveText('1');
  await view.testId('board-undo').click();
  await expect(view.testId('boxes')).toHaveText('0');
});
```

`scrub` takes points relative to the surface. After a pan or zoom they differ from points in the drawing.
For a saved drawing, wait for the store with `expect.poll`. Read the file with `parseDrawing` and check the
elements and their words. A button press alone says nothing about whether a save went through.

## Test id suffixes

With `data-testid="board"`, use `board-suggestion-accept` for Accept. The suffixes below omit `board-`.
A part is present only when the board offers it. For controls without an id, use the role and accessible name
inside the relevant part. Give the app's own buttons in `recoveryActions` and `toolbarActions` their own ids.

| Part | Suffixes |
| --- | --- |
| Drawing | `surface`, `keys`, `text`, `done`, and the element id, as in `board-login` |
| Tools | `tool`, `tool-select`, `tool-hand`, `tool-rectangle`, `tool-diamond`, `tool-ellipse`, `tool-arrow`, `tool-line`, `tool-pen`, `tool-text`, `tool-stickynote`, `tool-eraser`, `tool-frame`, `tool-laser`, `tool-image`, `tool-my-shapes`, `tool-keep`, `tool-finger` |
| Phone menus | `tool-shapes`, `tool-lines`, `tool-more`, `style` |
| History, zoom and help | `undo`, `redo`, `save`, `zoom`, `zoom-level`, `help`, `shortcuts` |
| Selection | `selection`, `selection-several`, `selection-brush`, `selection-unlock`, `selection-text`, `selection-crop`, `selection-duplicate`, `selection-delete`, `selection-more` |
| Link | `link`, `link-field`, `link-done`, `link-remove` |
| Find | `find`, `find-words`, `find-previous`, `find-next`, `find-close` |
| Suggestion | `suggestion`, `suggestion-accept`, `suggestion-reject`, `suggestion-previous`, `suggestion-next`, `suggestion-more`, `before`, `show`, `review-each`, `rejected`, `reopen` |
| One change at a time | `review`, `review-previous`, `review-next`, `review-keep`, `review-finish` |
| Direct edit | `agent`, `agent-undo`, `agent-dismiss`, `show` |
| Conflict | `conflict`, `conflict-show`, `conflict-mine`, `conflict-theirs`, `conflict-copy` |
| Draft | `draft`, `draft-retry`, `draft-discard`, `restored`, `restored-keep`, `restored-discard` |
| File and connection | `gone`, `lost`, `file-missing`, `look-again`, `not-kept`, `save-failed`, `save-again`, `save-copy`, `copied` |
| Other notices | `problem`, `without-words`, `words-left`, `words-left-copy`, `pictures-missing`, `not-whole`, `too-large`, `unreadable`, `repaired` |
| Leave | `leave`, `leave-stay`, `leave-go`, `leave-save` |

`show` brings the change into sight and appears only when part of it is out of sight.
For elements, use ids of 1 to 100 printable ASCII characters without spaces. Other ids get a generated key.
A reader also has element ids, `zoom`, `zoom-level`, `zoom-laser` and `lost`.

For a context menu row, prefix its name with `menu-`. For the same row under More on the selection bar,
use `selection-` instead. The app supplies ids for its own `elementMenu` entries.

| Menu rows | Names |
| --- | --- |
| Edit | `editText`, `wordsOut`, `shapeAround`, `crop`, `openLink`, `cut`, `copy`, `paste`, `duplicate`, `copyWords`, `copyPicture`, `copySvg` without a source, `savePicture`, `keepShape`, `brush`, `copyStyle`, `pasteStyle`, `remove` |
| Arrange | `align-left`, `align-center`, `align-right`, `align-top`, `align-middle`, `align-bottom`, `distribute-x`, `distribute-y`, `front`, `forward`, `backward`, `back`, `flip-x`, `flip-y` |
| Selection | `group`, `ungroup`, `frame`, `link`, `lock`, `unlock`, `selectAll`, `selectInside`, `selectAlike`, `unlockAll` |
| Board | `find`, `fit`, `commands`, `openShelf`, `grid`, `paper-white`, `paper-gray`, `paper-blue`, `paper-cream`, `paper-rose` |

The style panel has `style-panel`. Prefix its controls with `style-panel-`, as in `board-style-panel-stroke-red`.
Use the same alignment and distribution names as in the menu.

`savePicture` opens a window named `export`, with `export-type`, `export-scale`, `export-paper`, `export-dark`,
`export-preview`, `export-copy` and `export-save`. The way back to the drawing is `back`.

`commands` opens a window of that name with `commands-search`; a row in it has the name of its menu row, as in
`board-commands-duplicate`, or of its tool, as in `board-commands-tool-pen`.

My shapes is `my-shapes`, with `my-shapes-keep`, `my-shapes-open`, `my-shapes-save`, `my-shapes-tidy`,
`my-shapes-restore`, and `my-shapes-shape-1` and up.

| Style controls | Names |
| --- | --- |
| Rail and groups | `rail`, `arrange`, `shape`, `color`, `fill`, `line`, `arrow`, `text`, `more`, `opacity`, `width`, `height`, `angle` |
| Arrowheads | `startHead`, `endHead`. Append `-none`, `-arrow`, `-triangle`, `-circle` or `-bar` for a choice. |
| Stroke | `stroke-` followed by `ink`, `red`, `green`, `blue`, `yellow`, `violet`, `teal` or `rust` |
| Fill | `fill-` followed by `none`, `pink`, `mint`, `sky`, `cream`, `lilac`, `aqua` or `peach` |
| Either palette | After `stroke-` or `fill-`, use `other`, `more`, `code`, `used-1` and up, or a hue and shade such as `gray-1`. Hues are `gray`, `red`, `orange`, `yellow`, `green`, `teal`, `blue` and `violet`. Shades run from 1 to 5. |

## A source in Logic

The schema and a source with a store in memory run without a device. Use a Node test runner that loads
TypeScript in dependencies. Huaping ships TypeScript and Node's built-in type stripping skips `node_modules`.

```ts
// tests/review.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sketch, textOf } from '@liulidesign/huaping/schema';
import { createHuapingSources } from '@liulidesign/huaping/source';

test('an answer changes the draft, a save changes the store, and undo brings the question back', async () => {
  let stored = { drawing: sketch().shape('step', 'rectangle', [0, 0, 180, 80], { text: 'Try' }).drawing(), version: '1' };
  const drawings = createHuapingSources(() => ({
    load: async () => stored,
    async save({ drawing, baseVersion }) {
      if (baseVersion !== stored.version) return { status: 'conflict' };
      stored = { drawing, version: String(Number(stored.version) + 1) };
      return { status: 'saved', version: stored.version };
    },
  }));
  const source = await drawings.open('plan');
  assert.ok(source);
  const words = () => textOf(source.getState().drawing, 'step');
  const agent = source.agent({ id: 'ada', label: 'Ada' });
  agent.read();
  const result = agent.edit(plan => plan.setText('step', 'Try twice'));
  assert.ok(result.status === 'suggested');
  assert.equal(words(), 'Try');

  const answer = agent.waitForReview(result.suggestionId);
  assert.equal(source.answerSuggestion(result.suggestionId, 'accept').status, 'applied');
  assert.equal((await answer).outcome, 'accepted');
  assert.equal(words(), 'Try twice');
  assert.equal(textOf(stored.drawing, 'step'), 'Try');
  assert.equal((await source.save()).status, 'saved');
  assert.equal(textOf(stored.drawing, 'step'), 'Try twice');

  assert.equal(source.undo().status, 'applied');
  assert.equal(words(), 'Try');
  assert.deepEqual(source.getState().waiting.map(item => item.id), [result.suggestionId]);
});
```

Test your own store with two versions. Save over the older one and check for `conflict` and an untouched file.
Let a save lose its answer and check for `failed`. Let a load fail and check that it throws.
Returning null tells the source the drawing is gone.
