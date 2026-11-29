import { cx, type Video, type VideoError, type VideoSourceProps } from '@lingxia/view';
import { VideoControls, type VideoControlsLabels, type VideoSeekMode } from '../VideoControls/VideoControls';
import { videoPlayerRecipe as r } from './VideoPlayer.recipe';
import { dataOf } from '../internal/data';
import { activeCuesAt, cuesForTrack, parseWebVTT, type VideoSubtitleCue, type VideoSubtitleTrack } from './vtt';

export { parseWebVTT, type VideoSubtitleCue, type VideoSubtitleTrack };
export type VideoPlayerVariant = 'overlay' | 'bar';

/** `src` for one file or stream, or `sources`, the same video at several qualities whose labels become the quality menu. */
export type VideoPlayerProps = VideoPlayerOwnProps & VideoSourceProps;

interface VideoPlayerOwnProps {
  /** The `useVideo` player it shows; the page and Logic drive the same one. */
  player: Video;
  /** What the video shows, its accessible name. */
  label: string;
  /** Words for the controls to use instead of Liuli's, which follow the page's language. */
  labels?: Partial<VideoControlsLabels>;
  /** Shown until the first frame, here and full screen. */
  poster?: string;
  /** `overlay` lays the controls over the picture; `bar` puts them in a row under it. @default 'overlay' */
  variant?: VideoPlayerVariant;
  /** Starts playing once it can, muted where the platform requires it. @default false */
  isAutoPlay?: boolean;
  /** Starts again at the end. @default false */
  isLooping?: boolean;
  /** Runs when the video fails; the controls already show the error and Retry. */
  onError?: (error: VideoError) => void;
  /** Controls scrubbing: `'any'`, `'played-only'`, or `'none'`. @default 'any' */
  seekMode?: VideoSeekMode;
  /** Optional upper bound in seconds for scrubbing. */
  maxSeekTime?: number;
  /** Optional maximum playback rate offered in the speed menu. */
  maxRate?: number;
  /** Optional WebVTT or pre-parsed subtitle tracks rendered over the video picture. */
  subtitles?: readonly VideoSubtitleTrack[];
  /** Active subtitle track `id`; `null` hides captions; defaults to the first track when `subtitles` is given. */
  activeSubtitleId?: string | null;
  /** Classes for the frame, such as its aspect ratio or width. */
  className?: string;
  /** On the video; the controls take `<id>-controls`. */
  'data-testid'?: string;
}

/**
 * A video with its controls: the picture, then the bar over it or under it, and full screen as a
 * dialog over the page. The page keeps the player, so Logic can drive it too.
 */
export function VideoPlayer({
  player, label, labels, poster, variant = 'overlay', isAutoPlay = false, isLooping = false, onError, seekMode, maxSeekTime, maxRate,
  subtitles, activeSubtitleId, className, 'data-testid': testId, ...source
}: VideoPlayerProps) {
  const video = (
    <video
      player={player}
      {...source}
      poster={poster}
      autoPlay={isAutoPlay}
      loop={isLooping}
      aria-label={label}
      onError={onError}
      data-testid={testId} {...dataOf(source)}
      className={r.video.base}
    />
  );
  const track = activeSubtitleId === null
    ? undefined
    : activeSubtitleId !== undefined
      ? subtitles?.find(item => item.id === activeSubtitleId)
      : subtitles?.[0];
  const caption = activeCuesAt(cuesForTrack(track), player.currentTime);
  const captions = caption !== '' && (
    <view className={cx(r.captions.base, variant === 'overlay' ? r.captions.overlay : r.captions.bar)}>
      <text role="status" data-testid={testId && `${testId}-captions`} className={r.captionText.base}>{caption}</text>
    </view>
  );
  const controls = <VideoControls player={player} labels={labels} variant={variant} poster={poster} seekMode={seekMode} maxSeekTime={maxSeekTime} maxRate={maxRate} data-testid={testId && `${testId}-controls`} />;
  return variant === 'overlay'
    ? <view className={cx(r.root.variant.overlay, className)}>{video}{captions}{controls}</view>
    : <view className={r.root.variant.bar}><view className={cx(r.frame.base, className)}>{video}{captions}</view>{controls}</view>;
}
