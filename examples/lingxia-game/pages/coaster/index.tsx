// The rollercoaster on a full-screen WebGPU canvas, its start screen, gauges and buttons in View over
// it. Drag to look, tap the buttons; a double tap recentres the seat's view.
import { AudioContext, t, useAction, useEnv, useLocal, useRef } from '@lingxia/view';
import type { MessageKey } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import type { PageConfig } from '@lingxia/logic';
import { gpuMissing, useNoGpu } from '../../components/shared/gpu';
import { NeedsGpu } from '../../components/shared/NeedsGpu';
import { Coaster, openCoaster, type CoasterView, type Hud, type Notice, type Step } from '../../components/coaster';
import { advance, snap, startRun, stops, type PhotoRun } from '../../components/coaster/photos';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

// The phone tier's pixel budget: the drawing buffer takes at most 1.5 device pixels per px.
const MAX_SCALE = 1.5;

const score = (run: PhotoRun) => run.marks.reduce((a, b) => a + b, 0);

export function render({ actions, data }: View) {
  const env = useEnv();
  const dusk = env.appearance === 'dark';
  const top = env.capsule ? env.capsule.y + env.capsule.height + 8 : 16;
  const record = useAction(actions.record);
  const photos = useLocal<PhotoRun | null>(null);
  const rode = useAction(actions.rode);
  const games = useAction(actions.games);
  // The game outlives any one device: mode, time of day, sound, where the train is.
  const game = useRef<Coaster | null>(null);
  game.current ??= new Coaster();
  const view = useRef<CoasterView | null>(null);
  const drag = useRef<{ x: number; y: number; at: number } | null>(null);
  const lastTap = useRef(0);

  const open = useLocal(false);
  const progress = useLocal<{ step: Step; fraction: number }>({ step: 'gates', fraction: 0 });
  const mode = useLocal(game.current.mode);
  const hud = useLocal<Hud>({ speed: 0, height: 3, lap: 0, metres: 0 });
  const muted = useLocal(game.current.muted);
  const golden = useLocal(game.current.h > 0.5);
  const notice = useLocal<Notice | null>(null);
  const noticeAt = useRef(0);
  const failed = useLocal('');
  const noGpu = useNoGpu();

  const say = (next: Notice) => {
    notice.set(next);
    noticeAt.current = performance.now();
  };
  const startPhotos = () => {
    view.current?.startPhotos();
    mode.set('ride');
    photos.set(startRun());
  };
  const begin = (next: 'ride' | 'cinema') => {
    view.current?.begin(next);
    mode.set(next);
  };

  const loading = !open.value || progress.value.fraction < 1;
  const playing = mode.value !== 'title' && !loading;
  const run = photos.value;
  const stop = run && stops[run.index];
  const mark = run?.marks[run.index];
  const ready = !!run && !!stop && mark === undefined && run.offset >= -1;
  const points = run ? score(run) : 0;
  const round = 'size-11 rounded-full items-center justify-center active:opacity-80 pointer-events-auto';

  return (
    <page className={dusk ? 'bg-[#16264a]' : 'bg-[#3f93e6]'}>
      <view bleed className="grow grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
        <canvas
          context="webgpu"
          aria-label={t('coaster.canvas')}
          data-testid="coaster"
          data-state={noGpu.value ? 'unsupported' : open.value ? 'open' : 'opening'}
          data-mode={mode.value}
          className="w-full h-full"
          maxScale={MAX_SCALE}
          onContext={async event => {
            // Before any await: made inside onContext, the AudioContext is the page's.
            game.current!.wake(() => new AudioContext());
            try {
              const drawn = await openCoaster(event, game.current!, {
                progress: (step, fraction) => progress.set({ step, fraction }),
                hud: value => {
                  hud.set(value);
                  const current = photos.value;
                  if (current && current.index < stops.length) {
                    const next = advance(current, value.metres);
                    photos.set(next);
                    if (next.index === stops.length) record.run({ points: score(next) });
                  }
                  // The 10 Hz HUD clears the notice.
                  if (notice.value && performance.now() - noticeAt.current > 2200) notice.set(null);
                },
                say,
                lap: () => rode.run(),
              });
              view.current = drawn;
              open.set(true);
              return () => {
                view.current = null;
                open.set(false);
                drawn.dispose();
              };
            } catch (error) {
              // A lost device aborts the build; its replacement starts over.
              if (event.signal.aborted) return;
              const message = error instanceof Error ? error.message : String(error);
              if (await gpuMissing()) {
                console.warn(`[boot] no WebGPU device: ${message}`);
                noGpu.set(true);
                return;
              }
              console.error(`[boot] failed: ${message}`);
              failed.set(message);
            }
          }}
          onResize={event => view.current?.resize(event)}
          onPointer={event => {
            if (event.phase === 'down') {
              drag.current = { x: event.x, y: event.y, at: event.timeStamp };
            } else if (event.phase === 'move' && drag.current) {
              view.current?.look(event.x - drag.current.x, event.y - drag.current.y);
              drag.current.x = event.x;
              drag.current.y = event.y;
            } else if (event.phase === 'up' || event.phase === 'cancel') {
              const was = drag.current;
              drag.current = null;
              if (event.phase !== 'up' || !was || event.timeStamp - was.at > 250) return;
              // A quick second tap recentres the view.
              if (event.timeStamp - lastTap.current < 320) view.current?.recentre();
              lastTap.current = event.timeStamp;
            }
          }}
        />

        {playing ? (
          <view className="justify-between pointer-events-none">
            <view className="h-1 bg-white/30">
              <view className="h-1 bg-[#e5252d]" style={{ width: `${Math.round(hud.value.lap * 10000) / 100}%` }} />
            </view>
            <view className="gap-2 px-3 pb-5">
              {run ? (
                <view className="w-full max-w-96 self-center gap-2 rounded-2xl bg-[#09214a]/90 p-3">
                  <view className="flex items-center justify-between">
                    <text className="text-base font-bold text-[#fff6dd]" data-testid="photo-stop">
                      {stop ? t(`coaster.photo.${stop.name}` as MessageKey) : t('coaster.photo.result')}
                    </text>
                    <text className="text-base font-bold tabular-nums text-[#ffcf47]" data-testid="photo-score">{points} / {stops.length * 2}</text>
                  </view>
                  <view className="flex gap-1">
                    {stops.map((item, i) => (
                      <view key={item.name} className={`grow h-1.5 rounded-full ${run.marks[i] === 2 ? 'bg-[#ffcf47]' : run.marks[i] === 1 ? 'bg-[#60dedc]' : run.marks[i] === 0 ? 'bg-[#ef6461]' : 'bg-white/25'}`} />
                    ))}
                  </view>
                  {stop ? (
                    <view className="flex items-center gap-3">
                      <view className="grow gap-2">
                        <text className="text-sm font-bold text-white" role="status">
                          {mark === 2 ? t('coaster.photo.perfect') : mark === 1 ? t('coaster.photo.good') :
                            ready ? t('coaster.photo.aim') : t('coaster.photo.wait')}
                        </text>
                        <view className="h-3 rounded-full bg-white/25 grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
                          <view className="items-center">
                            <view className="w-1/4 h-3 rounded-full bg-[#ffbf23]" />
                          </view>
                          <view className="justify-center" style={{ width: `${Math.max(1.5, (run.offset + 1) * 50)}%` }}>
                            <view className="self-end w-1 h-3 rounded-full bg-white" />
                          </view>
                        </view>
                      </view>
                      <button data-testid="shutter" aria-label={t('coaster.photo.snap')} disabled={!ready}
                        className={`size-14 rounded-full items-center justify-center pointer-events-auto active:opacity-70 ${ready ? 'bg-[#ffcf47]' : 'bg-white/30'}`}
                        onClick={() => { if (photos.value) photos.set(snap(photos.value)); }}>
                        <Icon name="camera" className="text-[#09214a]" />
                      </button>
                    </view>
                  ) : (
                    <view className="flex gap-2">
                      <button data-testid="photo-again" onClick={startPhotos} className="px-4 py-3 rounded-full bg-[#ffcf47] pointer-events-auto">
                        <text className="text-sm font-bold text-[#09214a]">{t('pond.again')}</text>
                      </button>
                      <button data-testid="photo-close" onClick={() => photos.set(null)} className="px-4 py-3 rounded-full bg-white/15 pointer-events-auto">
                        <text className="text-sm font-bold text-white">{t('coaster.photo.continue')}</text>
                      </button>
                    </view>
                  )}
                </view>
              ) : null}
              <view className="flex gap-2">
                <view className="flex items-baseline gap-1 min-w-20 px-3 py-1.5 rounded-xl bg-[#fff6dd]/90">
                  <text data-testid="speed" className="font-display text-2xl text-[#10305c] tabular-nums">{hud.value.speed}</text>
                  <text className="text-xs font-bold text-[#10305c]/75">{t('coaster.kmh')}</text>
                </view>
                <view className="flex items-baseline gap-1 min-w-20 px-3 py-1.5 rounded-xl bg-[#fff6dd]/90">
                  <text data-testid="height" className="font-display text-2xl text-[#10305c] tabular-nums">{hud.value.height}</text>
                  <text className="text-xs font-bold text-[#10305c]/75">{t('coaster.up')}</text>
                </view>
              </view>
            </view>
          </view>
        ) : null}

        <view className="flex justify-between items-start px-3 pointer-events-none" style={{ paddingTop: top }}>
          <button aria-label={t('common.back')} onClick={() => games.run()} data-testid="coaster-back" className={`${round} bg-[#fff6dd]/90`}>
            <Icon name="chevron-start" className="text-[#10305c]" />
          </button>
          {playing ? (
            <view className="items-end">
              <view className="flex gap-2">
                <button aria-label={t('coaster.cameras')} aria-pressed={mode.value === 'cinema'} data-testid="camera"
                  className={`${round} ${mode.value === 'cinema' ? 'bg-[#ffc61a]' : 'bg-[#fff6dd]/90'}`}
                  onClick={() => {
                    view.current?.toggleCamera();
                    mode.set(game.current!.mode);
                  }}>
                  <Icon name="video" className="text-[#10305c]" />
                </button>
                <button aria-label={t('coaster.golden')} aria-pressed={golden.value} data-testid="time"
                  className={`${round} ${golden.value ? 'bg-[#ffc61a]' : 'bg-[#fff6dd]/90'}`}
                  onClick={() => {
                    const next = !golden.value;
                    golden.set(next);
                    view.current?.setTime(next ? 1 : 0);
                  }}>
                  <Icon name={golden.value ? 'dark' : 'light'} className="text-[#10305c]" />
                </button>
                <button aria-label={t('coaster.mute')} aria-pressed={muted.value} data-testid="sound"
                  className={`${round} ${muted.value ? 'bg-[#ffc61a]' : 'bg-[#fff6dd]/90'}`}
                  onClick={() => {
                    view.current?.toggleSound();
                    muted.set(game.current!.muted);
                  }}>
                  <Icon name={muted.value ? 'mute' : 'volume'} className="text-[#10305c]" />
                </button>
              </view>
              {notice.value ? (
                <view className="self-center mt-3 px-4 py-2 rounded-full bg-[#10305c]/80" role="status">
                  <text className="text-sm font-bold text-white">{t(`coaster.notice.${notice.value}` as MessageKey)}</text>
                </view>
              ) : null}
            </view>
          ) : null}
        </view>

        {mode.value === 'title' && !loading ? (
          <view className="justify-end px-5 pb-6 bg-linear-0 from-[#082856]/75 via-[#082856]/20 to-transparent pointer-events-none">
            <text className="self-start px-2.5 py-1 rounded bg-[#ffc61a] text-xs font-extrabold tracking-widest text-[#10305c] -rotate-2">{t('coaster.park')}</text>
            <text role="heading" aria-level={1} className="mt-3 mb-2 font-display text-5xl leading-none text-[#fff6dd]">{t('coaster.title')}</text>
            <text className="text-base text-white max-w-120">{t('coaster.lead')}</text>
            <view className="flex flex-wrap gap-3 mt-5 mb-3">
              <button data-testid="ride" className="px-9 py-3.5 rounded-full bg-[#e5252d] active:opacity-80 pointer-events-auto" onClick={() => begin('ride')}>
                <text className="font-display text-xl text-white">{t('coaster.ride')}</text>
              </button>
              <button data-testid="watch" className="px-6 py-3.5 rounded-full bg-white/90 active:opacity-80 pointer-events-auto" onClick={() => begin('cinema')}>
                <text className="text-base font-extrabold text-[#10305c]">{t('coaster.watch')}</text>
              </button>
            </view>
            <button data-testid="photo-run" onClick={startPhotos} className="self-start flex flex-row items-center gap-2 mb-3 px-5 py-3 rounded-full bg-[#ffcf47] active:opacity-80 pointer-events-auto">
              <Icon name="camera" className="text-[#10305c]" />
              <text className="text-base font-bold text-[#10305c]">{t('coaster.photo.start')}</text>
              {data.best > 0 ? <text className="text-sm font-bold text-[#10305c]">{data.best} / {stops.length * 2}</text> : null}
            </button>
            <text className="text-sm text-white/90">{t('coaster.hint')}</text>
          </view>
        ) : null}

        {noGpu.value ? <NeedsGpu game={t('coaster.title')} onBack={() => games.run()} /> : loading ? (
          <view className={`items-center justify-center gap-4 px-5 bg-linear-180 ${dusk ? 'from-[#0b1633] via-[#243a6b] to-[#6b5a7e]' : 'from-[#0f5fcb] via-[#6fb6f2] to-[#cfe9fb]'}`}>
            <text role="heading" aria-level={1} className="font-display text-5xl text-white text-center">{t('coaster.title')}</text>
            <view className="w-64 h-2.5 rounded-lg bg-white/35">
              <view className="h-2.5 rounded-lg bg-[#e5252d]" style={{ width: `${Math.round(progress.value.fraction * 100)}%` }} />
            </view>
            <text data-testid="progress" role="status" className="text-base text-white text-center">
              {failed.value ? t('coaster.failed', { reason: failed.value }) : t(`coaster.step.${progress.value.step}` as MessageKey)}
            </text>
          </view>
        ) : null}
      </view>
    </page>
  );
}
