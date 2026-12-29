# Pictures and other files

The app says where pictures, videos, audio and files come from, and where they go. Without `media` the editor offers none.

```ts
// logic/albums.ts
import { lx } from '@lingxia/logic';
import { createJinshuSources, deviceSourceOptions, type PickedFile } from '@liulidesign/jinshu/source';

/** What your server says of a file it took. */
export type Uploaded = { readonly src: string; readonly width?: number; readonly height?: number };

async function send(file: PickedFile, onProgress: (ratio: number) => void): Promise<Uploaded> {
  const task = lx.network.upload('https://api.example.com/files', { path: file.path, fileName: file.name });
  for await (const { fraction } of task) if (fraction !== undefined) onProgress(fraction);
  return (await (await task.result).json()) as Uploaded; // `result` rejects when the server says no
}

export const albums = createJinshuSources(key => ({
  ...deviceSourceOptions(lx.storage, `album/${key}`),
  media: {
    // Null when the person gave up; `{ src }` for one the app has already.
    async pick({ kind }) {
      if (kind === 'image' || kind === 'video') {
        const picked = await lx.pick.media({ kinds: [kind], limit: 1 });
        return picked.status === 'ok' ? { file: picked.files[0] } : null;
      }
      const picked = await lx.pick.file();
      return picked.status === 'ok' ? { file: picked.file } : null;
    },
    upload: send,
  },
}));
```

The editor shows the picked file and its progress until `upload` returns a permanent address.
**Without `upload`, the document stores the path for this session. The picture is gone after a restart.**
The editor also needs `upload` to accept dropped or pasted files.

An app without a server can use `upload: keepFile` in place of `upload: send` to copy each file into its own folder.

```ts
// logic/keepFile.ts
import { lx } from '@lingxia/logic';
import type { PickedFile } from '@liulidesign/jinshu/source';

export async function keepFile(file: PickedFile): Promise<{ src: string }> {
  const folder = 'lx://userdata/pictures';
  await lx.fs.mkdir(folder, { recursive: true });
  const to = `${folder}/${Date.now()}-${encodeURIComponent(file.name)}`;
  await lx.fs.copy(file.path, { to });
  return { src: to };
}
```

## While a file is on its way

- **A save waits for it.** Once `onProgress` was silent for ten seconds the save goes on without it, and the block is asked about like one that failed.
- **It failed, or the app closed meanwhile.** It waits as `failed-upload`: the person uploads it again, for which they may have to choose the
  file again, or takes the block out. Until then what is saved has a path that is good on this device and in this session only, so look for
  `failed-upload` in `waiting` before you share or print a document.
- **Something else was done with the block meanwhile.** What the person did stands. A name, a description or a poster they gave stays. Where they gave the
  picture another address, or took another version of the document without it, the uploaded file does not take its place: it waits as `displaced-edit`, to be put in
  below, saved elsewhere or discarded. Where they deleted the block, the file is asked about only if they bring the block back.

## Files that are shown

`filePolicy` of the source says whether a file is a card or shown in the page, `allowedSrcSchemes` where a file may be loaded from. On a
page, `resolveSrc` turns a stored address into one that can be loaded. Sign the app's own addresses alone: people paste
pictures from anywhere, and a token on those would hand the sign-in to strangers' servers.

```tsx
// pages/album/index.tsx
import { useView } from '@lingxia/view';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type page from './index';

/** Where the app keeps files, with the slash that ends the host. */
const OURS = 'https://files.example.com/';

export function render() {
  const { data, actions } = useView<typeof page>();
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="summer" resolveSrc={src => (src.startsWith(OURS) ? `${src}?token=${data.token}` : src)} />
    </page>
  );
}
```

```ts
// pages/album/index.ts
import { definePage } from '@lingxia/logic';
import { albums } from '../../logic/albums';

export default definePage({ data: { token: 'abc' }, actions: { syncDoc: albums.serve } });
```
