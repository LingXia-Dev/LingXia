// Fixtures for specs only, never listed in the catalogue: Liuli's video player.
import { useLocal, useVideo } from '@lingxia/view';
import { ProgressRing } from './kit';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
import { PUBLIC_STREAM, PUBLIC_VIDEO } from '../public-video';

/** `packaged`: the page's Logic was opened with `media=packaged`. */
export function SpecVideo({ packaged: spec }: { packaged: boolean }) {
  const clip = useVideo();
  const stream = useVideo();
  // Specs pass `media=packaged` for the bundled clip; a network failure falls back to it too.
  // Kept once set: the bundled clip clears the player's error, which must not bring the network clip back.
  const fellBack = useLocal(false);
  const packaged = spec || fellBack.value;
  const source = packaged
    ? { src: 'public/video/fractal.mp4', poster: 'public/video/fractal-poster.jpg', label: 'Fractal zoom' }
    : { sources: PUBLIC_VIDEO, label: 'Big Buck Bunny' };
  return (
    <view translate="no" data-testid="lab-video" className="gap-3">
      <VideoPlayer data-testid="lab-video-player" player={clip} {...source} loop={!packaged}
        onError={({ error }) => { if (error.code === 'E_NETWORK') fellBack.set(true); }} />
      {/* A spinner beside the player commits the page every frame; the bar must still follow it. */}
      {spec ? <ProgressRing small label="Loading next" data-testid="lab-video-spinner" /> : (
        <VideoPlayer data-testid="lab-stream-player" player={stream} src={PUBLIC_STREAM} label="HLS test stream" />
      )}
    </view>
  );
}
