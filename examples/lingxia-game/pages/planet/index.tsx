import { AudioContext, t, useAction, useEnv, useLocal, useRef } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import type { PageConfig } from '@lingxia/logic';
import { Sfx } from '../../components/pond/sfx';
import { NeedsGpu } from '../../components/shared/NeedsGpu';
import { gpuMissing, useNoGpu } from '../../components/shared/gpu';
import { Planet, type Cue } from '../../components/planet/world';
import { openPlanet } from '../../components/planet/scene';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const tones = { plant: 523, grow: 784, water: 392, rabbit: 1047, ocean: 262, crowded: 330, full: 660 };

function hint(cue: Cue | null) {
  switch (cue) {
    case 'ocean': return t('planet.ocean');
    case 'crowded': return t('planet.crowded');
    case 'full': return t('planet.full');
    case 'plant': return t('planet.waterHint');
    case 'water': return t('planet.rain');
    case 'grow': return t('planet.grow');
    case 'rabbit': return t('planet.rabbit');
    default: return t('planet.hint');
  }
}

export function render({ data, actions }: View) {
  const { capsule, insets } = useEnv();
  const games = useAction(actions.games);
  const save = useAction(actions.save);
  const missing = useNoGpu();
  const opened = useLocal(false);
  const failed = useLocal(false);
  const muted = useLocal(false);
  const night = useLocal(false);
  const planet = useRef<Planet | null>(null);
  const audio = useRef<Sfx | null>(null);
  const scene = useRef<Awaited<ReturnType<typeof openPlanet>> | null>(null);
  planet.current ??= new Planet(data.forest);
  const world = planet.current;
  const hud = useLocal({ count: world.trees.length, animals: world.animals, cue: null as Cue | null });
  const back = () => games.run();
  const round = 'size-11 rounded-full bg-white/15 items-center justify-center active:opacity-70';
  const top = capsule ? Math.max(0,capsule.y+capsule.height-insets.top)+8 : 8;
  const background = night.value ? 'bg-[#100f32]' : 'bg-[#142854]';

  return (
    <page className={background}>
      <view className="grow px-3 pb-3" style={{ paddingTop: top }}>
        <view className="flex items-center justify-between">
          <button aria-label={t('common.back')} data-testid="planet-back" className={round} onClick={back}>
            <Icon name="chevron-start" className="text-white" />
          </button>
          <text role="heading" aria-level={1} className="font-display text-2xl text-white">{t('planet.title')}</text>
          <button aria-label={muted.value ? t('marble.unmute') : t('marble.mute')} className={round} data-testid="planet-sound"
            onClick={() => {
              const next = !muted.value;
              muted.set(next);
              if (audio.current) audio.current.volume = next ? 0 : 1;
            }}>
            <Icon name={muted.value ? 'mute' : 'volume'} className="text-white" />
          </button>
        </view>
        <text className="text-center text-sm tabular-nums text-[#b4e9e4] mt-1">
          {t('planet.stats', { count: hud.value.count, animals: hud.value.animals })}
        </text>
        <view className="grow grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
          <canvas context="webgpu" maxScale={1.75} className="w-full h-full" aria-label={t('planet.hint')}
            data-testid="planet" data-trees={hud.value.count} data-animals={hud.value.animals}
            data-sky={night.value ? 'night' : 'day'}
            data-state={missing.value ? 'unsupported' : failed.value ? 'failed' : opened.value ? 'open' : 'opening'}
            onContext={async event => {
              audio.current ??= new Sfx(new AudioContext(), {});
              audio.current.volume = muted.value ? 0 : 1;
              world.save = forest => save.run({ forest });
              world.cue = cue => {
                hud.set({ count: world.trees.length, animals: world.animals, cue });
                audio.current?.blip(tones[cue], { volume: 0.1, duration: 0.23 });
              };
              try {
                const view = await openPlanet(event,world);
                if (event.signal.aborted) { view.dispose(); return; }
                scene.current = view;
                failed.set(false);
                opened.set(true);
                return () => {
                  world.cancel();
                  opened.set(false);
                  scene.current = null;
                  view.dispose();
                };
              } catch (error) {
                if (event.signal.aborted) return;
                if (await gpuMissing()) missing.set(true);
                else { console.error('[planet] ' + String(error)); failed.set(true); }
              }
            }}
            onPointer={event => {
              if (!scene.current) return;
              const [x,y] = scene.current.point(event.x,event.y);
              if (event.phase === 'down') world.press(x,y);
              else if (event.phase === 'move') world.move(x,y);
              else if (event.phase === 'up') world.release(x,y);
              else world.cancel();
            }}
            onResize={event => scene.current?.resize(event)}
          />
          {missing.value ? <NeedsGpu game={t('planet.title')} onBack={back} /> : !opened.value ? (
            <view className="items-center justify-center">
              <text className="text-white">{failed.value ? t('marble.failed') : t('marble.loading')}</text>
            </view>
          ) : null}
        </view>
        <view className="gap-3 w-full max-w-[480px] self-center">
          <text className="text-sm text-center text-[#e2edff]">{hint(hud.value.cue)}</text>
          <view className="flex gap-2 items-center">
            <button className="flex flex-1 gap-1.5 h-12 rounded-full bg-[#baf190] items-center justify-center active:opacity-70"
              disabled={!opened.value} data-testid="planet-sow" onClick={() => world.sow()}>
              <Icon name="sparkles" size="sm" className="text-[#164833]" />
              <text className="font-semibold text-[#164833]">{t('planet.sow')}</text>
            </button>
            <button className="flex flex-1 gap-1.5 h-12 rounded-full bg-[#95e2ff] items-center justify-center active:opacity-70"
              disabled={!opened.value} data-testid="planet-water" onClick={() => world.water()}>
              <Icon name="cloud" size="sm" className="text-[#142854]" />
              <text className="font-semibold text-[#142854]">{t('planet.water')}</text>
            </button>
            <button className={round} aria-label={night.value ? t('planet.day') : t('planet.night')}
              data-testid="planet-sky" onClick={() => { world.night = !world.night; night.set(world.night); }}>
              <Icon name={night.value ? 'light' : 'dark'} className="text-[#ffe799]" />
            </button>
          </view>
        </view>
      </view>
    </page>
  );
}
