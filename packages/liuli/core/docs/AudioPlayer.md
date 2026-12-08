<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# AudioPlayer

Draws an lx.audio player: artwork, the scrubber, the transport, speed, repeat, chapters and the list. Status: preview.

```ts
import { AudioPlayer } from '@liulidesign/core/AudioPlayer';
```

AudioPlayer draws a player that Logic owns: `lx.audio` plays, Logic copies `player.state` to the page, and each control calls back. `full` is a now-playing card with chapters and the list; `compact` is one line, for a voice message or a mini player. It plays nothing by itself.

## Examples

### Real music from lx.audio: three public-domain piano pieces

```tsx
import { useView, type View } from '@lingxia/view';
import { AudioPlayer, type AudioPlayerStatus } from '@liulidesign/core/AudioPlayer';

type Playing = {
  audioPlay(): Promise<void>; audioPause(): Promise<void>; audioSeek(p: { positionMs: number }): Promise<void>;
  audioNext(): Promise<void>; audioPrevious(): Promise<void>; audioSkipTo(p: { index: number }): Promise<void>;
  audioRate(p: { rate: number }): Promise<void>; audioRepeat(p: { mode: 'off' | 'one' | 'all' }): Promise<void>;
};
const idle: AudioPlayerStatus = { playback: 'idle', positionMs: 0, durationMs: null };

/** Real music: the gallery's Logic plays three public-domain piano pieces with `lx.audio`, and the page follows `player.state`. */
export function Playing() {
  const { data, actions } = useView() as View<Playing, { audio?: AudioPlayerStatus }>;
  return (
    <AudioPlayer
      label="Three piano pieces"
      state={data.audio ?? idle}
      onPlay={() => actions.audioPlay()}
      onPause={() => actions.audioPause()}
      seekAction={positionMs => actions.audioSeek({ positionMs })}
      onPrevious={() => actions.audioPrevious()}
      onNext={() => actions.audioNext()}
      onSkipTo={index => actions.audioSkipTo({ index })}
      onRateChange={rate => actions.audioRate({ rate })}
      onRepeatChange={mode => actions.audioRepeat({ mode })}
      data-testid="playing"
    />
  );
}
```

### A podcast with chapters and the next episodes

```tsx
import { useLocal } from '@lingxia/view';
import { AudioPlayer, type AudioPlayerStatus, type AudioTrack } from '@liulidesign/core/AudioPlayer';

const episodes: AudioTrack[] = [
  { id: 'e12', title: 'Designing for small screens', artist: 'The Interface Hour', album: 'Episode 12' },
  { id: 'e11', title: 'A week without notifications', artist: 'The Interface Hour', album: 'Episode 11' },
  { id: 'e10', title: 'Reading on the move', artist: 'The Interface Hour', album: 'Episode 10' },
];
const chapters = [
  { title: 'Introduction', startMs: 0 },
  { title: 'Thumbs and reach', startMs: 312_000 },
  { title: 'Type that holds up', startMs: 1_085_000 },
  { title: 'Questions from listeners', startMs: 2_140_000 },
];
const start: AudioPlayerStatus = {
  playback: 'paused', positionMs: 1_204_000, durationMs: 2_712_000, bufferedMs: 1_620_000,
  queue: episodes, index: 0, playbackRate: 1, repeat: 'off',
};

/** A podcast with chapters and the next episodes: the page draws the state and calls back for each control. */
export function Podcast() {
  const state = useLocal<AudioPlayerStatus>(start);
  const set = (change: Partial<AudioPlayerStatus>) => state.set({ ...state.value, ...change });
  return (
    <AudioPlayer
      label="Podcast player"
      state={state.value}
      chapters={chapters}
      onPlay={() => set({ playback: 'playing' })}
      onPause={() => set({ playback: 'paused' })}
      seekAction={positionMs => set({ positionMs })}
      onPrevious={() => set({ positionMs: 0 })}
      onNext={() => set({ index: Math.min(episodes.length - 1, (state.value.index ?? 0) + 1), positionMs: 0 })}
      onSkipTo={index => set({ index, positionMs: 0 })}
      onRateChange={playbackRate => set({ playbackRate })}
      onRepeatChange={repeat => set({ repeat })}
      data-testid="podcast"
    />
  );
}
```

### A voice message on one line

```tsx
import { useLocal } from '@lingxia/view';
import { AudioPlayer, type AudioPlayerStatus } from '@liulidesign/core/AudioPlayer';

/** A voice message in a conversation: one line, play and the time. */
export function VoiceMessage() {
  const state = useLocal<AudioPlayerStatus>({ playback: 'paused', positionMs: 0, durationMs: 42_000, item: { title: 'Voice message', artist: 'Alex' } });
  const set = (change: Partial<AudioPlayerStatus>) => state.set({ ...state.value, ...change });
  return (
    <AudioPlayer variant="compact" label="Voice message from Alex" state={state.value}
      onPlay={() => set({ playback: 'playing' })} onPause={() => set({ playback: 'paused' })} data-testid="voice" />
  );
}
```

### A track that failed to load

```tsx
import { AudioPlayer, type AudioPlayerStatus } from '@liulidesign/core/AudioPlayer';

const start: AudioPlayerStatus = {
  playback: 'paused', positionMs: 1_204_000, durationMs: 2_712_000, bufferedMs: 1_620_000,
  queue: episodes, index: 0, playbackRate: 1, repeat: 'off',
};

/** A failed load: the reason, and Retry. */
export function Failed() {
  return (
    <AudioPlayer label="Podcast player" state={{ ...start, playback: 'failed', error: null }}
      onPlay={() => undefined} onPause={() => undefined} onRetry={() => undefined} data-testid="failed" />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `state` (required) | `AudioPlayerStatus` |  | The player's state, from Logic: `lx.audio` plays, the page draws. |
| `label` (required) | `string` |  | Names the player when the track has no title. |
| `onPlay` (required) | `() => void` |  |  |
| `onPause` (required) | `() => void` |  |  |
| `seekAction` | `((positionMs: number) => void \| Promise<unknown>)` |  | Seeks to a position in milliseconds; without it the scrubber only shows progress. A returned promise that rejects lets go of the dragged position. |
| `onPrevious` | `(() => void)` |  | Shows Previous. |
| `onNext` | `(() => void)` |  | Shows Next; it is disabled at the end of a list that does not repeat. |
| `onSkipTo` | `((index: number) => void)` |  | Makes the list's rows play their track; shows the list when the queue has more than one. |
| `onRateChange` | `((rate: number) => void)` |  | Shows the speed, which steps through `rates`. |
| `rates` | `readonly number[]` | `[1, 1.25, 1.5, 2]` |  |
| `onRepeatChange` | `((mode: "off" \| "one" \| "all") => void)` |  | Shows Repeat, which steps off, all, one. |
| `chapters` | `readonly AudioChapter[]` | `[]` | Shown under the scrubber as a list; the one playing is named under the title. |
| `onRetry` | `(() => void)` |  | Shows Retry beside a failure. |
| `variant` | `AudioPlayerVariant` | `'full'` |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the card; parts are `<id>-play`, `-scrub`, `-previous`, `-next`, `-rate`, `-repeat`, `-chapter-<n>`, `-track-<n>`, `-retry`. |

## AudioPlayerStatus props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `playback` (required) | `"disposed" \| "ended" \| "failed" \| "idle" \| "loading" \| "paused" \| "playing" \| "stopped"` |  |  |
| `buffering` | `boolean` |  |  |
| `seeking` | `boolean` |  |  |
| `positionMs` (required) | `number` |  |  |
| `durationMs` (required) | `number \| null` |  | `null` while unknown or live. |
| `bufferedMs` | `number` |  |  |
| `queue` | `readonly AudioTrack[]` |  |  |
| `index` | `number \| null` |  |  |
| `item` | `AudioTrack \| null` |  |  |
| `playbackRate` | `number` |  |  |
| `repeat` | `"all" \| "off" \| "one"` |  |  |
| `error` | `{ message?: string \| undefined; } \| null` |  |  |

## AudioTrack props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` | `string` |  |  |
| `title` | `string` |  |  |
| `artist` | `string` |  |  |
| `album` | `string` |  |  |
| `artwork` | `string` |  | Cover image: an `http(s)` URL or `lx://` path. |

## AudioChapter props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` (required) | `string` |  |  |
| `startMs` (required) | `number` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| artwork | `<view>` | yes | The track's cover, or a note on the accent tint; hidden from assistive tech. |
| heading | `<view>` | yes | The title, the artist and album, and the chapter playing. |
| scrubber | `<slider>` | no | A slider that holds a dragged position until the player reaches it, with the time played and the time left under it. |
| transport | `<view>` | yes | Previous, play or pause (a ring while loading), and Next. |
| extras | `<view>` | no | Speed, stepping through `rates`, and Repeat, stepping off, all, one. |
| list | `<view>` | no | Chapters, each seeking to its start, and the tracks, each playing its own. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `audioPlayerRecipe` from `@liulidesign/core/AudioPlayer/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-md`, `--text-caption`, `--text-footnote`, `--text-body`, `--text-title`, `--shadow-contact`, `--shadow-control-solid`, `--shadow-raised`, `--radius-control`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-solid`, `accent-solid-hover`, `accent-solid-pressed`, `danger`, `focus`, `knob`, `line`, `line-strong`, `on-accent-solid`, `surface`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: busy (from play while the player loads or buffers); pressed (from Repeat while on).
- Arrow keys on the scrubber: Seeks a second at a time.
- The chapter and the track playing are read as current.
- The scrubber reads its position as "m:ss / m:ss" and runs left to right in every language.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| play glyph | `on-accent-solid` on `accent-solid` | 4.5:1 | 5.62:1 | 4.80:1 |
| times | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Pass `player.state` from Logic as is, and call the player from each callback.
- Do: Use `compact` for a voice message in a conversation.
- Don't: Play audio from the page; the page has no player of its own.

Related: VideoPlayer, Slider.
