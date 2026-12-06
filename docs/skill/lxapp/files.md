# Files

LingXia-managed files: storage classes, `lx.network.download`, `lx.fs`, uploads,
media outputs, and cleanup. A returned `lx://` path tells you its lifetime.

## Storage classes

| Class | URI | Lifetime |
| --- | --- | --- |
| Temp | `lx://temp/<opaque_id>` | short-lived, session-scoped, auto-cleaned |
| User Data | `lx://userdata/<path>` | durable, never auto-cleaned |
| User Cache | `lx://usercache/<path>` | regenerable, auto-cleaned under capacity pressure |

Use only `lx://` URIs, never native paths. Never keep a business reference to a
temp URI; copy it into userdata first. User-visible downloads belong to the
host downloads center, not to these classes.

## `lx.network.download`

`download(url, options?)`: `to` picks where the file goes, and the result's
`storage` (`temp` | `userdata` | `downloads`) says where it went.

```ts
(await lx.network.download(url, { signal }).result).path;          // lx://temp/<opaque_id>
(await lx.network.download(url, { to: "videos/a.mp4" }).result).path; // lx://userdata/videos/a.mp4
lx.network.download(url, { to: "downloads", suggestedName: "a.mp4" }); // the user's Downloads
```

- A `to` path is relative or `lx://userdata/...` and must not exist yet; a
  file literally named `downloads` needs `lx://userdata/downloads`.
- `to: "downloads"` saves to the user's Downloads (shown in the
  downloads page) and needs the `downloads` host grant **and** a native session
  grant ([permissions](../native/permissions.md)); without it the call fails.
  `suggestedName` is sanitized and never overwrites. A `downloads` URI is
  opaque to `lx.fs`.
- `result` rejects `E_NETWORK` on an HTTP error status (`reason: 'serverErrorStatus'`,
  `data.status`) or no answer (`'connectionFailed'`); upload, by contrast, resolves any status.
- A failed or canceled download leaves no partial file. `pause()` rejects where
  the platform cannot pause; `resume()` continues a paused one.
- Every task (download, upload, `compressVideo`, update `apply()`) iterates
  `{ loaded, total?, fraction? }` and returns its result, so a page stream is
  `async *get(url) { return yield* lx.network.download(url); }`. One consumer;
  leaving the loop early cancels a task that has `cancel()` (not update `apply()`).
  Your own cancel (`cancel()`, early exit, `signal`) rejects `result` with `E_ABORT`
  and is never reported as unhandled.

## `lx.fs`

`lx.fs.file(path)` is a lazy reference; pick the representation with a method,
as with Web `Blob`:

```ts
const file = lx.fs.file("notes.json");
const text = await file.text();            // string, strict UTF-8
const value = await file.json();           // unknown; json<Notes>() names the shape, unchecked
const bytes = await file.bytes();           // Uint8Array
const buffer = await file.arrayBuffer();    // ArrayBuffer
const encoded = await file.base64();        // string
```

- Relative paths resolve under userdata; `lx.fs.userData` and
  `lx.fs.userCache` are the explicit roots. Reads also accept
  `lx://temp/...`.
- Each read is limited to 16 MiB. Pass larger files by path to upload,
  preview, or native APIs.
- `write(path, { data })` takes a string, `ArrayBuffer`, or typed array;
  `encoding: "base64"` decodes a Base64 input string.
- `readDir(path)` resolves to entries with `name` and `kind`
  (`'file' | 'directory' | 'symlink'`); `stat` reports the same `kind` plus `size`
  and times. `exists` never rejects.
- `mkdir(path, { recursive })` and `remove(path, { recursive })` manage
  directories; a non-empty one needs `recursive`.

### Copy and move

```ts
await lx.fs.copy(result.path, {
  to: "media/video.mp4",                // relative → lx://userdata/media/video.mp4
});

await lx.fs.rename(result.path, {
  to: `${lx.fs.userCache}/previews/video.mp4`,
});
```

- Sources: temp, userdata, usercache; `copy` also takes a picked file. Destinations:
  userdata or usercache.
- `copy` takes one file. `rename` also moves a directory, but not a picked path.
- Parent directories are created. `write` replaces a file (`overwrite: false`
  refuses); `copy` and `rename` overwrite only with `overwrite: true`. None
  replaces a directory.
- `rename` moves: a temp download renamed into usercache becomes cache without
  a second copy.

## `lx.network.upload`

`upload(url, { path, ... })`, from Logic; the file streams without entering
JavaScript memory.

- Form endpoint: default `bodyMode: 'multipart'`, method `POST`; `field`,
  `fileName`, `fields` build the envelope.
- Raw or presigned URL: `bodyMode: 'raw'` with the signed method, headers, and
  MIME type, and no form fields.

```ts
const task = lx.network.upload(presignedUrl, {
  path: filePath,
  method: 'PUT',
  bodyMode: 'raw',
  type: contentType,
});
for await (const { fraction } of task) updateProgress(fraction ?? 0);
const response = await task.result; // { status, ok, headers, text, json() }
```

- Any HTTP status resolves: check `ok` before reporting success.
- `cancel()` and `signal` are available. Keep the source file
  until the transfer ends.

## Picking files

`lx.pick.*` resolve `{ status: 'ok', … }` or `{ status: 'canceled' }`. Each
`PickedFile` is `{ path, name, size, type }`: `type` is the MIME type derived
from `name`'s extension, so branch on `type`, never on `path`.

```ts
const r = await lx.pick.media({ types: ['image', 'video'] })
if (r.status === 'canceled') return
const videos = r.files.filter(f => f.type.startsWith('video/'))
```

- `path` is opaque (it may be `content://` or native); pass it to LingXia APIs
  (`lx.fs` reads, `lx.share`, uploads), never parse it. `name` is display-only.
- A picked `path` is read-only and valid for this session. Whether it is a copy
  or the live original differs by host, so to keep the file, `lx.fs.copy` it
  into userdata or usercache.
- A `pick.directory` `path` is a read-only root: read a child as
  `` `${path}/${relative}` `` (percent-encode each segment); `lx.fs.file`
  throws on a missing child, so check `exists` first. On Android and HarmonyOS
  phones it needs a `defaultPath` in lxapp storage, else `E_NOT_SUPPORTED`:
  fall back to `pick.files`.

## Media outputs

`lx.pick.media` on mobile and `lx.media.compressImage` return temp files: `lx.fs.copy`
keeps a copy, `lx.fs.rename` moves it into userdata or usercache. `compressVideo` and
`videoThumbnail` write to their `to` path, or to temp without one.

## Cleanup and quotas

Limits come from host [`storage`](../app/project.md#storage) (MiB; `0` disables
one): `tempMaxSizeMB` 1024 per session, `cacheMaxSizeMB` 2048 and
`dataMaxSizeMB` 4096 per lxapp, `appStorageMaxSizeMB` 16384 for userdata plus
usercache.

A write, copy or move over a cap rejects `E_INVALID_ARG`; its `detail` (a log string, not
for branching) names the quota, such as `USERDATA_QUOTA_EXCEEDED`.

- **Temp** is removed with its session and oldest-first under the cap; the OS
  may also clear it.
- **Usercache** is LRU-evicted from 80 % down to 50 % of the cap. A WebView page
  that keeps assets in its own cache stops refreshing their access time:
  `lx.fs.stat(path)` them at session start, or keep them in userdata.
- **Userdata** is never evicted; over the app-wide cap, usercache is cleaned
  first.
- On a full disk, writes evict usercache and retry once, then fail; tell the
  user.

## Host cache

`lx.host.cache` works only in the [Control app](../app/control-app.md); elsewhere
its calls fail `E_PERMISSION_DENIED`. For a product-wide "clear cache" setting:

```ts
if (lx.app.info.role !== 'control') return;
const reclaimableBytes = await lx.host.cache.size();
const result = await lx.host.cache.clear();
// result: { freedBytes, skippedActivePaths, webview, failures }
```

- Clears usercache, idle temp, and the WebView HTTP cache; never userdata, KV
  storage, Downloads, cookies, or installs.
- Running lxapps (including the caller) keep their cache; to clear one, use its
  host "clear cache and restart" action.
- Sizes are estimates. `webview` is `cleared`, `unsupported`, or `failed`; show
  skipped and failed work, and never promise everything was cleared.
