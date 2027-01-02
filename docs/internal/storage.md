# Lxapp storage

For contributors changing managed files, quotas, or cache maintenance. The
author-facing contract is [`docs/skill/lxapp/files.md`](../skill/lxapp/files.md).

LingXia manages three file areas per lxapp (userdata, usercache, temp) and two
caches it fills for itself (the HTTP store, View bytecode and WebGPU pipelines).
Invariants:

- A final file is never partial: downloads and `lx.fs` writes publish by rename.
- Eviction touches only usercache and LingXia's own caches, never userdata.
- A cache file that does not match its key reads as a miss; the OS may delete
  any cache file at any time.
- A clear never restarts an app and never removes a live instance's files.

## Physical layout

Temp lives under the OS app-cache directory (disposable). Userdata and
usercache both live under app data: usercache deliberately so, because LingXia
owns its cleanup policy rather than the OS. The on-disk layout is internal and
may change between releases.

## Atomic writes

Downloads stage in a private location and move into place on success, so a
failed or canceled download never leaves a partial final file; pausing keeps
the staging for `resume()`, and identical URLs may download concurrently.
Downloads bound for temp stage apart from the rest; their staging, active or
paused, counts toward the session's temp limit but is never evicted by it, and a
file moving out of it is counted once. Downloads bound for userdata stage apart
too: their staging is room userdata already promised, so another userdata
download is bounded by userdata (and host-wide) room less it. Only the bound
sees that staging; `lx.fs` writes do not, and finalisation rechecks the real
quota. Staging bound for Downloads counts nowhere.
`lx.fs` final writes use a sibling temp file and rename/replace. A publish
that must not overwrite uses the OS's exclusive rename, so a file that appears
meanwhile is never replaced.

Each download attempt owns an HTTP abort guard through body consumption;
dropping the future must stop the transport as well as release its caller.
Non-persistent shared-cache subscribers may elect a replacement when their
leader disappears (at most three attempts). Ordinary transfer failures do not
trigger this takeover; the existing retry policy still governs those failures.
A persistent leader publishes its outcome to joiners like any other; a
persistent caller never joins, since it owns its own task record.

A download in `lingxia-transfer` may carry an optional bound on persisted
bytes. The cumulative size, resumed data included, is checked before each chunk
is written, a declared `Content-Length` over it fails before the body is read,
and an oversized transfer is never published; it fails `TooLarge`. The bound is
part of concurrent-download matching, so a bounded consumer cannot join an
unlimited transfer.

`lx.network.download` bounds each run by the smallest of its destination's quota
room (temp limit less other temp-bound staging, userdata and host-wide room)
and, where free space alone is tighter than those, the volume's room once
LingXia's caches are given up, plus its own part file. The usercache figure in
that room is reused for 30 seconds, so a burst of downloads scans once. An oversized download
fails with the limit it hit (`storageQuotaExceeded`, or `storageFull`) at the headers
when the size is declared, and at that byte otherwise. Finalisation checks the
quotas again, since the room is measured when the run starts.

## Eviction triggers

The usercache limit is a tenth of the volume between 256 MiB and 2 GiB, fixed
once by `init_storage` (2 GiB before it, or where the volume cannot be
measured); the limits that refuse writes (temp, userdata, host) stay fixed,
since on a small device the disk's own `storageFull` is the truthful bound for
them. `E_QUOTA` data carries `usedBytes`, what counted toward the limit when
the write was refused (staging promised to other downloads included), for
every limit but `host`, and `requestedBytes`, the size of the file being
written, when known. The KV store's 20 MiB cap is `E_QUOTA`
(`storageQuotaExceeded`) without `data`: it is none of these four limits. A key
or value past its own cap is `E_INVALID_ARG`.

Usercache cleanup runs at host startup, on usercache writes, and app-wide when
total storage nears the app-wide limit (`APP_STORAGE_MAX_BYTES` in `lingxia-service`). A freshly written file is never
evicted by the write that stored it. Access time is refreshed by `LxFile`
reads, `readDir` (of the files it lists), `stat`, `exists`, copy/move from usercache, and WebView
`lx://usercache` loads that reach the scheme handler.

## Disk space

Limits count only LingXia's own bytes; the device's free space is read from the
volume by `lingxia_platform::disk_space` (`statvfs`, `GetDiskFreeSpaceExW`), and
`same_volume` compares devices, or drive letters and shares on Windows. Two
figures: what a write can count on
(on Apple, Foundation's important-usage capacity, which includes space the OS
purges on demand) bounds downloads; what is free now decides eviction and the
reserve, since the OS purges lazily. Android's allocatable bytes are not used:
they hold only for writes made through `allocateBytes`. Caches count as room only on the
volume they live on, and room is always made on the volume of the write that
needs it.

Session ids restart in every process, so a session's temp directory name also carries a
per-process tag: a killed run's temp, staged downloads included, is swept at the next start
of that lxapp, never inherited by its new session.

Room comes, in order, from garbage (temp of ended sessions, installs and staged
archives no record points at), the HTTP store, then usercache LRU across lxapps;
userdata and a write's own source and destination never. A write takes room
only all or nothing: when everything on the volume cannot hold it, nothing is
deleted and it fails `E_IO` `storageFull` with `bytesToFree`, what the user
must free beyond LingXia's caches. Room is made in the usercache root
`init_storage` registered; before it only garbage and the HTTP store give room.

- **Reserve.** 5 % of the volume, at most 512 MiB and at least 64 MiB: about the
  OS's own low-storage line. At startup, below it, LingXia frees best effort
  toward it, sparing usercache used in the last five minutes; a pass that falls
  short waits ten minutes before scanning again. Still short after it, the
  WebView's own HTTP cache is cleared: unmeasured and async, it never joins a
  write's room. The reserve never refuses a
  write and is not kept on the write path.
- **After `ENOSPC`** a write asks for its bytes plus the reserve when the
  caches can give that, else its bytes plus 1 MiB: a nearly full APFS volume
  cannot write all the free space it reports (about 11 MB short on a 400 MB
  volume), so the bytes alone are not enough.
- **`lx.fs` writes** make room on `ENOSPC` and retry once. So do KV `set`,
  `delete` and `clear` on the engine store's `storage_full` (a copy-on-write
  store needs room even to delete); the engine reopens a store an I/O failure
  poisoned.
- **Downloads** are bounded before the body arrives (below). With a declared
  size, the headers make room for the rest before any body byte is written,
  then top up toward the reserve best effort, so a download never fills the
  volume to its last byte. A full device mid-body (or at the part file) fails
  `StorageFull` in the transfer but keeps its part, makes room for the rest and
  resumes once, unless a pause or cancel landed meanwhile; with no declared
  size it frees what it can up to the reserve and resumes if that freed
  anything. A destination on another volume bounds the download by that
  volume's room too, since the final move is then a full copy.
- **Packages** (lxapp and plugin updates, host-app updates) keep their `.part`
  on a full device, free what they can once and resume, then fail `storageFull`.

## File handles

`FileHandle` records live in `<kv store stem>.file-handles.json` beside the
app's `lx.storage` file (one per app, channel and data profile), not in it:
`lx.storage.clear()` and the KV quota never reach them. Writes are atomic
renames. A record holds the opaque OS grant, which never leaves the core, and
the file's identity where the grant is unstable. The in-memory registry in
`lingxia-logic` loads a store on first touch. Changes to stored fields write
the store, except `lastUsedMs`, which reaches disk at most every ten minutes.

For a racy mtime (within 2 s of this device's clock or in the future), `stat`
reads the file. The record keeps the first digest seen under that mtime so a
later edit in the same tick conflicts even across a restart. If the provider's
clock lags by 2 s or more, a same-tick edit can go unseen.

The record also keeps the last known content digest, the version returned to
the app and the version derived from the stamp. When the stamp changes, `stat`
and guarded writes keep the app's version if a read confirms the digest. If
different bytes would get that same version, the digest salts the new version.
A read refused for size clears the last known content so a settled `stat`
can use the stamp alone.

- Limits: 64 stored handles per (app, plugin), 100 per host; Android's SDK
  keeps at most 28 read-only pick grants, so all stay under its 128 persisted
  URI grants. A new handle is retained first, then evicts the least recently
  used one not used this launch, or else demotes the least recently used live
  one to this launch only (its grant is released by the next reconcile).
- A grant is retained (`retain_file_handle`) after the record enters the
  registry, and released only when no store or live handle names it: the OS
  grant belongs to the host, not one lxapp. Picking a known file retains again,
  which promotes a launch-only handle. A known file has the same grant or, since
  iOS mints a new bookmark per pick, the same identity (its document identifier
  on the volume's UUID, else its path). That pick's grant serves I/O at once and
  replaces the stored one once retained; a refused retain keeps the stored one.
  The replaced grant may serve an I/O call in flight, so the next reconcile
  releases it. Once per process, before the first retain, retained grants no
  store names are released. Android lists only the grants its SDK ledger
  recorded, never ones the host app took itself.
- A store that does not parse is renamed `*.unreadable` and its app's handles
  last this launch; while any store is unreadable nothing is released.
- Entering, leaving, restoring or removing a data profile invalidates its
  cached store.
- A restored handle is retained again before its first I/O in a process, once,
  retried after a failure (HarmonyOS activates persisted policies per process;
  it persists only a policy activation reports as not persisted, and only in a host
  AppGallery Connect granted `ohos.permission.FILE_ACCESS_PERSIST`; elsewhere handles
  last this launch). A grant the
  platform re-mints on resolve (an iOS stale bookmark) replaces the stored one,
  unless a pick replaced it first.
- Uninstall removes each channel's store, drops it from the registry and
  releases its grants. An update keeps it.

## HTTP store

Bytes LingXia fetches for itself (remote GPU page images, `lx.audio` sounds,
favicons, registry icons, preview media) go through the `lingxia-transfer` HTTP store, under the OS
cache dir at `lingxia/http`. Entries are keyed by partition and URL: an appid
(`<appid>/plugin:<id>` for a plugin's pages), or `host:<name>` for bytes shared
across apps on purpose. Callers check their own grants before a lookup.
Only a request with no headers but `Accept`/`Accept-Language` uses the store;
only a whole `200` without `no-store`, `Set-Cookie` or a `Vary` beyond
`Accept-Encoding` is stored, and `private` only in an app's partition.
A redirect is followed under the caller's guard and `allow_http`; an answer behind
one is never stored, nor asked for with the stored validators.
Freshness follows `Cache-Control`/`Expires` less `Age`, else 10% of the age
since `Last-Modified` (at most 24 h); stale entries revalidate with validators,
and a 304 serves the stored body. A stored body still answers only within the
asker's `max_bytes`. `stale_on_error` serves an entry the origin cannot be
reached for, never a `no-cache` or `must-revalidate` one; GPU page images ask
for it, a View `fetch` does not. Every write takes a new body file and moves the
row to it before the old one goes, and a hit is returned opened, so neither a
newer write nor eviction takes a body from its reader; opening the store removes
bodies no row names. The store evicts LRU by bytes
within a 256 MB budget. A transfer stages its body in a `.part` file that a
canceled or failed fetch removes; opening the store sweeps staging left by a
crash, and `clear()` sweeps any not owned by the running process. Only one live
store may own the directory: a second open fails instead of rebuilding it.

A remote sound is copied out of the store into session temp for the decoder, under the temp quota;
the copy goes with the sound, the cached body stays under the store's budget.
Streamed media (`<video>`, audio players) never enters the store: the platform
player fetches it.

Package downloads (updates, plugins) bypass the store and resume from a `.part`
file instead: they are large and used once, so caching them would only crowd
out small reusable entries.

## View bytecode

GPU page modules compiled by QuickJS persist under the OS cache dir at
`lingxia/view-bytecode`, one `.qbc` file per key. The key hashes the source, the
module specifier, the View crate version, the QuickJS version and the View ABI,
so any engine change is a miss rather than a bad load. The header repeats the
key and a SHA-256 of the content, for the lowered styles beside it as well; a
renamed, truncated or damaged file is removed on read. This guards against
damage, not against a program of the same user that writes there on purpose. A
read refreshes the file's mtime, and trimming drops the oldest files beyond 32
MB, never the one just written.

## WebGPU pipelines

On Vulkan (Android, HarmonyOS) each lxapp's compiled pipelines persist under
`lingxia/view-pipelines`, one file per lxapp and adapter key. The file carries
a SHA-256 of its payload; a mismatch is removed on read, and wgpu opens the
cache with `fallback: true`, so a foreign or stale blob is a miss, never an
error. Right after pipelines are built a background thread reads the cache
(a page may destroy its device any time later) and writes it only when the blob
changed. A blob over 8 MB is dropped rather than grown; trimming keeps the
directory under 32 MB, never dropping the file just written. `lx.control.cache.clear()` empties the directory.

## Theme fonts

Copies of the fonts themes name, where a package cannot be mapped or may be written over, lie under the
OS cache dir at `lingxia/theme-fonts/<theme>/<sha256>.<ttf|otf>`: `host`, `app-<id>`, `plugin-<id>`, and
`host-dev` for what a dev session pushed. A copy is checked against its name before it appears; the files a
theme no longer names go when its next copy is made, and at start those of an lxapp that left the package.
The host's stay as long as the product's theme names them, whatever the person's own choice leaves out.
Without a copy, text draws in the system's font.

## Host cache maintenance

`lx.control.cache.clear()` removes unprotected lxapp usercache, idle session temp,
shared runtime artwork, the HTTP store, and the WebView's HTTP cache, never its cookies.
The startup pass trims the HTTP store to its budget. Package maintenance also
reclaims orphaned installs and staged archives, preserving referenced paths,
active work, recent writes, and paths with uncertain timestamps.

Protection of a live instance begins before storage initialization and lasts
until the instance is released; lingering runtime work may conservatively keep
a closed app protected.

`size()` estimates reclaimable managed file bytes, not total storage.
`freedBytes` sums estimates for removed paths rather than diffing two usage
snapshots; neither includes WebView bytes or promises reclaimed disk blocks,
and partially removed paths are not counted. `skippedActivePaths` counts
protected cache/session directories, not apps. A partial clear resolves with
`failures`; failing to initialize or run the task rejects.
