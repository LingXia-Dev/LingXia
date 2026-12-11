import { useLocal, useRef } from '@lingxia/view';
import { World } from '../../components/pond-world';
import { PondView } from '../../components/pond-view';

export const config = { title: 'Pond', navigationBar: 'none', appearance: 'dark' };

export function render() {
  const stats = useLocal({ eaten: 0, taps: 0, startled: 0 });
  const world = useRef<World | null>(null);
  world.current ??= new World(() => {
    const w = world.current;
    if (w) stats.set({ eaten: w.eaten, taps: w.taps, startled: w.startled });
  });
  const water = world.current;
  const pond = useRef<PondView | null>(null);
  const open = useLocal(false);

  return (
    <page className="bg-[#0e3a4a]">
      <view className="grow grid grid-rows-[1fr] grid-cols-[1fr] *:col-start-1 *:row-start-1">
        <canvas
          context="webgpu"
          aria-label={`Koi pond, ${stats.value.eaten} eaten, ${stats.value.taps} taps, ${stats.value.startled} startled`}
          data-testid="pond"
          data-state={open.value ? 'open' : 'opening'}
          data-taps={stats.value.taps}
          data-startled={stats.value.startled}
          data-eaten={stats.value.eaten}
          className="w-full h-full"
          onPointer={event => {
            if (event.phase === 'down') pond.current?.tap(event.x, event.y);
          }}
          onContext={async event => {
            const opened = await PondView.open(event, water);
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
        <view className="justify-end items-center pb-4">
          <text data-testid="pond-status" className="text-sm text-white/70">
            {`Tap the water to feed · ${stats.value.taps} taps · ${stats.value.startled} startled`}
          </text>
        </view>
      </view>
    </page>
  );
}
