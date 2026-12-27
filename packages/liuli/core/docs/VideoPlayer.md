<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# VideoPlayer

A video with its controls, over the picture or under it, and full screen. Status: preview.

```ts
import { parseWebVTT, VideoPlayer } from '@liulidesign/core/VideoPlayer';
```

VideoPlayer shows a `useVideo` player with its controls: over the picture as a quiet bar that hides on touch while it plays, or as a row under it. Play, seek, mute, speed and quality, captions, and full screen as a dialog over the page that shows the same player again. The page keeps the player, so Logic and the page drive the same video.

## Examples

### Controls over the picture

```tsx
import { useVideo } from '@lingxia/view';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';

const sources = [360, 720, 1080].map(height => ({
  src: `https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/${height}/Big_Buck_Bunny_${height}_10s_1MB.mp4`,
  label: `${height}p`,
}));
const poster = 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg';

/** The picture with its controls over it; the qualities fill the settings menu. */
export function Standard() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" sources={sources} poster={poster} data-testid="standard" />;
}
```

### Controls under the picture

```tsx
import { useVideo } from '@lingxia/view';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';

const sources = [360, 720, 1080].map(height => ({
  src: `https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/${height}/Big_Buck_Bunny_${height}_10s_1MB.mp4`,
  label: `${height}p`,
}));
const poster = 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg';

/** The controls in a row under the picture. */
export function UnderThePicture() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" src={sources[0].src} poster={poster} variant="bar" data-testid="under" />;
}
```

### With captions

```tsx
import { useVideo } from '@lingxia/view';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';

const sources = [360, 720, 1080].map(height => ({
  src: `https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/${height}/Big_Buck_Bunny_${height}_10s_1MB.mp4`,
  label: `${height}p`,
}));
const poster = 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg';
const captions = [{ id: 'en', label: 'English', cues: [{ start: 0, end: 4, text: 'A big rabbit wakes up.' }, { start: 4, end: 10, text: 'Three rodents watch him.' }] }];

/** Captions over the picture, kept above the bar, here and full screen. */
export function Captions() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" src={sources[0].src} poster={poster} subtitles={captions} data-testid="captioned" />;
}
```

### When the source cannot be reached

```tsx
import { useVideo } from '@lingxia/view';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';

/** A source that cannot be reached: the bar says why and offers Retry. */
export function Unreachable() {
  const player = useVideo();
  return <VideoPlayer player={player} label="A clip that is not there" src="https://video.invalid/clip.mp4" variant="bar" data-testid="unreachable" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `player` (required) | `Video` |  | The `useVideo` player it shows; the page and Logic drive the same one. |
| `label` (required) | `string` |  | What the video shows, its accessible name. |
| `playLabel` | `string` |  | The play button. Defaults to "Play" in the page's language. |
| `pauseLabel` | `string` |  | The pause button. Defaults to "Pause" in the page's language. |
| `replayLabel` | `string` |  | The button that plays an ended video again. Defaults to "Replay" in the page's language. |
| `muteLabel` | `string` |  | The mute button. Defaults to "Mute" in the page's language. |
| `unmuteLabel` | `string` |  | The unmute button. Defaults to "Unmute" in the page's language. |
| `seekLabel` | `string` |  | The scrubber. Defaults to "Seek" in the page's language. |
| `fullscreenLabel` | `string` |  | The full-screen button. Defaults to "Full screen" in the page's language. |
| `exitFullscreenLabel` | `string` |  | The button that leaves full screen. Defaults to "Exit full screen" in the page's language. |
| `settingsLabel` | `string` |  | The settings button. Defaults to "Playback settings" in the page's language. |
| `rateLabel` | `string` |  | The speed menu's heading. Defaults to "Playback speed" in the page's language. |
| `qualityLabel` | `string` |  | The quality menu's heading. Defaults to "Quality" in the page's language. |
| `autoLabel` | `string` |  | The quality choice that follows the connection. Defaults to "Auto" in the page's language. |
| `liveLabel` | `string` |  | The badge on a live stream. Defaults to "Live" in the page's language. |
| `loadingLabel` | `string` |  | Spoken while the video loads. Defaults to "Loading" in the page's language. |
| `failedLabel` | `string` |  | Shown when the video cannot play. Defaults to "This video cannot play right now" in the page's language. |
| `retryLabel` | `string` |  | The button that tries a failed video again. Defaults to "Retry" in the page's language. |
| `showControlsLabel` | `string` |  | On touch, the picture's name while the bar is hidden. Defaults to "Show controls" in the page's language. |
| `hideControlsLabel` | `string` |  | On touch, the picture's name while the bar shows. Defaults to "Hide controls" in the page's language. |
| `poster` | `string` |  | Shown until the first frame, here and full screen. |
| `variant` | `VideoPlayerVariant` | `'overlay'` | `overlay` lays the controls over the picture; `bar` puts them in a row under it. |
| `autoPlay` | `boolean` | `false` | Starts playing once it can, muted where the platform requires it. |
| `loop` | `boolean` | `false` | Starts again at the end. |
| `muted` | `boolean` | `false` | Starts without sound; the mute button turns it on. |
| `seekMode` | `VideoSeekMode` | `'any'` | Scrubbing: anywhere, only back to where it has played, not at all, or up to a second, `{ upTo: 30 }`. |
| `maxRate` | `number` |  | The fastest speed the settings offer, such as `1.5`. |
| `subtitles` | `readonly VideoSubtitleTrack[]` |  | WebVTT or parsed caption tracks, shown over the picture here and full screen. |
| `activeSubtitleId` | `string \| null` | `the first track` | The shown track's `id`; `null` hides captions. |
| `id` | `string` |  | The `<video>`'s element id. |
| `className` | `string` |  | Classes for the frame, such as its aspect ratio or width. |
| `data-testid` | `string` |  | On the video; the controls take `<id>-controls`, full screen `<id>-controls-fullscreen-view`. |
| `src` | `string` |  |  |
| `sources` | `readonly VideoSource[]` |  |  |
| `onLoadedMetadata` | `((event: LoadedMetadataEvent) => void)` |  | Called once per source when its length is known or the player identifies a live stream, and again after `retry()`. Before the first picture, `videoWidth` and `videoHeight` are both 0. |
| `onPlay` | `((event: VideoEvent) => void)` |  | Called when playback is asked to start. |
| `onPlaying` | `((event: VideoEvent) => void)` |  | Called when frames start moving, after a start or a stall. |
| `onPause` | `((event: VideoPauseEvent) => void)` |  | Called when playback pauses, with why. |
| `onWaiting` | `((event: VideoEvent) => void)` |  | Called when playback stalls for data. |
| `onSeeked` | `((event: VideoTimeEvent) => void)` |  | Called once for each seek the page or the person asked for, when it has landed, with that place. Not for a seek a later one overtook or one that failed, nor when `loop` or `play()` starts an ended video over. |
| `onTimeUpdate` | `((event: VideoTimeEvent) => void)` |  | Called as the playback time moves, a few times a second. Also right before each `onSeeked`, and not while a seek is on its way. |
| `onEnded` | `((event: VideoEvent) => void)` |  | Called when playback reaches the end, also by a seek; not with `loop`. |
| `onError` | `((event: VideoErrorEvent) => void)` |  | Called when the video fails to load or play. |
| `onRateChange` | `((event: RateChangeEvent) => void)` |  | Called when the playback speed changes. |
| `onVolumeChange` | `((event: VolumeChangeEvent) => void)` |  | Called when the volume or mute changes. |
| `onQualityChange` | `((event: VideoQualityChangeEvent) => void)` |  | Called when a new quality is on screen. |
| `onFullscreenChange` | `((event: FullscreenChangeEvent) => void)` |  | Called when it enters or leaves full screen. |

- `src` | `sources`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| video | `<video>` | yes | The picture, backed in black where it leaves room. |
| captions | `<view>` | no | The current caption on a dark plate, above the bar. |
| surface | `<button>` | yes | The picture under the bar. On touch a tap shows or hides the bar, a double tap on the left or right half skips 10 s back or on, and a hold plays at 2x until release; with a mouse a click plays or pauses. |
| boost | `<?>` | no | The fast rate, at the top while a hold lasts. |
| bar | `<view>` | yes | Media glass at the bottom edge: the scrubber line, then play and the time, then settings, mute and full screen. Under the picture, one row: play, the slider, the time, settings, mute and full screen. |
| scrubber | `<slider>` | no | A slider whose touch box grows up into the picture; it thickens and shows its thumb while pressed. Absent for live streams. |
| center | `<view>` | no | A large play before the first play, a ring from a play tap until the player answers and while loading, or the error with Retry. |
| menu | `<view>` | no | Speed and quality, a row of chips each, in the bar's place while open. |
| fullscreen | `<dialog>` | no | A dialog showing the player again, full window, with its captions, the same controls and a way out. |

## What an app may override

- `className`: Classes for the frame, such as its aspect ratio or width.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--radius-container`, `--radius-segment`.
- Color roles it paints with, set by the theme: `media`, `on-media`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from mute and full screen); expanded (from the settings menu); busy (from play while the player loads).
- Arrow keys on the scrubber: seek by 0.1 s steps.
- Escape: leaves full screen.
- The video is named by `label`; every control is named by `labels`.
- The scrubber reads its position as "m:ss / m:ss" and runs left to right in every language.
- Over the picture the accent is not used: progress, the chosen chip and LIVE paint in the media roles.
- Faded controls stay in the tree, so a screen reader reaches every one of them.
- On touch the picture is a button named "Show controls" or "Hide controls", for a keyboard; the double tap and the hold are shortcuts for the scrubber and the speed menu.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| icons and time | `on-media` on `media` | 4.5:1 | 7.94:1 | 7.94:1 |
| progress line | `on-media` on `media` | 3:1 | 7.94:1 | 7.94:1 |
| progress against the unplayed track | `on-media` on `on-media/20` over `media` | 3:1 | 4.68:1 | 4.68:1 |
| chosen speed or quality | `media` on `on-media` | 4.5:1 | 7.94:1 | 7.94:1 |
| speed or quality under the picture | `text` on `text/8` over `surface` | 4.5:1 | 13.91:1 | 11.29:1 |
| chosen speed or quality under the picture | `on-accent-solid` on `accent-solid` | 4.5:1 | 5.62:1 | 4.80:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Give it a poster, so the box is never blank before the first frame.
- Do: Pass `sources` when the video comes at several qualities.
- Do: Pass every label in the page's language.
- Don't: Start a video with sound on its own; pair `autoPlay` with `muted`, or use it only for silent clips.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Hiding the bar when a mouse leaves the picture. | pointer enter and leave on components | with a mouse the bar stays up. |

Related: Slider, Lightbox.
