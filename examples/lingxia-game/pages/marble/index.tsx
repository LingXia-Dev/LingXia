import { AudioContext, t, useAction, useEnv, useLocal, useRef } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import { Button } from '@liulidesign/core/Button';
import { NeedsGpu } from '../../components/shared/NeedsGpu';
import { gpuMissing, useNoGpu } from '../../components/shared/gpu';
import { Sfx } from '../../components/pond/sfx';
import { openBoard } from '../../components/marble/scene';
import { World } from '../../components/marble/world';

import type { PageConfig } from '@lingxia/logic';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render({ data, actions }: View) {
  const { capsule, insets } = useEnv();
  // The page already applies its top inset. Only reserve the overlapping part of the capsule.
  const paddingTop = capsule ? Math.max(0, capsule.y + capsule.height - insets.top) + 8 : 8;
  const games = useAction(actions.games);
  const record = useAction(actions.record);
  const back = () => games.run();
  const best = data.best;
  const model = useRef<World | null>(null);
  const board = useRef<Awaited<ReturnType<typeof openBoard>> | null>(null);
  const audio = useRef<Sfx | null>(null);
  const muted = useLocal(false);
  const opened = useLocal(false);
  const failed = useLocal(false);
  const missing = useNoGpu();
  model.current ??= new World();
  const world = model.current;
  const hud = useLocal({ phase: world.phase, score: 0, shots: world.shots });
  const update = () => {
    const old = hud.value;
    const { phase, score, shots } = world;
    if (old.phase === phase && old.score === score && old.shots === shots) return;
    if (phase === 'over' && old.phase !== 'over') record.run({ score });
    hud.set({ phase, score, shots });
  };
  const title = t('marble.title');
  const state = hud.value;
  const over = state.phase === 'over';
  const hit = (x: number) => {
    world.press(x, 410);
    world.release(x, 410);
    update();
  };
  const again = () => {
    Object.assign(world, new World(), { note: world.note, drag: undefined });
    update();
  };
  return (
    <page className="bg-[#182549]">
      <view className="grow gap-2 px-3 pb-2" style={{ paddingTop }}>
        <view className="flex items-center justify-between gap-2">
          <button aria-label={t('common.back')} onClick={back} data-testid="marble-back"
            className="size-11 rounded-full bg-white/15 items-center justify-center active:opacity-70">
            <Icon name="chevron-start" className="text-white" />
          </button>
          <text className="font-display text-xl text-white">{title}</text>
          <button className="size-11 rounded-full bg-white/15 items-center justify-center active:opacity-70"
            data-testid="marble-sound" aria-label={muted.value ? t('marble.unmute') : t('marble.mute')} onClick={() => {
            const next = !muted.value;
            muted.set(next);
            if (audio.current) audio.current.volume = next ? 0 : 1;
          }}>
            <Icon name={muted.value ? 'mute' : 'volume'} className="text-white" />
          </button>
        </view>
        <view className="flex items-center justify-between rounded-xl bg-[#352e59] px-4 py-2">
          <text className="text-white font-display tabular-nums">{t('marble.points', { score: state.score })}</text>
          <text className="text-white tabular-nums">{t('marble.shots', { count: state.shots })}</text>
        </view>
        <view className="grow grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
          <canvas context="webgpu" className="w-full h-full" maxScale={1.5}
            aria-label={t('marble.hint')}
            data-testid="marble" data-phase={state.phase} data-score={state.score} data-shots={state.shots}
            data-state={missing.value ? 'unsupported' : failed.value ? 'failed' : opened.value ? 'open' : 'opening'}
            onContext={async event => {
              audio.current ??= new Sfx(new AudioContext(), {});
              audio.current.volume = muted.value ? 0 : 1;
              world.note = pitch => audio.current?.blip(pitch, { volume: 0.13 });
              try {
                const view = await openBoard(event, world, update);
                if (event.signal.aborted) { view.dispose(); return; }
                board.current = view;
                opened.set(true);
                failed.set(false);
                return () => {
                  world.cancel();
                  board.current = null;
                  opened.set(false);
                  view.dispose();
                };
              } catch (error) {
                if (event.signal.aborted) return;
                if (await gpuMissing()) missing.set(true);
                else { console.error('[marble] ' + String(error)); failed.set(true); }
              }
            }}
            onResize={event => board.current?.resize(event)}
            onPointer={event => {
              if (!board.current) return;
              const { x, y } = board.current.point(event.x, event.y);
              if (event.phase === 'down') world.press(x,y);
              else if (event.phase === 'move') world.aim(x,y);
              else if (event.phase === 'up') world.release(x,y);
              else world.cancel();
              update();
            }}
          />
          {missing.value ? <NeedsGpu game={title} onBack={back} /> : !opened.value || over ? (
            <view className="items-center justify-center bg-black/40 px-4">
              <view className="rounded-2xl bg-[#fff6df] p-5 gap-3 items-center">
                <text className="font-display text-title text-[#352e59]">{over ? t('marble.result') : failed.value ? t('marble.failed') : t('marble.loading')}</text>
                {over ? <text className="font-display text-5xl text-[#d64576]">{state.score}</text> : null}
                {over ? <text className="text-[#352e59]">{t('pond.best', { score: Math.max(state.score,best) })}</text> : null}
                {over ? <Button label={t('pond.again')} variant="primary" onClick={again} data-testid="marble-again" /> : null}
              </view>
            </view>
          ) : null}
        </view>
        <text className="text-center text-sm text-white">
          {state.phase === 'ready' ? t('marble.hint') : t('marble.play')}
        </text>
        {opened.value && !over ? (
          <view className="flex justify-center gap-3">
            <Button disabled={state.phase === 'settling'} label={state.phase === 'ready' ? t('marble.launchLeft') : t('marble.left')} onClick={() => hit(88)} data-testid="marble-left" />
            <Button disabled={state.phase === 'settling'} label={state.phase === 'ready' ? t('marble.launchRight') : t('marble.right')} onClick={() => hit(272)} data-testid="marble-right" />
          </view>
        ) : null}
      </view>
    </page>
  );
}
