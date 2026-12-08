import { cx, useContext, useRef, type Video, type VideoPauseEvent, type VideoProps, type VideoSourceProps, type TimeStamped } from '@lingxia/view';
import { ParkedContext } from '../internal/parked';
import { Controls, videoLabels } from './controls';
import { videoControlsRecipe as c } from './controls.recipe';
import { videoPlayerRecipe as r } from './VideoPlayer.recipe';
import { activeCuesAt, cuesForTrack, parseWebVTT, type VideoSubtitleCue, type VideoSubtitleTrack } from './vtt';

export { parseWebVTT, type VideoSubtitleCue, type VideoSubtitleTrack };
export type VideoPlayerVariant = 'overlay' | 'bar';
/** Scrubbing: anywhere, only back to where it has played, not at all, or up to a second. */
export type VideoSeekMode = 'any' | 'played-only' | 'none' | { upTo: number };

/** The `<video>`'s events, such as `onTimeUpdate` or `onEnded`, pass through to it. */
type VideoEvents = Pick<VideoProps, 'onLoadedMetadata' | 'onPlay' | 'onPlaying' | 'onPause' | 'onWaiting' | 'onSeeked' | 'onTimeUpdate' | 'onEnded'
  | 'onError' | 'onRateChange' | 'onVolumeChange' | 'onQualityChange' | 'onFullscreenChange'>;

/** `src` for one file or stream, or `sources`, the same video at several qualities whose labels become the quality menu. */
export type VideoPlayerProps = VideoPlayerOwnProps & VideoSourceProps & VideoEvents;

interface VideoPlayerOwnProps {
  /** The `useVideo` player it shows; the page and Logic drive the same one. */
  player: Video;
  /** What the video shows, its accessible name. */
  label: string;
  /** The play button. Defaults to "Play" in the page's language. */
  playLabel?: string;
  /** The pause button. Defaults to "Pause" in the page's language. */
  pauseLabel?: string;
  /** The button that plays an ended video again. Defaults to "Replay" in the page's language. */
  replayLabel?: string;
  /** The mute button. Defaults to "Mute" in the page's language. */
  muteLabel?: string;
  /** The unmute button. Defaults to "Unmute" in the page's language. */
  unmuteLabel?: string;
  /** The scrubber. Defaults to "Seek" in the page's language. */
  seekLabel?: string;
  /** The full-screen button. Defaults to "Full screen" in the page's language. */
  fullscreenLabel?: string;
  /** The button that leaves full screen. Defaults to "Exit full screen" in the page's language. */
  exitFullscreenLabel?: string;
  /** The settings button. Defaults to "Playback settings" in the page's language. */
  settingsLabel?: string;
  /** The speed menu's heading. Defaults to "Playback speed" in the page's language. */
  rateLabel?: string;
  /** The quality menu's heading. Defaults to "Quality" in the page's language. */
  qualityLabel?: string;
  /** The quality choice that follows the connection. Defaults to "Auto" in the page's language. */
  autoLabel?: string;
  /** The badge on a live stream. Defaults to "Live" in the page's language. */
  liveLabel?: string;
  /** Spoken while the video loads. Defaults to "Loading" in the page's language. */
  loadingLabel?: string;
  /** Shown when the video cannot play. Defaults to "This video cannot play right now" in the page's language. */
  failedLabel?: string;
  /** The button that tries a failed video again. Defaults to "Retry" in the page's language. */
  retryLabel?: string;
  /** On touch, the picture's name while the bar is hidden. Defaults to "Show controls" in the page's language. */
  showControlsLabel?: string;
  /** On touch, the picture's name while the bar shows. Defaults to "Hide controls" in the page's language. */
  hideControlsLabel?: string;
  /** Shown until the first frame, here and full screen. */
  poster?: string;
  /** `overlay` lays the controls over the picture; `bar` puts them in a row under it. @default 'overlay' */
  variant?: VideoPlayerVariant;
  /** Starts playing once it can, muted where the platform requires it. @default false */
  isAutoPlay?: boolean;
  /** Starts again at the end. @default false */
  isLooping?: boolean;
  /** Starts without sound; the mute button turns it on. @default false */
  isMuted?: boolean;
  /** Scrubbing: anywhere, only back to where it has played, not at all, or up to a second, `{ upTo: 30 }`. @default 'any' */
  seekMode?: VideoSeekMode;
  /** The fastest speed the settings offer, such as `1.5`. */
  maxRate?: number;
  /** WebVTT or parsed caption tracks, shown over the picture here and full screen. */
  subtitles?: readonly VideoSubtitleTrack[];
  /** The shown track's `id`; `null` hides captions. @default the first track */
  activeSubtitleId?: string | null;
  /** Optional element id on the `<video>`. */
  id?: string;
  /** Classes for the frame, such as its aspect ratio or width. */
  className?: string;
  /** On the video; the controls take `<id>-controls`, full screen `<id>-controls-fullscreen-view`. */
  'data-testid'?: string;
}

/**
 * A video with its controls: the picture, then the bar over it or under it, and full screen as a
 * dialog over the page that shows the same player, captions and controls again. The page keeps the
 * player, so Logic can drive it too.
 */
export function VideoPlayer({
  player, label, poster, variant = 'overlay', isAutoPlay = false, isLooping = false, isMuted = false, seekMode = 'any', maxRate,
  subtitles, activeSubtitleId, id, className, 'data-testid': testId, ...rest
}: VideoPlayerProps) {
  const [labels, attributes] = videoLabels(rest);
  const callerPaused = (attributes as { paused?: boolean }).paused;
  const parked = useContext(ParkedContext);
  const effectivelyParked = parked && !player.fullscreen;
  const parkState = useRef({
    mounted: false,
    wasParked: false,
    resumeOnUnpark: false,
    unparkedPlaying: false,
    pausingForPark: false,
  });
  if (callerPaused === true) {
    parkState.current.unparkedPlaying = false;
  }
  if (!parkState.current.mounted) {
    parkState.current.mounted = true;
    if (effectivelyParked) {
      parkState.current.wasParked = true;
      parkState.current.resumeOnUnpark = !(callerPaused ?? !isAutoPlay);
    }
  } else if (effectivelyParked && !parkState.current.wasParked) {
    parkState.current.wasParked = true;
    const playingNow = (!player.paused && !player.ended) || parkState.current.unparkedPlaying;
    parkState.current.unparkedPlaying = false;
    parkState.current.resumeOnUnpark = playingNow;
    parkState.current.pausingForPark = !player.paused && !player.ended;
  } else if (!effectivelyParked && parkState.current.wasParked) {
    parkState.current.wasParked = false;
    if (parkState.current.resumeOnUnpark) {
      parkState.current.resumeOnUnpark = false;
      parkState.current.unparkedPlaying = true;
    }
  }
  const effectivePaused = effectivelyParked
    ? true
    : parkState.current.unparkedPlaying
      ? false
      : callerPaused;
  const userOnPlay = attributes.onPlay;
  const userOnPause = attributes.onPause;
  const userOnEnded = attributes.onEnded;
  const handlePlay = (event: TimeStamped) => {
    parkState.current.pausingForPark = false;
    userOnPlay?.(event);
  };
  const handlePause = (event: VideoPauseEvent) => {
    if (parkState.current.pausingForPark) {
      parkState.current.pausingForPark = false;
      userOnPause?.({ ...event, reason: 'parked' });
      return;
    }
    if (!effectivelyParked) {
      parkState.current.resumeOnUnpark = false;
      parkState.current.unparkedPlaying = false;
    }
    userOnPause?.(event);
  };
  const handleEnded = (event: TimeStamped) => {
    parkState.current.resumeOnUnpark = false;
    parkState.current.unparkedPlaying = false;
    userOnEnded?.(event);
  };
  const controlsId = testId && `${testId}-controls`;
  const track = activeSubtitleId === null
    ? undefined
    : activeSubtitleId !== undefined
      ? subtitles?.find(item => item.id === activeSubtitleId)
      : subtitles?.[0];
  const caption = activeCuesAt(cuesForTrack(track), player.currentTime);
  const captions = (place: string, id?: string) => caption !== '' && (
    <view className={cx(r.captions.base, place)}>
      <text role="status" data-testid={id} className={r.captionText.base}>{caption}</text>
    </view>
  );
  const controls = (place: VideoPlayerVariant, isFull: boolean, id?: string) =>
    <Controls video={player} labels={labels} variant={place} seekMode={seekMode} maxRate={maxRate} isFull={isFull} testId={id} />;
  const video = (
    <video
      player={player}
      {...attributes}
      paused={effectivePaused}
      onPlay={handlePlay}
      onPause={handlePause}
      onEnded={handleEnded}
      id={id}
      poster={poster}
      autoPlay={isAutoPlay}
      loop={isLooping}
      muted={isMuted}
      aria-label={label}
      data-testid={testId}
      className={cx(r.video.base, variant === 'bar' && r.video.bar)}
    />
  );
  const inline = captions(variant === 'overlay' ? r.captions.overlay : r.captions.bar, testId && `${testId}-captions`);
  // Full screen follows the inline controls, so entering it keeps their state.
  const fullscreen = player.fullscreen && (
    <dialog
      open
      closedBy="closerequest"
      onOpenChange={() => { void player.exitFullscreen(); }}
      aria-label={labels.fullscreen}
      data-testid={controlsId && `${controlsId}-fullscreen-view`}
      className={c.fullscreen.panel}
    >
      <view className={c.fullscreen.stage}>
        <video player={player} poster={poster} aria-label={label} className={c.fullscreen.video} />
        {captions(r.captions.overlay, testId && `${testId}-full-captions`)}
        {controls('overlay', true, controlsId && `${controlsId}-full`)}
      </view>
    </dialog>
  );
  return variant === 'overlay'
    ? <view className={cx(r.root.variant.overlay, className)}>{video}{inline}{controls('overlay', false, controlsId)}{fullscreen}</view>
    : <view className={r.root.variant.bar}><view className={cx(r.frame.base, className)}>{video}{inline}</view>{controls('bar', false, controlsId)}{fullscreen}</view>;
}
