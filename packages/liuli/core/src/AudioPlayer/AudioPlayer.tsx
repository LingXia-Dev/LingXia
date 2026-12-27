import { cx, useLocal, type VectorPath } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { runAction } from '../internal/action';
import { SpinnerMark } from '../internal/spinner';
import { audioPlayerRecipe as r } from './AudioPlayer.recipe';

/** One track, as `lx.audio`'s queue items carry it. */
export interface AudioTrack {
  id?: string;
  title?: string;
  artist?: string;
  album?: string;
  /** Cover image: an `http(s)` URL or `lx://` path. */
  artwork?: string;
}

export type AudioPlayerPlayback = 'idle' | 'loading' | 'paused' | 'playing' | 'stopped' | 'ended' | 'failed' | 'disposed';
export type AudioPlayerRepeat = 'off' | 'one' | 'all';

/** What the player draws: the fields of `lx.audio`'s `AudioPlayerState` it reads, so `player.state` passes as is. */
export interface AudioPlayerStatus {
  playback: AudioPlayerPlayback;
  /** @default false */
  buffering?: boolean;
  /** @default false */
  seeking?: boolean;
  positionMs: number;
  /** `null` while unknown or live. */
  durationMs: number | null;
  bufferedMs?: number;
  queue?: readonly AudioTrack[];
  index?: number | null;
  item?: AudioTrack | null;
  playbackRate?: number;
  repeat?: AudioPlayerRepeat;
  error?: { message?: string } | null;
}

/** A named point in the track: a podcast's segment, an audiobook's chapter. */
export interface AudioChapter {
  title: string;
  startMs: number;
}

/** `full` is a now-playing card; `compact` a one-line bar, for a voice message or a mini player. */
export type AudioPlayerVariant = 'full' | 'compact';

export interface AudioPlayerProps {
  /** The player's state, from Logic: `lx.audio` plays, the page draws. */
  state: AudioPlayerStatus;
  /** Names the player when the track has no title. */
  label: string;
  onPlay: () => void;
  onPause: () => void;
  /** Seeks to a position in milliseconds; without it the scrubber only shows progress. A returned promise that rejects lets go of the dragged position. */
  seekAction?: (positionMs: number) => void | Promise<unknown>;
  /** Shows Previous. */
  onPrevious?: () => void;
  /** Shows Next; it is disabled at the end of a list that does not repeat. */
  onNext?: () => void;
  /** Makes the list's rows play their track; shows the list when the queue has more than one. */
  onSkipTo?: (index: number) => void;
  /** Shows the speed, which steps through `rates`. */
  onRateChange?: (rate: number) => void;
  /** @default [1, 1.25, 1.5, 2] */
  rates?: readonly number[];
  /** Shows Repeat, which steps off, all, one. */
  onRepeatChange?: (repeat: AudioPlayerRepeat) => void;
  /** Shown under the scrubber as a list; the one playing is named under the title. @default [] */
  chapters?: readonly AudioChapter[];
  /** Shows Retry beside a failure. */
  onRetry?: () => void;
  /** @default 'full' */
  variant?: AudioPlayerVariant;
  className?: string;
  /** On the card; parts are `<id>-play`, `-scrub`, `-previous`, `-next`, `-rate`, `-repeat`, `-chapter-<n>`, `-track-<n>`, `-failure`, `-retry`. */
  'data-testid'?: string;
}

const box = [0, 0, 24, 24] as const;
const W = 1.75;
const solid = (d: string): VectorPath => ({ d, fill: 'currentColor', stroke: 'currentColor', strokeWidth: W, strokeLinejoin: 'round', strokeLinecap: 'round' });
const line = (d: string): VectorPath => ({ d, fill: 'none', stroke: 'currentColor', strokeWidth: W, strokeLinejoin: 'round', strokeLinecap: 'round' });
const repeatLoop = 'M16.5 4.5L19 7l-2.5 2.5M19 7H8.5A3.5 3.5 0 0 0 5 10.5v.75M7.5 19.5L5 17l2.5-2.5M5 17h10.5a3.5 3.5 0 0 0 3.5-3.5v-.75';
const icons = {
  play: [solid('M8.25 5.9v12.2a.75.75 0 0 0 1.14.64l9.6-6.1a.75.75 0 0 0 0-1.28l-9.6-6.1a.75.75 0 0 0-1.14.64z')],
  pause: [solid('M7.75 5.75h2.5v12.5h-2.5zM13.75 5.75h2.5v12.5h-2.5z')],
  replay: [line('M5.5 12a6.5 6.5 0 1 0 1.9-4.6M5.5 4.9v3.35h3.35')],
  previous: [solid('M11.5 7.4v9.2L4.75 12zM19.25 7.4v9.2L12.5 12z')],
  next: [solid('M12.5 7.4v9.2l6.75-4.6zM4.75 7.4v9.2l6.75-4.6z')],
  repeat: [line(repeatLoop)],
  repeatOne: [line(repeatLoop), solid('M11.25 10.6l1.25-.85v4.5')],
  note: [line('M9 17.5a2.5 2.5 0 1 1-2.5-2.5H9V6.5l9.5-2v10.75a2.5 2.5 0 1 1-2.5-2.5h2.5')],
} satisfies Record<string, VectorPath[]>;
type Icon = keyof typeof icons;

/** `m:ss`, or `h:mm:ss` from an hour; the digits read the same in every language. */
function clock(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(s / 60);
  const two = (n: number) => String(n).padStart(2, '0');
  return m >= 60 ? `${Math.floor(m / 60)}:${two(m % 60)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

// A dragged position shows until the player's own is this near it.
const reachedMs = 1000;

/**
 * Draws an `lx.audio` player from its state: artwork, the track's names, a scrubber that holds a dragged
 * position until the player reaches it, the transport, speed, repeat, chapters and the list. It plays
 * nothing itself: Logic owns the player, and each control calls back.
 */
export function AudioPlayer({
  state, label, onPlay, onPause, seekAction, onPrevious, onNext, onSkipTo, onRateChange, rates = [1, 1.25, 1.5, 2], onRepeatChange,
  chapters = [], onRetry, variant = 'full', className, 'data-testid': testId,
}: AudioPlayerProps) {
  const id = (part: string) => testId && `${testId}-${part}`;
  const held = useLocal<number | null>(null);
  const down = useLocal(false);
  const { playback, positionMs, durationMs, buffering = false, seeking = false, queue = [], index = null, playbackRate = 1, repeat = 'off', error } = state;
  const item = state.item ?? (index !== null ? queue[index] : undefined) ?? null;
  const known = typeof durationMs === 'number' && durationMs > 0;
  const live = durationMs === null && (playback === 'playing' || playback === 'paused');
  const hold = held.value;
  const holding = down.value || (hold !== null && (seeking || Math.abs(positionMs - hold) > reachedMs));
  const at = known ? Math.min(holding && hold !== null ? hold : positionMs, durationMs) : 0;
  const ended = playback === 'ended';
  const playing = playback === 'playing' || playback === 'loading';
  const busy = playback === 'loading' || (playing && buffering);
  const failed = playback === 'failed' || !!error;
  const full = variant === 'full';
  const title = item?.title || label;
  const subtitle = [item?.artist, item?.album].filter(Boolean).join(' · ');
  const current = chapters.reduce<number>((found, chapter, at) => (chapter.startMs <= positionMs ? at : found), -1);
  const isLast = index !== null && index >= queue.length - 1 && repeat !== 'all';

  const seek = (value: number) => {
    if (!seekAction) return;
    held.set(value);
    runAction(seekAction, Math.round(value))?.catch(() => held.set(null));
  };
  const glyph = (icon: Icon, className: string) => <vector aria-hidden paths={icons[icon]} viewBox={box} className={className} />;
  const button = (part: string, name: string, icon: Icon, onClick: () => void, extra: Record<string, unknown> = {}) => (
    <button data-testid={id(part)} aria-label={name} onClick={onClick} {...extra} className={cx(r.button.base, r.button.variant[variant])}>
      {glyph(icon, r.glyph.variant[variant])}
    </button>
  );
  const playName = ended ? liuliText('@liuli.video.replay') : playing ? liuliText('@liuli.video.pause') : liuliText('@liuli.video.play');
  const play = (
    <button data-testid={id('play')} aria-label={playName} aria-busy={busy} onClick={() => (playing ? onPause() : onPlay())}
      className={cx(r.play.base, r.play.variant[variant])}>
      {busy
        ? <SpinnerMark className={cx(r.spinner.base, r.spinner.variant[variant])} ring={full ? 'on-accent-solid/30' : undefined} />
        : glyph(ended ? 'replay' : playing ? 'pause' : 'play', r.playGlyph.variant[variant])}
    </button>
  );
  const artwork = (
    <view aria-hidden className={cx(r.artwork.base, r.artwork.variant[variant])}>
      {item?.artwork ? <image src={item.artwork} alt="" className={r.image.base} /> : glyph('note', r.note.variant[variant])}
    </view>
  );
  const heading = (
    <view className={cx(r.heading.base, r.heading.variant[variant])}>
      <text className={cx(r.title.base, r.title.variant[variant])}>{title}</text>
      {subtitle && <text className={cx(r.subtitle.base, r.subtitle.variant[variant])}>{subtitle}</text>}
      {full && current >= 0 && <text className={r.chapter.base}>{chapters[current].title}</text>}
      {!full && known && <text className={r.time.base}>{`${clock(at)} / ${clock(durationMs)}`}</text>}
    </view>
  );
  const failure = failed && (
    <view role="alert" data-testid={id('failure')} className={r.failure.base}>
      <text className={r.failureText.base}>{error?.message || liuliText('@liuli.audio.failed')}</text>
      {onRetry && <button data-testid={id('retry')} onClick={onRetry}><text className={r.chapter.base}>{liuliText('@liuli.video.retry')}</text></button>}
    </view>
  );

  if (!full) {
    return (
      <view role="group" aria-label={label} data-testid={testId} className={cx(r.root.base, r.root.variant.compact, className)}>
        {artwork}
        {heading}
        <view className={cx(r.transport.base, r.transport.variant.compact)}>
          {play}
          {onNext && button('next', liuliText('@liuli.audio.next'), 'next', onNext, { disabled: isLast })}
        </view>
      </view>
    );
  }

  const valueText = `${clock(at)} / ${known ? clock(durationMs) : '--:--'}`;
  const repeatName = repeat === 'all' ? liuliText('@liuli.audio.repeatAll') : repeat === 'one' ? liuliText('@liuli.audio.repeatOne') : liuliText('@liuli.audio.repeat');
  const nextRepeat = ({ off: 'all', all: 'one', one: 'off' } as const)[repeat];
  const nextRate = rates[(rates.indexOf(playbackRate) + 1) % rates.length] ?? rates[0];
  return (
    <view role="group" aria-label={label} data-testid={testId} className={cx(r.root.base, r.root.variant.full, className)}>
      {artwork}
      {heading}
      {failure}
      {live ? <text className={r.chapter.base}>{liuliText('@liuli.video.live')}</text> : (
        <view>
          <slider data-testid={id('scrub')} aria-label={liuliText('@liuli.video.seek')} aria-valuetext={valueText}
            min={0} max={known ? durationMs : 1} step={known ? Math.min(1000, durationMs) : 1} value={at} disabled={!known || !seekAction} onChange={seek}
            // A new press starts from where the player is, not from an earlier drag's value.
            onPressChange={({ pressed }: { pressed: boolean }) => { if (pressed) held.set(null); down.set(pressed); }}
            bufferedValue={known ? Math.min(durationMs, state.bufferedMs ?? 0) : 0}
            // A media timeline runs left to right in every language.
            dir="ltr" className={r.scrubber.base} />
          <view aria-hidden dir="ltr" className={r.times.base}>
            <text className={r.time.base}>{clock(at)}</text>
            <text className={r.time.base}>{known ? `-${clock(durationMs - at)}` : '--:--'}</text>
          </view>
        </view>
      )}
      <view className={cx(r.transport.base, r.transport.variant.full)}>
        {onPrevious && button('previous', liuliText('@liuli.audio.previous'), 'previous', onPrevious)}
        {play}
        {onNext && button('next', liuliText('@liuli.audio.next'), 'next', onNext, { disabled: isLast })}
      </view>
      {(onRateChange || onRepeatChange) && (
        <view className={r.extras.base}>
          {onRateChange ? (
            <button data-testid={id('rate')} aria-label={`${liuliText('@liuli.video.rate')}, ${playbackRate}×`} onClick={() => onRateChange(nextRate)}
              className={cx(r.chip.base, playbackRate !== 1 ? r.chip.on : r.chip.off)}>
              <text className={r.chipText.base}>{`${playbackRate}×`}</text>
            </button>
          ) : <view />}
          {onRepeatChange && (
            <button data-testid={id('repeat')} aria-label={repeatName} aria-pressed={repeat !== 'off'} onClick={() => onRepeatChange(nextRepeat)}
              className={cx(r.chip.base, repeat !== 'off' ? r.chip.on : r.chip.off)}>
              {glyph(repeat === 'one' ? 'repeatOne' : 'repeat', r.chipGlyph.base)}
            </button>
          )}
        </view>
      )}
      {chapters.length > 0 && (
        <view className={r.section.base}>
          <text role="heading" aria-level={3} className={r.sectionTitle.base}>{liuliText('@liuli.audio.chapters')}</text>
          <view role="list" className={r.list.base}>
            {chapters.map((chapter, at) => (
              <view key={`${chapter.startMs}`} role="listitem">
                <button data-testid={id(`chapter-${at}`)} aria-current={at === current || undefined} disabled={!seekAction} onClick={() => seek(chapter.startMs)}
                  className={cx(r.row.base, at === current ? r.row.on : r.row.off)}>
                  <text className={cx(r.rowWords.base, r.rowTitle.base, at === current ? r.rowTitle.on : r.rowTitle.off)}>{chapter.title}</text>
                  <text className={r.rowTime.base}>{clock(chapter.startMs)}</text>
                </button>
              </view>
            ))}
          </view>
        </view>
      )}
      {onSkipTo && queue.length > 1 && (
        <view className={r.section.base}>
          <text role="heading" aria-level={3} className={r.sectionTitle.base}>{liuliText('@liuli.audio.queue')}</text>
          <view role="list" className={r.list.base}>
            {queue.map((track, at) => (
              <view key={track.id ?? `${at}`} role="listitem">
                <button data-testid={id(`track-${at}`)} aria-current={at === index || undefined} onClick={() => onSkipTo(at)}
                  className={cx(r.row.base, at === index ? r.row.on : r.row.off)}>
                  <view className={r.rowWords.base}>
                    <text className={cx(r.rowTitle.base, at === index ? r.rowTitle.on : r.rowTitle.off)}>{track.title || `${at + 1}`}</text>
                    {track.artist && <text className={r.rowDetail.base}>{track.artist}</text>}
                  </view>
                </button>
              </view>
            ))}
          </view>
        </view>
      )}
    </view>
  );
}
