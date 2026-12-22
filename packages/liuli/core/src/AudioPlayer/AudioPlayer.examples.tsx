import { useLocal, useView, type View } from '@lingxia/view';
import { AudioPlayer, type AudioPlayerStatus, type AudioTrack } from './AudioPlayer';

// In an app this state is `lx.audio`'s `player.state`, copied to the page by Logic; here the page holds it.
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
      onRepeatChange={repeat => actions.audioRepeat({ mode: repeat })}
      data-testid="playing"
    />
  );
}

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

/** A voice message in a conversation: one line, play and the time. */
export function VoiceMessage() {
  const state = useLocal<AudioPlayerStatus>({ playback: 'paused', positionMs: 0, durationMs: 42_000, item: { title: 'Voice message', artist: 'Alex' } });
  const set = (change: Partial<AudioPlayerStatus>) => state.set({ ...state.value, ...change });
  return (
    <AudioPlayer variant="compact" label="Voice message from Alex" state={state.value}
      onPlay={() => set({ playback: 'playing' })} onPause={() => set({ playback: 'paused' })} data-testid="voice" />
  );
}

/** A failed load: the reason, and Retry. */
export function Failed() {
  return (
    <AudioPlayer label="Podcast player" state={{ ...start, playback: 'failed', error: null }}
      onPlay={() => undefined} onPause={() => undefined} onRetry={() => undefined} data-testid="failed" />
  );
}

export function Specimen() {
  return (
    <AudioPlayer variant="compact" label="Podcast player" state={{ ...start, item: episodes[0] }}
      onPlay={() => undefined} onPause={() => undefined} onNext={() => undefined} />
  );
}
