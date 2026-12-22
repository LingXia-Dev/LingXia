import { useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { Canvas, useEnv, type CanvasHandle } from '@lingxia/webview/react';
import { drawOrbit, drawStroke, drawWeek } from '../../shared/draw/week.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: { message: 'title.canvas' } } satisfies PageConfig;

const WEEK = [12, 19, 8, 15, 22, 17, 25];

function Section({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <div className="px-1">
        <h2 className="text-xs font-semibold uppercase tracking-wider text-muted">{title}</h2>
        <p className="text-xs text-faint">{detail}</p>
      </div>
      <div className="bg-surface rounded-xl border border-line overflow-hidden">{children}</div>
    </section>
  );
}

export default function CanvasPage() {
  const env = useEnv();
  const [playing, setPlaying] = useState(true);
  const pad = useRef<CanvasHandle>(null);
  const last = useRef<[number, number] | null>(null);

  const onPointer = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const at: [number, number] = [event.clientX - box.left, event.clientY - box.top];
    if (event.type === 'pointerdown') {
      event.currentTarget.setPointerCapture(event.pointerId);
      last.current = at;
    } else if (event.type === 'pointermove' && last.current) {
      const from = last.current;
      pad.current?.append((ctx) => drawStroke(ctx, from, at));
      last.current = at;
    } else {
      last.current = null;
    }
  };

  return (
    <div className="min-h-screen bg-canvas px-4 py-5 pb-12 space-y-5" data-testid="canvas-page">
      <Section title="Paint" detail="A draw function shared with a GPU page; it repaints on a resize and a theme change">
        <Canvas aria-label="Values by weekday" data-testid="canvas-chart" className="h-44 m-3" paint={(ctx, size) => drawWeek(ctx, size, WEEK)} />
      </Section>

      <Section title="paintFrame" detail="Runs each frame while on screen; paused, the paint shows">
        <Canvas
          aria-label="Three dots in orbit"
          data-testid="canvas-orbit"
          className="h-48"
          paint={(ctx, size) => drawOrbit(ctx, { ...size, timeMs: 0, deltaMs: 0 })}
          paintFrame={playing && !env.reducedMotion ? drawOrbit : undefined}
          frameRate={60}
        />
        <div className="border-t border-line px-4 py-2 flex justify-end">
          <button
            type="button"
            data-testid="canvas-orbit-toggle"
            onClick={() => setPlaying((value) => !value)}
            className="text-sm font-medium text-accent active:opacity-70"
          >
            {playing ? 'Pause' : 'Play'}
          </button>
        </div>
      </Section>

      <Section title="Ink" detail="Each move appends one segment through the ref; nothing re-renders">
        <Canvas
          ref={pad}
          aria-label="Drawing pad"
          data-testid="canvas-pad"
          className="h-56 touch-none"
          onPointerDown={onPointer}
          onPointerMove={onPointer}
          onPointerUp={onPointer}
          onPointerCancel={onPointer}
        />
        <div className="border-t border-line px-4 py-2 flex justify-end">
          <button
            type="button"
            data-testid="canvas-pad-clear"
            onClick={() => pad.current?.draw(() => {})}
            className="text-sm font-medium text-accent active:opacity-70"
          >
            Clear
          </button>
        </div>
      </Section>
    </div>
  );
}
