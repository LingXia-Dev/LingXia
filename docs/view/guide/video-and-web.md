# Video and web content

Play a video with controls of your own, and show a web page inside yours:

```tsx
import { useLocal, useVideo, useWebView } from '@lingxia/view';

export function render() {
  const player = useVideo();
  const help = useWebView();
  const big = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <video player={player} src="https://media.example.com/intro.mp4"
        poster="images/intro.jpg"
        aria-label="Intro" className="w-full aspect-video rounded-xl" />
      <view className="flex-row gap-2">
        <button onClick={() => (player.paused ? player.play() : player.pause())}
          className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">
          {player.paused ? 'Play' : 'Pause'}
        </button>
        <button onClick={() => big.set(true)}
          className="rounded-lg bg-surface-sunken px-4 py-2 text-text">
          Help
        </button>
      </view>
      <dialog bind={big} closedBy="any" aria-label="Help"
        className="mt-auto mb-0 w-full h-[80%] rounded-t-2xl bg-surface-overlay">
        <webview webView={help} src="https://example.com/help" aria-label="Help"
          className="grow" />
      </dialog>
    </page>
  );
}
```

## Play a video

Give a `<video>` a `src` and an `aria-label`. `poster` is the picture before the first frame. `autoPlay`,
`muted` and `loop` do what they do in HTML.

There are no built-in controls. Make a player with `useVideo()`, give it to the element as `player`, and
build the buttons you want:

- Read its state in render: `player.paused`, `player.currentTime`, `player.duration`. The component runs
  again when one that you read changes.
- Call `player.play()`, `player.pause()` or `player.seek(seconds)` from a handler.

All times are in seconds.

### A progress bar

While a finger holds the thumb, show the finger's place, not the player's:

```tsx
import { useLocal, useVideo, type Video } from '@lingxia/view';

function Progress({ player }: { player: Video }) {
  const down = useLocal(false);
  const at = useLocal(0);
  return (
    <slider
      aria-label="Position"
      min={0}
      max={player.duration ?? 1}
      step={0.1}
      value={down.value ? at.value : player.currentTime}
      disabled={player.duration === null || !player.canSeek}
      onPressChange={({ pressed }) => {
        if (pressed) at.set(player.currentTime);
        down.set(pressed);
      }}
      onChange={seconds => {
        at.set(seconds);
        void player.seek(seconds);
      }}
    />
  );
}

export function render() {
  const player = useVideo();
  return (
    <page title="Film">
      <video player={player} src="public/film.mp4" aria-label="Film"
        className="w-full" />
      <Progress player={player} />
    </page>
  );
}
```

Some videos cannot be moved to another place, so turn the slider off when `player.canSeek` is false.

### When it is a live stream

`player.duration` is `null` for a live stream, and also while the length is not known yet. `player.live`
tells you which. Show a "live" mark instead of a progress bar.

### When it fails

`onError` gives an `event.error`. Show `errorText(event.error)`, and offer `player.retry()` when
`event.error.recoverable` is true.

Where the processor draws the page, a video fails with `E_NOT_SUPPORTED`; Android still plays files. See
[Without a graphics processor](./limits-and-compatibility.md#without-a-graphics-processor).

### Full screen

`player.requestFullscreen()` fills the screen with the picture. To put controls on it, open a `<dialog>`
that holds a `<video>` with the same `player` and no source. The picture moves there without starting
again. Back or `player.exitFullscreen()` leaves.
On a phone the window turns to match the picture. On a tablet or a foldable opened to tablet size,
the picture fits the window.

### Several qualities

Pass `sources={[{ src, label }]}` instead of `src`. The player picks one by itself (`auto`), or people
choose with `player.setQuality(label)`.

## Show a web page

`<webview src>` shows a web document, such as a help page, a map or a payment form. It needs an
`aria-label`, and the host app needs `webview: true` under `capabilities` in `lingxia.yaml`. Only https pages
open. A host can also limit which sites an lxapp may reach, with `resources.bundles[].permissions.network` in
`lingxia.yaml` or in its app registry.

### While it loads, or fails

`useWebView()` tells you how the document is doing. Until it is `done`, the box is empty, so say
something there yourself:

```tsx
import { errorText, useWebView } from '@lingxia/view';

export function render() {
  const web = useWebView();
  return (
    <page className="relative">
      <webview
        webView={web}
        src="https://example.com/help"
        aria-label="Help"
        className="grow"
      />
      {web.status === 'pending' && (
        <text role="status" className="absolute inset-x-0 top-1/2 text-center">
          Loading…
        </text>
      )}
      {web.status === 'failed' && (
        <view
          role="alert"
          className="absolute inset-0 items-center justify-center gap-3 p-6"
        >
          <text>{errorText(web.error)}</text>
          {web.error.recoverable && (
            <button onClick={() => web.reload()}>
              <text>Try again</text>
            </button>
          )}
          {web.canGoBack && (
            <button onClick={() => web.goBack()}>
              <text>Back</text>
            </button>
          )}
        </view>
      )}
    </page>
  );
}
```

| `status` | The box | What next |
| --- | --- | --- |
| `idle` | no `<webview>` shows it | put it on the page |
| `pending` | empty: the first document of this `src` is on its way, or another try after `failed` | |
| `done` | a document, also while it goes on to another (`loading`) | |
| `failed` | empty: the last load failed or the web page's process ended, and `error` is set | `reload()` when `error.recoverable`, `goBack()` or a new `src` |
| `closed` | empty: what native code showed here has ended | a new `src` |

`loading` is true during every load, so use it for a thin line at the top. `host` is the site on screen.
Show it above a document that people type into.

### Let Back go back in the document

```jsx
useBackHandler(() => web.goBack(), { enabled: web.canGoBack });
```

### Hear from the web page

The web page calls `window.lingxia.postMessage(data)`, and your `<webview>` gets
`onMessage({ data, origin })`. On an Android device with an older WebView, `window.lingxia` can appear
only after the page's scripts have begun, or after its `load` event: wait until it exists before posting.

### Move it without loading again

Give the same handle as `webView` to a `<webview>` in a card and to one in a sheet, and render one at a
time. The document moves and keeps its scroll position and what people typed.

## Details

### Players and documents

`useVideo()` and `useWebView()` give one handle for each place you call them. It is the same object in
every render, so you can pass it on freely.

| `useVideo()` | |
| --- | --- |
| state, read in render | `paused`, `ended`, `buffering`, `seeking`, `loadState`, `currentTime`, `duration`, `live`, `canSeek`, `bufferedAhead`, `videoWidth`, `videoHeight`, `playbackRate`, `volume`, `muted`, `quality`, `qualities`, `error`, `fullscreen` |
| commands, from a handler, each a promise | `play()`, `pause()`, `seek(seconds)`, `setMuted(muted)`, `setVolume(0–1)`, `setPlaybackRate(0.25–4)`, `setQuality(label)`, `retry()`, `requestFullscreen()`, `exitFullscreen()` |

| `useWebView()` | |
| --- | --- |
| state | `status`, `loading`, `host`, `canGoBack`, `url`, `title`, `error`, `fullscreen` |
| commands | `reload()`, `goBack()`, `requestFullscreen()`, `exitFullscreen()` |

- They live while an element that shows them is on the page. Moving one to another element in the same
  render keeps it playing or loaded.
- When the last `<video>` of a player leaves, playback stops and the player is released. A command then
  rejects with `E_NOT_SUPPORTED` (reason `videoPlayerMissing`): render a `<video>` with it first.
- After the component that called the hook has gone, a command does nothing and rejects with `E_ABORT`.
- A command in render throws `VIEW_RENDER`.
- `ref` on the element is still its own `useElement()` handle.

### Sources

- `src` and `sources` together fail with `VIEW_PROP`. A new source starts from the beginning.
- `autoPlay` and `muted` set only how a source starts. After that, use the player. Its volume and mute
  hold until another source. `loop` follows its prop.
- `bufferedAhead` is how many seconds are loaded past `currentTime`.

### Seeking

- `seek` resolves once it is asked, not when it has landed. Until then `seeking` is true, and
  `currentTime` is already the target.
- `onSeeked` runs once for each seek that landed. A seek can end without it: a later one replaced it, it
  failed, the source changed or the player closed. To know that a seek is over, read `seeking`. There is
  no `onSeeking`.
- A seek before the video has opened waits for it, unless the source changes first. To begin elsewhere,
  seek in `onLoadedMetadata`.
- `canSeek` is true until the player knows better. It then stays false until a new source or `retry()`.
  Some live streams can go back a little; on HarmonyOS none can.
- When `canSeek` is false, `seek()` rejects with `E_NOT_SUPPORTED` (reason `videoSeekUnsupported`). On a
  failed video it rejects with `player.error`, so call `retry()` first. A handler that returns the
  promise fails with it; write `void player.seek(…)` where that does not matter.

### Live streams

`live` starts false and becomes true when the player finds a live stream. It stays true through a change
of quality, an error or a return to view. It is false again with a new source, with `retry()`, or when
the stream has ended and has a length.

### Video events

- They are `onPlay`, `onPlaying`, `onPause` (with a `reason`), `onWaiting`, `onSeeked`, `onTimeUpdate`,
  `onEnded`, `onRateChange`, `onVolumeChange`, `onQualityChange`, `onLoadedMetadata`,
  `onFullscreenChange` and `onError`. An error is an `LxError`, such as `E_NETWORK`, or `E_QUOTA` with
  reason `videoSessionLimit`.
- `onLoadedMetadata` runs once for a source, when its length is known or it is found to be live, and
  again after `retry()`. In it, only a live stream has `duration: null`. Before the first picture,
  `videoWidth` and `videoHeight` are 0.
- At the end come `onTimeUpdate`, `onSeeked` if a seek led there, `onPause` if it was playing, and
  `onEnded`, in this order. A paused video that is moved to its end has `ended` too.
- `play()` at the end starts from the beginning, without `onSeeked`.

### A video out of view

- After 100 ms out of view, a playing video pauses with reason `parked` and keeps its last picture. Back
  in view, it plays on.
- `play()` meanwhile waits until it is in view. `pause()` keeps it paused then.
- A video that had finished starts over when it or its page comes back into view. It plays with
  `autoPlay`. Without it, or after a `pause()`, it waits at its start.

### Full-screen rules

One player at a time can be full screen. `player.fullscreen` and `onFullscreenChange` follow it. Without
a dialog of yours, the bare picture fills the window. `requestFullscreen()` of a `useWebView()` works the
same way.

### `<webview>`

- A page that is not over https, or of a site the host does not allow, is not opened. `onBlocked({ url })` tells you.
- `onLoad({ url, title })` runs when a document has loaded. `onError` gives an `LxError`, such as
  `E_NETWORK`, or `E_PERMISSION_DENIED` with reason `sourceNotGranted` for a site the
  host does not allow.
- The web engine's own error page never shows. If a `<webview>` has neither `webView` nor `onError`,
  `lingxia dev` logs once that nobody tells the reader about a failure.
- Its `prefers-color-scheme` follows the page.
- `handlesDrags` leaves drags on it to the web page, for a map or a drawing. Otherwise the scrolls and
  sheets around it may take them.
- `reload()` loads the address that failed, or the document on screen. It never sends a form again. After
  a form that failed, it goes back to that form. A page that answered a form is loaded by its address,
  and may show something else than before. After `sourceOpensApp`, it opens that app again.
- `goBack()` after a failed load shows the document before it, with what was typed where the web engine
  keeps it.
- It cannot sit inside a control that can be pressed (`VIEW_BUTTON`).
- While it fades, scales, rotates, or is masked or blurred, it shows a still picture and takes no input:
  see [Motion](motion.md).

### Web flows from native code

Rust code of the host or a plugin can show a web page of its own in your page, such as a sign-in. It
calls `web_flow::embed`, sends the value of `flow.source()` to the page, and awaits `flow.wait()`. Use
that value as the `src`. Your page does not get its URL, title or messages.

- Place the `<webview>` as soon as the action has the source: `signIn.status === 'streaming'`, with
  `src={signIn.value.source}`. Do not wait for `web.status`, which starts only then.
- The host's limit on sites does not apply. `host` names the site it shows.
- `closed` while the action still runs means that native code is finishing. Say so until the action ends.
  A crash ends the flow too, and the action says why.
- The source works once and on one page; otherwise it fails with `sourceNotGranted`. To move the document
  on the page, keep the same `useWebView()` handle.
- It gets no camera, microphone, location, file picker or download. New windows open in its place.
