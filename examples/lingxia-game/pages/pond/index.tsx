import { AudioContext, t, useAction, useEnv, useLocal, useRef } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Icon } from '@liulidesign/core/Icon';
import type { PageConfig } from '@lingxia/logic';
import { ROUND, World, type Phase } from '../../components/pond/world';
import { PondView } from '../../components/pond/view';
import { Sfx } from '../../components/pond/sfx';
import { gpuMissing, useNoGpu } from '../../components/shared/gpu';
import { NeedsGpu } from '../../components/shared/NeedsGpu';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

/** What the HUD shows; the world itself lives in a ref and outlives any one device. */
interface Hud { phase: Phase; score: number; streak: number; left: number; eaten: number; startled: number }

export function render({ data, actions }: View) {
  const env = useEnv();
  const night = env.appearance === 'dark';
  const top = env.capsule ? env.capsule.y + env.capsule.height + 8 : 16;
  const record = useAction(actions.record);
  const games = useAction(actions.games);
  const hud = useLocal<Hud>({ phase: 'ready', score: 0, streak: 0, left: ROUND, eaten: 0, startled: 0 });
  // Tests wait for the view: `data-state="open"` once onContext built it.
  const open = useLocal(false);
  const noGpu = useNoGpu();
  const pond = useRef<PondView | null>(null);
  const sfx = useRef<Sfx | null>(null);
  const world = useRef<World | null>(null);
  world.current ??= new World({
    drop: () => sfx.current?.play('splash', { volume: 0.8, playbackRate: 0.85 + Math.random() * 0.3 }),
    eat: (food, streak) => {
      pond.current?.pop(food.x, food.y, streak);
      sfx.current?.blip(520 * Math.pow(1.12, streak - 1));
    },
    sink: () => sfx.current?.blip(196, { volume: 0.12, duration: 0.2 }),
    startle: () => sfx.current?.play('splash', { volume: 0.5, playbackRate: 0.6 }),
    change: () => {
      const w = world.current!;
      if (w.phase === 'over' && hud.value.phase === 'playing') record.run({ score: w.score });
      hud.set({ phase: w.phase, score: w.score, streak: w.streak, left: w.secondsLeft, eaten: w.eaten, startled: w.startled });
    },
  });
  const game = world.current;
  // Read by the view each frame: day or night water follows the appearance without a rebuild.
  const look = useRef({ night });
  look.current.night = night;
  const state = hud.value;
  const newBest = state.phase === 'over' && state.score > 0 && state.score >= data.best;

  return (
    <page className={night ? 'bg-[#0e3a4a]' : 'bg-[#2f8ea3]'}>
      <view bleed className="grow grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
        <canvas
          context="webgpu"
          aria-label={t('pond.canvas', { score: state.score, eaten: state.eaten })}
          data-testid="pond"
          data-state={noGpu.value ? 'unsupported' : open.value ? 'open' : 'opening'}
          data-phase={state.phase}
          data-score={state.score}
          data-eaten={state.eaten}
          data-startled={state.startled}
          data-appearance={env.appearance}
          className="w-full h-full"
          multiPointer
          onPointer={event => {
            // Every finger is a tap of its own; Pixi's stage is in px, as the event is.
            if (event.phase !== 'down' || !pond.current || game.phase === 'over') return;
            const fish = pond.current.fishAt(event.x, event.y);
            if (fish) game.startle(fish, event.x, event.y);
            else game.drop(event.x, event.y);
          }}
          onContext={async event => {
            // Before any await: made inside onContext, the AudioContext is the page's. It lives
            // beside the world, so a lost device keeps the water playing.
            if (!sfx.current) {
              const made = sfx.current = new Sfx(new AudioContext(), {
                splash: 'public/sounds/splash.wav', water: 'public/sounds/water.wav',
              });
              void made.loaded.then(() => made.play('water', { loop: true, volume: 0.35 }));
            }
            let opened: PondView;
            try {
              opened = await PondView.open(event, game, look);
            } catch (error) {
              if (event.signal.aborted) return;
              if (!(await gpuMissing())) throw error;
              console.warn(`[pond] no WebGPU device: ${error instanceof Error ? error.message : String(error)}`);
              noGpu.set(true);
              return;
            }
            opened.placeScore(top);
            pond.current = opened;
            open.set(true);
            return () => {
              pond.current = null;
              open.set(false);
              opened.dispose();
            };
          }}
          onResize={event => pond.current?.resize(event)}
        />

        {/* Pointer-transparent HUD: the score itself is Pixi Text on the canvas, under the capsule. */}
        <view className="pointer-events-none" style={{ paddingTop: top }}>
          {state.phase === 'playing' ? (
            <view className="items-center gap-1 mt-19">
              <text data-testid="pond-left" className="font-display text-lg text-white/90 tabular-nums">
                {t('pond.left', { seconds: state.left })}
              </text>
              {state.streak > 1 ? (
                <text data-testid="pond-streak" className="font-display text-base text-[#ffe08a]">
                  {t('pond.streak', { streak: state.streak })}
                </text>
              ) : null}
            </view>
          ) : null}
        </view>

        <view className="flex pointer-events-none ps-3" style={{ paddingTop: top }}>
          <button
            aria-label={t('common.back')}
            onClick={() => games.run()}
            data-testid="pond-back"
            className="size-10 rounded-full items-center justify-center bg-black/25 active:opacity-70 pointer-events-auto"
          >
            <Icon name="chevron-start" className="text-white" />
          </button>
        </view>

        {noGpu.value ? <NeedsGpu game={t('pond.title')} onBack={() => games.run()} /> : null}

        {state.phase === 'ready' && open.value ? (
          <view className="pointer-events-none justify-end items-center px-6 pb-16 gap-2 bg-linear-0 from-black/40 via-black/10 via-35% to-transparent">
            <text role="heading" aria-level={1} className="font-display text-5xl text-white">{t('pond.title')}</text>
            <text className="text-base text-white/85 text-center max-w-80">{t('pond.howTo', { seconds: ROUND })}</text>
            {data.best > 0 ? (
              <text data-testid="pond-best" className="font-display text-base text-[#ffe08a]">{t('pond.best', { score: data.best })}</text>
            ) : null}
          </view>
        ) : null}

        {state.phase === 'over' ? (
          <view className="justify-center items-center px-6 bg-black/30">
            <Card variant="floating" padding="lg" className="w-full max-w-80" data-testid="pond-result">
              <view className="items-center gap-1">
                <text role="heading" aria-level={2} className="text-title font-semibold text-text">{t('pond.over')}</text>
                <text className="font-display text-6xl text-text tabular-nums">{state.score}</text>
                <text className="text-body text-muted">
                  {newBest ? t('pond.newBest') : t('pond.best', { score: data.best })}
                </text>
                <text className="text-footnote text-muted">{t('pond.summary', { eaten: state.eaten })}</text>
              </view>
              <view className="gap-2">
                <Button label={t('pond.again')} variant="primary" width="fill" onClick={() => game.start()} data-testid="pond-again" />
                <Button label={t('pond.games')} variant="ghost" width="fill" onClick={() => games.run()} />
              </view>
            </Card>
          </view>
        ) : null}
      </view>
    </page>
  );
}
