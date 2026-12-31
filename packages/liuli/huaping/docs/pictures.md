# Pictures and export

## Pictures on a board

On an editable board with a source, the person can drop or paste picture files without a picker.
The editor takes up to 20 files at a time. For a picture button, give the source `pickImage`.
Return null if the person cancels.

```ts
// logic/albums.ts
import { lx } from '@lingxia/logic';
import { createHuapingSources, deviceSourceOptions } from '@liulidesign/huaping/source';

export const albums = createHuapingSources(key => ({
  ...deviceSourceOptions(lx.storage, `album/${key}`),
  async pickImage() {
    const picked = await lx.pick.media({ kinds: ['image'], limit: 1 });
    return picked.status === 'ok' ? { file: picked.files[0] } : null;
  },
}));
```

The source reads the files one at a time. Two elements can use the same picture.
If a file cannot be read or its data URL would exceed the drawing's picture allowance, the board reports a problem
and tries the other files. The allowance is 10 MB for the data URLs of the pictures in use.

While the source reads pictures, `state.unsaved` is `'in-memory'`. A save waits up to ten seconds for them.
If it goes ahead without them, the editor says so. Pictures added later need another save.

## Pictures from code

`readImage` gives `plan.image` the bytes and size it needs. It rejects if it cannot read the picture.
Get the picture before calling `edit`.

```ts
// logic/photo.ts
import { lx } from '@lingxia/logic';
import { readImage } from '@liulidesign/huaping/source';
import { albums } from './albums';

export async function addPhoto(key: string): Promise<string> {
  const picked = await lx.pick.media({ kinds: ['image'], limit: 1 });
  if (picked.status !== 'ok') return 'Nothing was picked.';
  const source = await albums.open(key);
  if (!source) return 'There is no such album.';
  const picture = await readImage(picked.files[0]);
  const result = source.edit(plan => plan.image(`photo-${Date.now()}`, picture, [0, 0, picture.width / 2, picture.height / 2]), { by: 'person' });
  return result.status === 'refused' ? result.problems[0]?.message ?? result.reason : 'Added.';
}
```

`readImage` takes PNG, JPEG, WebP and GIF as they are and has the system write other photos, such as HEIC, as JPEG.
It also makes a picture smaller that is over 1,500,000 bytes, 4,096 pixels on a side or 12 megapixels: to 1,920 pixels
on a side, or 4,096 when it is more than twice as long as wide. It rejects an SVG, which the board cannot show.
A picture from a file that the board cannot show has a dashed box in its place and stays in the file.

For a picture of your own, give `{ id, mimeType, dataUrl, width, height }`. `readImage` uses a hash of the
stored bytes as `id`. Reuse that id only for the same picture. Give each element that shows it an id of its own.

## Export

```ts
// logic/share.ts
import { lx } from '@lingxia/logic';
import { drawingToSvg } from '@liulidesign/huaping/schema';
import { drawings } from './drawings';

/** Shares a file in the open scene format and a picture of the same draft. */
export async function shareDrawing(key: string): Promise<void> {
  const source = await drawings.open(key);
  if (!source) return;
  const { drawing } = source.getState();
  const base = `${lx.fs.userCache}/drawing-${Date.now()}` as const;
  const file = `${base}.excalidraw` as const;
  const picture = `${base}.svg` as const;
  const text = source.file();
  await lx.fs.write(file, text);
  await lx.fs.write(picture, drawingToSvg(drawing));
  await lx.share({ files: [file, picture] });
}
```

Share files and text in separate calls. To share just the words use `lx.share({ text: textOf(drawing) })`.
`source.file()` gives the draft as it stands in Logic. It does not ask the page for words still being typed.

| Call | What it gives |
| --- | --- |
| `drawingToSvg(drawing)` | An SVG in Logic or on the page. Supply `fonts` in the options to name families the reader has. |
| `drawingToSvg(drawing, { ids, hasBackground: false })` | The named elements with their labels, on a transparent background |
| `await nav.toImage({ scale: 2 })` | From a page handler, a temporary path to a PNG in light colors. Give `ids` to export part of the drawing. |
| `textOf(drawing)` | Words from top to bottom, joined with ` · ` |
| `textOf(drawing, id)` | The element's own words, label or frame name. Empty if it has none or is missing. |

By default `nav.toImage` uses light colors even on a dark page. Give `dark: true` for dark colors
and `hasBackground: false` to leave out the paper.
The PNG scale defaults to 2 pixels per point. It drops for a picture that would exceed 8,192 pixels on a side.
If `toImage` rejects because the drawing is too full, use SVG.

On a board with a source, “Export…” opens a window that writes the selection or, with nothing selected, the whole
drawing as a PNG, an SVG or a drawing file. The menu of a selection has “Copy as SVG” only on a board without a source. It copies without a background.
`hasExport={false}` hides the export commands on either board. The page can still call `nav.toImage()`.

## Share a PNG

The page draws the PNG and sends its temporary path to Logic. Share it while the file is still there.

```ts
// pages/share/index.ts
import { definePage, lx } from '@lingxia/logic';

export default definePage({
  actions: {
    async sharePng(path: string) {
      await lx.share({ files: [path] });
    },
  },
});
```

```tsx
// pages/share/index.tsx
import { useLocal, useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import { plan } from '../../shared/plan';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  const nav = useHuapingNav();
  const notice = useLocal('');
  const share = async () => {
    notice.set('');
    try {
      const path = await nav.toImage();
      await actions.sharePng(path);
    } catch {
      notice.set('Could not share the picture.');
    }
  };
  return (
    <page>
      <Button label="Share a PNG" onClick={share} />
      {notice.value && <text>{notice.value}</text>}
      <HuapingEditor nav={nav} defaultDrawing={plan} hasExport={false} label="Plan" className="grow" />
    </page>
  );
}
```

## Copy and paste

The clipboard takes up to 2 MiB of text, including the space needed to encode it. For a larger selection,
Copy and Cut put a line such as `120 selected [huaping:…]` on the clipboard, and the app's source keeps the selection:
any board of the app can paste it until the app closes. Another app gets only the line. A board the page holds copies
likewise for the boards of its page, and refuses such a cut.

HarmonyOS lets an app read the clipboard only with `ohos.permission.READ_PASTEBOARD`. Without it, Paste in the board's menu
brings what was last copied on a board of the app, even when another app has copied something since. Words from another
app are pasted into a text that is being typed.

“Copy as SVG” reports a selection that is too large.

## A list of drawings

Give each `HuapingView` in a list an `onClick` and a box with a height. The whole drawing becomes one button.
A drag scrolls the list.

```tsx
// pages/album/index.tsx
import { List } from '@lingxia/view';
import { HuapingView } from '@liulidesign/huaping/HuapingView';
import type { HuapingViewProps } from '@liulidesign/huaping/HuapingView';

type Entry = { readonly key: string; readonly title: string };

export function Thumbnails({ all, channel, onOpen }: {
  readonly all: readonly Entry[];
  readonly channel: HuapingViewProps['channel'];
  readonly onOpen: (key: string) => void;
}) {
  return (
    <List
      items={all}
      getKey={({ key }) => key}
      className="grow"
      renderItem={({ key, title }) => (
        <view className="h-48 p-2">
          <HuapingView channel={channel} drawingKey={key} label={title} onClick={() => onOpen(key)} className="grow" />
        </view>
      )}
    />
  );
}
```
