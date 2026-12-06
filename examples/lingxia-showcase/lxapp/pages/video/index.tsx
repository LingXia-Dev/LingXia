import { cx, t, List, useVideo, useView } from '@lingxia/view';
import { VideoControls } from '@liulidesign/core/VideoControls';
import '../../theme/index.css';
import { PUBLIC_STREAM, PUBLIC_VIDEO } from '../../components/public-video';
import type { View } from './$types';

const clips = ['public/video/pattern.mp4', 'public/video/fractal.mp4'];
// Every third row plays a clip under a text overlay, so a scroll moves video between plain rows.
const rows = Array.from({ length: 24 }, (_, index) => ({ id: String(index), clip: index % 3 === 1 ? clips[(index / 3) % 2 | 0] : null }));
const items = Object.freeze([{ id: 'hero', clip: null }, { id: 'portrait', clip: null }, { id: 'quality', clip: null }, { id: 'public', clip: null }, { id: 'stream', clip: null }, ...rows]);
const sources = [{ src: 'public/video/q360.mp4', label: '360p' }, { src: 'public/video/q720.mp4', label: '720p' }];

// A tall clip: full screen keeps a phone upright instead of turning it.
function Portrait() {
  const video = useVideo();
  return (
    <view className="gap-2">
      <view className="items-center">
        <video data-testid="video-portrait" data-size={`${video.videoWidth}x${video.videoHeight}`} player={video} src="public/video/portrait.mp4" muted loop aria-label={t('video.portraitClip')} className="w-36 rounded-xl" />
      </view>
      {/* Under the clip at full width: beside it the bar ran out of room for full screen. */}
      <VideoControls player={video} variant="bar" data-testid="video-portrait-controls" />
    </view>
  );
}

function Hero({ actions }: { actions: View['actions'] }) {
  const hero = useVideo();
  return (
    <view className="gap-2">
      {/* Unsized: a full-width 16:9 box. */}
      <video id="hero" data-testid="video-hero" data-size={`${hero.videoWidth}x${hero.videoHeight}`} player={hero} src={clips[0]} autoPlay muted loop aria-label={t('video.testPattern')} className="rounded-2xl" />
      {/* A wide clip: full screen turns a phone. */}
      <VideoControls player={hero} variant="bar" data-testid="video-hero-controls" />
      <view className="flex-row items-center justify-between gap-3">
        <text data-testid="video-hero-state" data-state={hero.paused ? 'paused' : 'playing'} className="text-muted">
          {t('video.heroState', { state: hero.paused ? t('video.paused') : t('video.playing'), time: hero.currentTime.toFixed(1), duration: (hero.duration ?? 0).toFixed(1) })}
        </text>
        <button
          data-testid="video-hero-toggle"
          aria-label={hero.paused ? t('video.play') : t('video.pause')}
          onClick={() => (hero.paused ? hero.play() : hero.pause())}
          className="px-4 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken"
        >
          <text>{hero.paused ? t('video.play') : t('video.pause')}</text>
        </button>
      </view>
      <view className="flex-row gap-2">
        <button data-testid="video-hero-logic-pause" onClick={() => actions.pauseHero()} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
          <text>{t('video.pauseFromLogic')}</text>
        </button>
        <button data-testid="video-hero-logic-play" onClick={() => actions.playHero()} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
          <text>{t('video.playFromLogic')}</text>
        </button>
      </view>
    </view>
  );
}

// Two files of one clip: a switch keeps the position and never shows black.
function Quality({ actions }: { actions: View['actions'] }) {
  const video = useVideo();
  return (
    <view className="gap-2">
      <video id="quality" data-testid="video-quality" player={video} sources={sources} autoPlay muted loop aria-label={t('video.qualityTest')} className="rounded-2xl" />
      <view className="flex-row items-center justify-between gap-2">
        <text data-testid="video-quality-state" className="text-muted">
          {t('video.qualityState', { quality: video.quality, height: String(video.videoHeight), time: video.currentTime.toFixed(1) })}
        </text>
        <view className="flex-row gap-2">
          {['auto', ...video.qualities].map(quality => (
            <button
              key={quality}
              data-testid={`video-quality-${quality}`}
              aria-pressed={video.quality === quality}
              onClick={() => video.setQuality(quality)}
              className={cx('px-3 py-2 rounded-xl', video.quality === quality ? 'bg-accent-solid text-on-accent-solid' : 'bg-surface text-text')}
            >
              <text>{quality}</text>
            </button>
          ))}
        </view>
      </view>
      <button data-testid="video-quality-logic-360p" onClick={() => actions.qualityFromLogic({ quality: '360p' })} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
        <text>{t('video.npFromLogic')}</text>
      </button>
    </view>
  );
}

function PublicQuality() {
  const video = useVideo();
  return (
    <view className="gap-2">
      <video data-testid="video-public" player={video} sources={PUBLIC_VIDEO} autoPlay muted loop aria-label={t('video.bigBuckBunny')} className="rounded-2xl" />
      <text data-testid="video-public-state" className="text-muted">
        {t('video.renditions', { quality: video.quality, height: String(video.videoHeight), qualities: video.qualities.join('/') })}{video.error ? ` · ${video.error.code}` : ''}
      </text>
      <view className="flex-row flex-wrap gap-2">
        {['auto', ...video.qualities].map(quality => (
          <button
            key={quality}
            data-testid={`video-public-${quality}`}
            aria-pressed={video.quality === quality}
            onClick={() => video.setQuality(quality)}
            className={cx('px-3 py-2 rounded-xl', video.quality === quality ? 'bg-accent-solid text-on-accent-solid' : 'bg-surface text-text')}
          >
            <text>{quality}</text>
          </button>
        ))}
      </view>
    </view>
  );
}

function Stream() {
  const video = useVideo();
  return (
    <view className="gap-2">
      <video data-testid="video-stream" player={video} src={PUBLIC_STREAM} autoPlay muted loop aria-label={t('video.hlsTest')} className="rounded-2xl" />
      <text data-testid="video-stream-state" className="text-muted">
        {t('video.renditionsAt', { quality: video.quality, height: String(video.videoHeight), qualities: video.qualities.join('/'), time: video.currentTime.toFixed(1) })}{video.error ? ` · ${video.error.code}` : ''}
      </text>
      <view className="flex-row flex-wrap gap-2">
        {['auto', ...video.qualities].map(quality => (
          <button key={quality} data-testid={`video-stream-${quality}`} onClick={() => video.setQuality(quality)} className="px-3 py-2 rounded-xl bg-surface text-text">
            <text>{quality}</text>
          </button>
        ))}
      </view>
    </view>
  );
}

export function render({ actions }: View) {
  const { insets, safeArea } = useView().env;
  return (
    // What the page is given at the top, which full screen takes back from bars: specs measure it.
    <page title={t('title.video')} data-testid="video-page" data-inset-top={String(insets.top)} data-safe-top={String(safeArea.top)}>
      <List
        items={items}
        getKey={row => row.id}
        className="gap-3 p-4"
        renderItem={row =>
          row.id === 'hero' ? (
            <Hero actions={actions} />
          ) : row.id === 'portrait' ? (
            <Portrait />
          ) : row.id === 'quality' ? (
            <Quality actions={actions} />
          ) : row.id === 'public' ? (
            <PublicQuality />
          ) : row.id === 'stream' ? (
            <Stream />
          ) : row.clip ? (
            <view data-testid={`video-row-${row.id}`} className="grid *:col-start-1 *:row-start-1 w-full aspect-video rounded-2xl overflow-hidden bg-surface-sunken">
              <video src={row.clip} autoPlay muted loop className="w-full h-full object-cover" />
              <text className="self-end p-3 text-text font-semibold">{t('video.overlayRow', { id: row.id })}</text>
            </view>
          ) : (
            <view className="flex-row h-16 items-center px-4 rounded-xl bg-surface"><text>{t('video.row', { id: row.id })}</text></view>
          )
        }
      />
    </page>
  );
}
