# Video and web content

```tsx
import { useLocal, useVideo, useWebView } from '@lingxia/view';

export function render() {
  const player = useVideo();
  const help = useWebView();
  const big = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <video player={player} src="https://media.example.com/intro.mp4" poster="images/intro.jpg"
        aria-label="Intro" className="w-full aspect-video rounded-xl" />
      <view className="flex-row gap-2">
        <button onClick={() => (player.paused ? player.play() : player.pause())} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">
          {player.paused ? 'Play' : 'Pause'}
        </button>
        <button onClick={() => big.set(true)} className="rounded-lg bg-surface-sunken px-4 py-2 text-text">Help</button>
      </view>
      <dialog bind={big} closedBy="any" aria-label="Help" className="mt-auto mb-0 w-full h-[80%] rounded-t-2xl bg-surface-overlay">
        <webview webView={help} src="https://example.com/help" aria-label="Help" className="grow" />
      </dialog>
    </page>
  );
}
```

## `<video>`

`<video src>` plays one file; `sources={[{ src, label }]}` offers the same video at several qualities,
which the player picks from (`auto`) or the person chooses. Not both (`VIEW_PROP`). A new source starts
over from the beginning. `poster` shows until the first frame.

`autoPlay` and `muted` set how a source starts, as HTML's attributes do; `loop` follows its prop.
Everything after the start goes through the player; the mute and volume it sets hold until another
source.

`useVideo()` is the page's player, given to the element as `player` (`ref` stays the element's own
`useElement()` handle). Read its state in render (`paused`, `currentTime`, `duration`, `live`, `canSeek`, `loadState`,
`bufferedAhead` in seconds, `error`, …): a field you read re-renders the component when it changes. Call `play()`, `pause()`,
`seek(seconds)`, `setMuted`, `setVolume`, `setPlaybackRate` or `setQuality(label)` from a handler.
At the end of a file, even after a seek there, `play()` starts again from zero without firing `onSeeked`.
Times are in seconds, as on the web. `seek` resolves once asked, before it lands: until then `seeking`
is true and `currentTime` already reads the target. `onSeeked` comes once for each seek that landed.
A seek can end without `onSeeked`: overtaken, failed, the source changed, the player closed. Follow
`seeking`, not `onSeeked`, to know it is over; there is no `onSeeking`. A seek asked before the video
opens waits for it, unless the source changes first. To start a new source elsewhere, seek in its
`onLoadedMetadata`.

Read `player.canSeek` before offering seek controls. It is `true` until the player knows that this video
cannot seek, and then stays `false` until a new source or `retry()`. Some live streams can go back within
a window. On HarmonyOS no live stream can. When it is `false`, `seek()` rejects with `E_NOT_SUPPORTED`
(reason `videoSeekUnsupported`); on a failed video it rejects with `player.error`, so call `retry()`
first. Use `void player.seek(…)` where that does not matter, since a handler that returns the promise
fails with it.

A progress bar needs the player, and the finger's place while it is down:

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
      <video player={player} src="public/film.mp4" aria-label="Film" className="w-full" />
      <Progress player={player} />
    </page>
  );
}
```

`player.duration` is `null` for a live stream and while the length is unknown. `player.live` tells
the two apart. It starts `false`, turns `true` when the player identifies a live stream, and stays
`true` through a quality switch, an error or a return to view. It turns `false` with a new source,
with `retry()`, or when the stream ends and has a length.

`onLoadedMetadata` fires once per source when the player knows the length or identifies a live stream,
and again after `retry()`. In this event only a live stream has `duration: null`. Before the first
picture, `videoWidth` and `videoHeight` are both 0.

Events report what happened: `onPlay`, `onPlaying`, `onPause` (with a `reason`), `onWaiting`,
`onSeeked`, `onTimeUpdate`, `onEnded`, `onRateChange`, `onVolumeChange`, `onQualityChange`,
`onLoadedMetadata` and `onError`. `onError`'s `event.error` is an `LxError` (`E_NETWORK`, `E_QUOTA` with reason
`videoSessionLimit`, …) with `recoverable`; show `errorText(event.error)` and, when it is recoverable,
offer `retry()`.

At the end come, in this order, `onTimeUpdate`, `onSeeked` where a seek led there, `onPause` if it was
playing, and `onEnded`. A paused video sought to its end has `ended` too.

A playing video out of view for 100 ms (scrolled away, a carousel page swiped off) pauses silently
with reason `parked` and keeps its last frame; back in view it plays on from there. A `play()` while
parked waits for the view; a `pause()` keeps it paused when it returns. A clip that had finished
starts over when it or its page comes back into view: it plays with `autoPlay`, and otherwise, or
after a `pause()`, waits at its start.

The View draws no controls: build them from the player's state.

### Full screen

`player.requestFullscreen()` shows one player full screen. Draw the full-screen page yourself in an
open `<dialog>` holding a `<video>` with the same `player` and no source: the picture moves there
without restarting. Without such a dialog, the bare picture fills the window. Back or
`exitFullscreen()` leaves; `player.fullscreen` and `onFullscreenChange` follow it.

## `<webview>`

`<webview src>` embeds a web document: help pages, a payment form, a map. It needs `aria-label`. The
host app needs the `webview` capability in `lingxia.yaml`.

- Navigation stays inside the lxapp's `trustedDomains` over https; anything else is canceled and
  reported to `onBlocked({ url })`.
- `onLoad({ url, title })` fires when a document has loaded; `onError`'s `event.error` is an `LxError`
  (`E_NETWORK`, `E_PERMISSION_DENIED` with reason `sourceNotGranted` for a host outside `trustedDomains`, …).
- A document that failed never shows the web engine's own error page: the box is empty and the page says why. A `<webview>`
  with neither `webView` nor `onError` has nobody to say it; `lingxia dev` logs that once.
- The web page talks to the View with `window.lingxia.postMessage(data)`, which arrives at
  `onMessage({ data, origin })`.
- Its `prefers-color-scheme` follows the page's appearance.
- `handlesDrags` leaves drags that start on it to the web page (a map, a drawing); otherwise the
  View's scrolls and sheets may take them.

`useWebView()` is one live document that several `<webview>`s can show in turn, given to each as
`webView`: moving it from an inline card into a sheet keeps its page, scroll and form state without
reloading. `requestFullscreen()` works as the player's does.

Its `status` says what the box shows, in the words `useAction` and `useRead` use, and narrows `error`:

| `status` | The box | Next |
| --- | --- | --- |
| `idle` | no `<webview>` shows the handle | put it on the page |
| `pending` | empty; the first document of this `src` is on its way, or another try after `failed` | |
| `done` | a document, also while it goes on to another (`loading`) | |
| `failed` | empty; the last load failed or the web page's process ended, and `error` is set | `reload()` when `error.recoverable`, `goBack()` or a new `src` |
| `closed` | empty because what native code showed here has ended | a new `src` |

`loading` is true during every top-level load, so a thin progress line can follow it while `done` keeps
the document on screen. `host` is the site on screen, to show above a document the person types into.

```tsx
import { errorText, useWebView } from '@lingxia/view';

export function render() {
  const web = useWebView();
  return (
    <page className="relative">
      <webview webView={web} src="https://example.com/help" aria-label="Help" className="grow" />
      {web.status === 'pending' && <text role="status" className="absolute inset-x-0 top-1/2 text-center">Loading…</text>}
      {web.status === 'failed' && (
        <view role="alert" className="absolute inset-0 items-center justify-center gap-3 p-6">
          <text>{errorText(web.error)}</text>
          {web.error.recoverable && <button onClick={() => web.reload()}><text>Try again</text></button>}
          {web.canGoBack && <button onClick={() => web.goBack()}><text>Back</text></button>}
        </view>
      )}
    </page>
  );
}
```

`reload()` loads the address that failed, or the document on screen. After a failed load `goBack()`
shows the document before it, with what the person typed where the web engine keeps it. `reload()`
never sends a form: after one that failed it goes back to the form, and the page that answered one is
loaded by its address, which may show something else than the answer did. Offer it when `web.error` is
`recoverable`: then another try can help. After `sourceOpensApp` it opens that app again. `goBack()` with
`useBackHandler` gives Back to the document first:
`useBackHandler(() => web.goBack(), { enabled: web.canGoBack })`.

A `<webview>` cannot sit inside a pressable control (`VIEW_BUTTON`). It moves live with a
translation; while it fades, is masked or blurred, or scales or rotates as it enters or leaves, it
shows a still picture of the page and takes no input ([Motion](motion.md)).

### Web flows

Native code calls `web_flow::embed` for a GPU View page of the host or a plugin.
It sends the opaque value of `flow.source()` to the page, then awaits `flow.wait()` in Rust.
Use that value as the `src` of the page's `<webview>`. The page receives no URL, title or messages.

- Place the `<webview>` as soon as the action has the source, not by `web.status`, which only starts
  then: `signIn.status === 'streaming'`, with `src={signIn.value.source}`.
- `trustedDomains` does not bind it. `host` names the site it shows.
- `closed` while the action still runs means native code is finishing: say so until the action settles.
  A crash ends the web flow too, and the action says why.
- Using the source twice or on another page fails with `sourceNotGranted`. To move the
  document on the page, keep the same `useWebView()` handle.
- It gets no camera, microphone, location, file picker or download, and new windows open in its place.

## Players and documents

`useVideo()` and `useWebView()` return one handle per call site, the same object on every render, so a
handler or a child given it stays equal. Each handle belongs to the component that calls the hook and
shows wherever you pass it: as `player` to each `<video>`, as `webView` to each `<webview>`.

| `useVideo()` | |
| --- | --- |
| state, read in render (a field you read re-renders on its change) | `paused`, `ended`, `buffering`, `seeking`, `loadState`, `currentTime`, `duration`, `live`, `canSeek`, `bufferedAhead`, `videoWidth`, `videoHeight`, `playbackRate`, `volume`, `muted`, `quality`, `qualities`, `error`, `fullscreen` |
| commands, from a handler, each a Promise | `play()`, `pause()`, `seek(seconds)`, `setMuted(muted)`, `setVolume(0–1)`, `setPlaybackRate(0.25–4)`, `setQuality(label)`, `retry()`, `requestFullscreen()`, `exitFullscreen()` |

| `useWebView()` | |
| --- | --- |
| state | `status`, `loading`, `host`, `canGoBack`, `url`, `title`, `error`, `fullscreen` |
| commands | `reload()`, `goBack()`, `requestFullscreen()`, `exitFullscreen()` |

The player and the document live while a `<video>` or `<webview>` showing them is on the page. Moving
one between elements in the same render (an inline card into a sheet) keeps it playing or loaded. When
the last element showing a player leaves, playback stops and the player is released. While the
component that called `useVideo()` is still mounted, a command then rejects with `E_NOT_SUPPORTED`
(reason `videoPlayerMissing`): render a `<video>` with it first. Once that component unmounts, a command
does nothing and rejects with `E_ABORT`, as every hook's method does. A command in render throws
`VIEW_RENDER`.
