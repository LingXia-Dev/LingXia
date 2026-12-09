import { cx, t, List, useEnv, useLocal, useVideo } from '@lingxia/view';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
import { PUBLIC_STREAM, PUBLIC_VIDEO } from '../../components/public-video';
import type { View } from './$types';

const clips = ['public/video/pattern.mp4', 'public/video/fractal.mp4'];
// Every third row plays a clip under a text overlay, so a scroll moves video between plain rows.
const rows = Array.from({ length: 24 }, (_, index) => ({ id: String(index), clip: index % 3 === 1 ? clips[(index / 3) % 2 | 0] : null }));
const items = Object.freeze([{ id: 'hero', clip: null }, { id: 'portrait', clip: null }, { id: 'quality', clip: null }, { id: 'public', clip: null }, { id: 'stream', clip: null }, { id: 'pinned', clip: null }, { id: 'pushed', clip: null }, ...rows]);
const sources = [{ src: 'public/video/q360.mp4', label: '360p' }, { src: 'public/video/q720.mp4', label: '720p' }];

// A tall clip: full screen keeps a phone upright instead of turning it.
function Portrait() {
  const video = useVideo();
  return (
    // The bar under the clip at full width: beside it the bar ran out of room for full screen.
    <VideoPlayer data-testid="video-portrait" data-size={`${video.videoWidth}x${video.videoHeight}`} player={video} src="public/video/portrait.mp4"
      muted loop label={t('video.portraitClip')} variant="bar" className="w-36 self-center" />
  );
}

function Hero({ actions }: { actions: View['actions'] }) {
  const hero = useVideo();
  const pausedBy = useLocal('');
  return (
    <view className="gap-2">
      {/* Unsized: a full-width 16:9 box. A wide clip: full screen turns a phone. */}
      <VideoPlayer id="hero" data-testid="video-hero" data-size={`${hero.videoWidth}x${hero.videoHeight}`} player={hero} src={clips[0]}
        autoPlay muted loop label={t('video.testPattern')} variant="bar" onPause={event => pausedBy.set(event.reason)} />
      <view className="flex-row items-center justify-between gap-3">
        <text data-testid="video-hero-state" data-state={hero.paused ? 'paused' : 'playing'} data-paused-by={pausedBy.value} className="text-muted">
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
        <button data-testid="video-hero-logic-pause" onClick={() => { void actions.pauseHero().then(() => hero.pause()); }} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
          <text>{t('video.pauseFromLogic')}</text>
        </button>
        <button data-testid="video-hero-logic-play" onClick={() => { void actions.playHero().then(() => hero.play()); }} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
          <text>{t('video.playFromLogic')}</text>
        </button>
      </view>
    </view>
  );
}

// Two files of one clip: a switch keeps the position and never shows black.
function Quality() {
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
      <button data-testid="video-quality-logic-360p" onClick={() => { void video.setQuality('360p'); }} className="px-3 py-2 rounded-xl bg-surface text-text active:bg-surface-sunken">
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

// Mounts once Logic has registered the streams, so it sits below the rows whose place tests read.
function PushedStream({ data, actions }: { data: View['data']; actions: View['actions'] }) {
  const live = useVideo();
  const rec = useVideo();
  const contender = useVideo();
  if (!data.pushedLiveHd) return null;
  const pushedSources = [
    { src: data.pushedLiveHd, label: '720p' },
    { src: data.pushedLiveSd, label: '360p' },
  ];
  return (
    <view data-testid="video-pushed-card" translate="no" className="gap-2">
      <video
        data-testid="video-pushed-live"
        player={live}
        sources={pushedSources}
        autoPlay
        muted
        aria-label="Rust pushed live camera"
        className="rounded-2xl"
      />
      <text
        data-testid="video-pushed-live-state"
        data-ready={live.loadState}
        data-quality={live.quality}
        data-qualities={live.qualities.join(',')}
        data-size={`${live.videoWidth}x${live.videoHeight}`}
        data-paused={String(live.paused)}
        data-time={live.currentTime.toFixed(2)}
        data-error={live.error?.code ?? ''}
        data-rotated={String(data.rotatedSameUrl)}
        className="text-muted"
      >
        {`pushed ${live.loadState} · ${live.quality} (${live.videoWidth}x${live.videoHeight}) · ${live.currentTime.toFixed(1)}s${live.error ? ` · ${live.error.code}` : ''}`}
      </text>
      <view className="flex-row flex-wrap gap-2">
        <button
          data-testid="video-pushed-live-toggle"
          onClick={() => (live.paused ? live.play() : live.pause())}
          className="px-3 py-2 rounded-xl bg-surface text-text"
        >
          <text>{live.paused ? t('video.play') : t('video.pause')}</text>
        </button>
        {live.qualities.map(q => (
          <button
            key={q}
            data-testid={`video-pushed-quality-${q}`}
            onClick={() => live.setQuality(q)}
            className={cx('px-3 py-2 rounded-xl', live.quality === q ? 'bg-accent-solid text-on-accent-solid' : 'bg-surface text-text')}
          >
            <text>{q}</text>
          </button>
        ))}
        <button
          data-testid="video-pushed-rotate"
          onClick={() => { void actions.rotatePushedToken({ token: 'token-v2' }); }}
          className="px-3 py-2 rounded-xl bg-surface text-text"
        >
          <text>Rotate</text>
        </button>
      </view>
      {data.pushedRec !== '' && (
        <view className="gap-2">
          <view className="flex-row gap-2">
            <video data-testid="video-pushed-rec" player={rec} src={data.pushedRec} muted aria-label="Rust pushed recording" className="flex-1 aspect-video rounded-xl" />
            <video data-testid="video-pushed-busy" player={contender} src={data.pushedRec} muted aria-label="Rust pushed contender" className="flex-1 aspect-video rounded-xl" />
          </view>
          <text
            data-testid="video-pushed-rec-state"
            data-rec-ready={rec.loadState}
            data-rec-paused={String(rec.paused)}
            data-rec-time={rec.currentTime.toFixed(2)}
            data-rec-dur={(rec.duration ?? -1).toFixed(2)}
            data-rec-err={rec.error?.code ?? ''}
            data-busy-err={contender.error?.reason ?? ''}
            data-busy-recoverable={String(contender.error?.recoverable ?? false)}
            className="text-muted"
          >
            {`rec ${rec.currentTime.toFixed(1)}s/${(rec.duration ?? 0).toFixed(1)}s · busy=${contender.error?.reason ?? 'none'}`}
          </text>
          <view className="flex-row flex-wrap gap-2">
            <button data-testid="video-pushed-rec-play" onClick={() => { void rec.play(); }} className="px-3 py-2 rounded-xl bg-surface text-text"><text>Rec Play</text></button>
            <button data-testid="video-pushed-rec-pause" onClick={() => { void rec.pause(); }} className="px-3 py-2 rounded-xl bg-surface text-text"><text>Rec Pause</text></button>
            <button data-testid="video-pushed-busy-play" onClick={() => { void contender.play().catch(() => {}); }} className="px-3 py-2 rounded-xl bg-surface text-text"><text>Busy Play</text></button>
          </view>
        </view>
      )}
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

const PINNED = '360p';

// An app that picks the quality before playback: the stream loads paused, and Play starts it at
// the chosen rendition.
function PinnedStream() {
  const video = useVideo();
  return (
    <view className="gap-2">
      <video data-testid="video-pinned" player={video} src={PUBLIC_STREAM} muted aria-label={t('video.hlsTest')} className="rounded-2xl" />
      <text data-testid="video-pinned-state" className="text-muted">
        {t('video.renditionsAt', { quality: video.quality, height: String(video.videoHeight), qualities: video.qualities.join('/'), time: video.currentTime.toFixed(1) })}{video.error ? ` · ${video.error.code}` : ''}
      </text>
      <button
        data-testid="video-pinned-play"
        disabled={!video.qualities.includes(PINNED)}
        onClick={async () => {
          await video.setQuality(PINNED);
          await video.play();
        }}
        className="self-start px-3 py-2 rounded-xl bg-surface text-text"
      >
        <text>{`${t('video.play')} · ${PINNED}`}</text>
      </button>
    </view>
  );
}

export function render({ data, actions }: View) {
  const { insets, safeArea } = useEnv();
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
          ) : row.id === 'pushed' ? (
            <PushedStream data={data} actions={actions} />
          ) : row.id === 'portrait' ? (
            <Portrait />
          ) : row.id === 'quality' ? (
            <Quality />
          ) : row.id === 'public' ? (
            <PublicQuality />
          ) : row.id === 'stream' ? (
            <Stream />
          ) : row.id === 'pinned' ? (
            <PinnedStream />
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
