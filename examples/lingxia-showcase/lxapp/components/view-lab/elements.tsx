// Drawing, media and control demos of the View catalogue: each is the body of one demo.
import { createContext, Fragment, List, useCanvas, useContext, useId, useLocal, useRef, useAction, useVideo, useWebView, type CanvasContext, type CanvasSize, type Local, type PointerEvent, type VectorPath } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay, type Needs } from './demo';
import { labels, readouts } from './text';
import { Term } from './text-input';
import { ProgressBar, ProgressRing } from './kit';
import { CallsDemo } from './canvas-calls';
import { KaleidoscopeDemo, ScratchDemo } from './canvas-play';

export function GradientsDemo() {
  const t = useSay();
  return (
    <>
      <view className="flex-row gap-3">
        <view data-testid="lab-gradient-radial" className="h-16 grow basis-0 rounded-xl bg-radial from-accent to-transparent" />
        <view data-testid="lab-gradient-conic" className="h-16 grow basis-0 rounded-xl bg-conic-90 from-accent via-danger to-accent" />
        <view data-testid="lab-gradient-arbitrary" className="h-16 grow basis-0 rounded-xl bg-radial-[at_top] from-surface to-accent to-70%" />
      </view>
      <view data-testid="lab-gradient-mask" className="h-16 rounded-xl bg-accent mask-b-from-20% mask-r-to-90% p-3">
        <text className="text-sm text-on-accent">{t(labels.maskText)}</text>
      </view>
      <view data-testid="lab-gradient-halo" className="h-20 items-center justify-center">
        <view className="absolute w-16 h-16 rounded-full bg-accent/40 blur-xl" />
        <view className="w-10 h-10 rounded-full bg-accent" />
      </view>
    </>
  );
}

export function BordersDemo() {
  return (
    <view className="flex-row gap-3">
      <view data-testid="lab-border-dashed" className="h-12 grow basis-0 rounded-xl border-2 border-dashed border-accent" />
      <view data-testid="lab-border-dotted" className="h-12 grow basis-0 rounded-full border-4 border-dotted border-danger" />
      <view data-testid="lab-border-edges" className="h-12 grow basis-0 border-t-2 border-l-4 border-dashed border-text" />
    </view>
  );
}

// A gap between a fill and its ring, a filled gap, an inset ring; the button and the switch ring
// only from a key. The second avatar's ring is the surface's colour, so it cuts into the first.
export function RingsDemo() {
  const on = useLocal(false);
  const t = useSay();
  return (
    <>
      <view className="flex-row flex-wrap items-center gap-4 p-1">
        <view data-testid="lab-ring-gap" className="rounded-lg px-4 py-2 bg-accent ring-2 ring-offset-2 ring-accent"><text className="text-sm text-on-accent">{t(labels.ringGap)}</text></view>
        <view data-testid="lab-ring-band" className="rounded-lg px-4 py-2 bg-accent ring-2 ring-offset-2 ring-offset-surface-sunken ring-focus"><text className="text-sm text-on-accent">{t(labels.ringBand)}</text></view>
        <view data-testid="lab-ring-inset" className="rounded-lg px-4 py-2 bg-surface inset-ring-2 inset-ring-accent"><text className="text-sm text-text">{t(labels.ringInset)}</text></view>
      </view>
      <view className="flex-row flex-wrap items-center gap-4 p-1">
        <button data-testid="lab-ring-key" onClick={() => {}} className="rounded-lg px-4 py-2 bg-accent-solid text-on-accent-solid text-sm focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:ring-focus">{t(labels.ringKey)}</button>
        <switch data-testid="lab-ring-switch" aria-label={t(labels.thumbRing)} bind={on} className="focus-visible:thumb:ring-2 focus-visible:thumb:ring-offset-2 focus-visible:thumb:ring-focus" />
        <view translate="no" data-testid="lab-controls-avatars" className="flex-row">
          <view data-testid="lab-avatar-ada" role="img" aria-label="Ada Lovelace" className="size-10 rounded-full bg-accent items-center justify-center ring-2 ring-surface">
            <text className="text-on-accent text-sm">AL</text>
          </view>
          <view data-testid="lab-avatar-alan" role="img" aria-label="Alan Turing" className="size-10 -ml-3 rounded-full bg-success items-center justify-center ring-2 ring-surface">
            <text className="text-on-success text-sm">AT</text>
          </view>
        </view>
      </view>
    </>
  );
}

const star = 'M12 2l2.9 6.9 7.1.6-5.4 4.7 1.7 7-6.3-3.9-6.3 3.9 1.7-7L2 9.5l7.1-.6z';
const strokes: VectorPath[] = [
  { d: 'M3 6H21', fill: 'none', stroke: 'currentColor', strokeWidth: 3, strokeLinecap: 'round' },
  { d: 'M3 12H21', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeDasharray: [3, 2], strokeDashoffset: 1 },
  { d: 'M3 21L12 15L21 21', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinejoin: 'round', strokeLinecap: 'square' },
];

export function VectorsDemo() {
  return (
    <view className="flex-row gap-4 items-center">
      <vector data-testid="lab-vector-gradient" className="w-16 h-16" paths={[{ d: star, fill: 'url(#gold)', stroke: 'url(#edge)', strokeWidth: 0.75 }]}
        gradients={{
          gold: { type: 'radial', fx: 0.35, fy: 0.3, stops: [{ offset: 0, color: '#fff3b0' }, { offset: 1, color: '#f59e0b' }] },
          edge: { type: 'linear', x2: 0, y2: 1, stops: [{ offset: 0, color: '#b45309' }, { offset: 1, color: '#78350f', opacity: 0.6 }] },
        }} />
      <vector data-testid="lab-vector-strokes" className="w-16 h-16 text-text" paths={strokes} />
      <vector data-testid="lab-vector-conic" className="w-16 h-16" paths={[{ d: 'M12 2a10 10 0 1 0 0.01 0Z', fill: 'url(#wheel)' }]}
        gradients={{ wheel: { type: 'conic', stops: [{ offset: 0, color: '#ef4444' }, { offset: 0.33, color: '#22c55e' }, { offset: 0.66, color: '#3b82f6' }, { offset: 1, color: '#ef4444' }] } }} />
      <vector data-testid="lab-vector-transform" className="w-16 h-16 text-accent"
        paths={[0, 45, 90, 135].map(angle => ({ d: 'M12 4h1v16h-1z', transform: `rotate(${angle} 12.5 12)` }))} />
    </view>
  );
}

export function TransformsDemo() {
  return (
    <view className="flex-row gap-4 items-center">
      <vector paths={[{ d: 'M9 18l6-6-6-6', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }]} className="shrink-0 w-6 h-6 text-text rotate-90" />
      <vector paths={[{ d: 'M12 4l8 8H14v8h-4v-8H4l8-8z', fill: 'currentColor', stroke: 'none', strokeWidth: 1.5 }]} className="shrink-0 w-6 h-6 text-accent -scale-x-100" />
      <view className="relative w-16 h-10 rounded-lg bg-surface-sunken">
        <view data-testid="lab-transform-badge" className="absolute top-0 right-0 w-4 h-4 rounded-full bg-danger translate-x-1/2 -translate-y-1/2" />
      </view>
      <view data-testid="lab-transform-card" className="w-12 h-12 rounded-lg bg-accent origin-bottom-left rotate-12 scale-90" />
    </view>
  );
}

const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;

// A player the page drives itself: one button, and the time read from the player. The clip
// ships with the app and rests on its poster until it plays.
export function VideoDemo() {
  const clip = useVideo();
  const t = useSay();
  const at = clock(clip.currentTime), of = clock(clip.duration ?? 0);
  return (
    <>
      <view className="rounded-xl overflow-hidden">
        <video data-testid="lab-video-player" player={clip} src="public/video/fractal.mp4" poster="public/video/fractal-poster.jpg" aria-label={t(labels.fractalZoom)} loop />
      </view>
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-video-toggle" size="sm" onClick={() => (clip.paused ? clip.play() : clip.pause())} label={t(clip.paused ? labels.play : labels.pause)} />
        <Readout testId="lab-video-state" state={`paused=${clip.paused}`}>{t(readouts.video(!clip.paused, at, of))}</Readout>
      </view>
    </>
  );
}

// A packaged HTML document shared between an inline card and a 70%-height `<dialog>` sheet without reloading.
export function WebViewDemo() {
  const web = useWebView();
  const hash = useLocal('');
  const ackHash = useLocal('');
  const sheet = useLocal(false);
  const taps = useLocal(0);
  const t = useSay();
  return (
    <>
      <view className="relative h-36 rounded-xl overflow-hidden border border-line">
        <webview
          web={web}
          data-testid="lab-webview-frame"
          src={`public/embed/demo.html${hash.value}`}
          aria-label={t(labels.demoPage)}
          onMessage={ev => {
            const msg = ev.data as { kind?: string; count?: number; hash?: string } | null;
            if (msg?.kind === 'tap' && typeof msg.count === 'number') taps.set(msg.count);
            else if (msg?.kind === 'hash' && typeof msg.hash === 'string') ackHash.set(msg.hash);
          }}
          className="w-full h-full rounded-xl"
        />
        <button
          data-testid="lab-webview-expand"
          aria-label={t(labels.expandWeb)}
          onClick={() => sheet.set(true)}
          className="absolute top-2.5 right-2.5 w-9 h-9 rounded-full bg-media text-on-media items-center justify-center"
        >
          <vector viewBox={[0, 0, 24, 24]} paths={['M8 3H5a2 2 0 0 0-2 2v3', 'M21 8V5a2 2 0 0 0-2-2h-3', 'M3 16v3a2 2 0 0 0 2 2h3', 'M16 21h3a2 2 0 0 0 2-2v-3'].map(d => ({ d, fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }))} className="shrink-0 w-4 h-4 text-on-media" />
        </button>
      </view>
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-webview-hash" size="sm" onClick={() => hash.set(hash.value === '#part-2' ? '#part-1' : '#part-2')} label={hash.value === '#part-2' ? '#part-1' : '#part-2'} />
        <Readout testId="lab-webview-state" state={`title=${web.title} hash=${ackHash.value} taps=${taps.value} sheet=${sheet.value}`}>
          {`${web.title || 'loading'}${ackHash.value ? ` · ${ackHash.value}` : ''} · taps=${taps.value}`}
        </Readout>
      </view>
      <dialog
        open={sheet.value}
        closedBy="any"
        onClose={() => sheet.set(false)}
        aria-label={t(labels.demoSheet)}
        data-testid="lab-webview-sheet"
        className="mt-auto mb-0 mx-0 w-full h-[70%] rounded-t-2xl bg-surface overflow-hidden"
      >
        <view className="flex-row items-center justify-between px-4 py-2.5 border-b border-line">
          <text translate="no" className="text-sm font-semibold">{web.title || 'Embed Demo'}</text>
          <Button data-testid="lab-webview-sheet-close" size="sm" variant="secondary" onClick={() => sheet.set(false)} label={t(labels.close)} />
        </view>
        <webview
          web={web}
          data-testid="lab-webview-sheet-frame"
          aria-label={t(labels.demoPage)}
          className="w-full grow"
        />
      </dialog>
    </>
  );
}

type Pin = { x: number; y: number; moves: number; end?: 'done' | 'cancelled' };
const pinText = (pin: Pin | null) => (pin ? `${pin.x},${pin.y} moves=${pin.moves}${pin.end ? ` ${pin.end}` : ''}` : 'none');

// The same page twice, which cannot scroll: a drag on the first passes to the screen, the second
// keeps every drag that starts on it and moves its pin.
export function WebDragsDemo() {
  const plainWeb = useWebView();
  const ownWeb = useWebView();
  const plain = useLocal<Pin | null>(null);
  const own = useLocal<Pin | null>(null);
  const loaded = useLocal(0);
  const src = 'public/embed/pin.html';
  const t = useSay();
  const take = (into: Local<Pin | null>) => (ev: { data: unknown }) => {
    const msg = ev.data as Partial<Pin> & { kind?: string } | null;
    if (msg?.kind === 'pin' && typeof msg.x === 'number' && typeof msg.y === 'number')
      into.set({ x: msg.x, y: msg.y, moves: msg.moves ?? 0, end: msg.end === 'done' || msg.end === 'cancelled' ? msg.end : undefined });
  };
  return (
    <>
      <text className="text-xs text-muted">{t(labels.webPlain)}</text>
      <webview web={plainWeb} data-testid="lab-web-drags-plain" src={src} aria-label={t(labels.webPlain)}
        onMessage={take(plain)} onLoad={() => loaded.set(loaded.value + 1)} className="w-full h-28 rounded-xl border border-line" />
      <text className="text-xs text-muted">{t(labels.webOwn)}</text>
      <webview web={ownWeb} data-testid="lab-web-drags-own" src={src} aria-label={t(labels.webOwn)} handlesDrags
        onMessage={take(own)} onLoad={() => loaded.set(loaded.value + 1)} className="w-full h-28 rounded-xl border border-line" />
      <view className="flex-row items-center gap-3">
        <Button data-testid="lab-web-drags-reset" size="sm" variant="secondary" onClick={() => { plain.set(null); own.set(null); }} label={t(labels.reset)} />
        <Readout testId="lab-web-drags-state" state={`loaded=${loaded.value} plain=${pinText(plain.value)} own=${pinText(own.value)}`}>
          {t(readouts.pins(plain.value ? `${plain.value.x}, ${plain.value.y}` : '-', own.value ? `${own.value.x}, ${own.value.y}` : '-'))}
        </Readout>
      </view>
    </>
  );
}

// A page with no hash and no script for its theme: only `prefers-color-scheme`, which the web
// view takes from the View page's appearance. It reports what it reads, and each change.
export function WebSchemeDemo() {
  const web = useWebView();
  const read = useLocal<{ scheme: string; changes: number; background: string } | null>(null);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <webview web={web} data-testid="lab-web-scheme-frame" src="public/embed/scheme.html" aria-label={t(labels.webSchemeFrame)}
        onLoad={() => loads.set(loads.value + 1)}
        onMessage={(ev) => {
          const msg = ev.data as { kind?: string; scheme?: string; changes?: number; background?: string } | null;
          if (msg?.kind === 'scheme') read.set({ scheme: msg.scheme ?? '', changes: msg.changes ?? 0, background: msg.background ?? '' });
        }}
        className="w-full h-20 rounded-xl border border-line" />
      <Readout testId="lab-web-scheme-state"
        state={`loads=${loads.value} scheme=${read.value?.scheme ?? 'none'} changes=${read.value?.changes ?? 0} background=${read.value?.background ?? ''}`}>
        {t(readouts.scheme(read.value?.scheme ?? '-', read.value?.changes ?? 0))}
      </Readout>
    </>
  );
}

// A web page in a box that scales: in motion and while small it draws as its picture, which
// scales with the box; at full size the live page returns.
export function WebMotionDemo() {
  const web = useWebView();
  const faded = useLocal(false);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <Button variant="primary" data-testid="lab-web-motion-toggle" size="sm" onClick={() => faded.set(!faded.value)} label={t(faded.value ? labels.show : labels.fade)} />
      <view data-testid="lab-web-motion-box" className={`w-full h-32 transition-opacity duration-700 ${faded.value ? 'opacity-40' : 'opacity-100'}`}>
        <webview web={web} data-testid="lab-web-motion-frame" src="public/embed/motion.html" aria-label={t(labels.webMotionFrame)}
          onLoad={() => loads.set(loads.value + 1)} className="w-full h-full rounded-xl" />
      </view>
      <Readout testId="lab-web-motion-state" state={`loads=${loads.value} faded=${faded.value}`} />
    </>
  );
}

// A page taller than its box: a drag inside scrolls it to its edge; the next drag belongs to the screen.
export function WebScrollDemo() {
  const web = useWebView();
  const at = useLocal<{ top: number; end: boolean } | null>(null);
  const loads = useLocal(0);
  const t = useSay();
  return (
    <>
      <webview web={web} data-testid="lab-web-scroll-frame" src="public/embed/scroll.html" aria-label={t(labels.webScrollFrame)}
        onLoad={() => loads.set(loads.value + 1)}
        onMessage={(ev) => {
          const msg = ev.data as { kind?: string; top?: number; end?: boolean } | null;
          if (msg?.kind === 'scroll' && typeof msg.top === 'number') at.set({ top: msg.top, end: msg.end === true });
        }}
        className="w-full h-40 rounded-xl border border-line" />
      <Readout testId="lab-web-scroll-state" state={`loads=${loads.value} top=${at.value?.top ?? -1} end=${at.value?.end === true}`}>
        {t(readouts.scrolled(at.value?.top ?? 0, at.value?.end === true))}
      </Readout>
    </>
  );
}

// The series the plots draw: an hourly curve, a five-way share and a jagged latency line.
const plots = {
  hourly: Array.from({ length: 24 }, (_, hour) => Math.round(38 + 18 * Math.sin((hour - 6) / 3.8))),
  share: [45, 25, 15, 10, 5],
  latency: Array.from({ length: 30 }, (_, index) => 10 + (index * 7) % 9),
};

// Bar, pie and line plots; a bar takes the selection.
export function PlotDemo() {
  const picked = useLocal(-1);
  const t = useSay();
  return (
    <>
      <plot data-testid="lab-plot-bar" kind="bar" values={plots.hourly} colors={['chart-1']} aria-label={t(labels.hourly)}
        selectedIndex={picked.value} onSelect={index => picked.set(index)} className="h-40" />
      <Readout testId="lab-plot-picked" state={`picked=${picked.value}`}>{t(readouts.plot(picked.value, plots.hourly[picked.value]))}</Readout>
      <view className="flex-row gap-4">
        <plot data-testid="lab-plot-pie" kind="pie" values={plots.share} colors={['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5']} aria-label={t(labels.sharePie)} className="grow basis-0 h-36" />
        <plot data-testid="lab-plot-line" kind="line" values={plots.latency} colors={['chart-2']} smooth area aria-label={t(labels.latency)} className="grow basis-0 h-36" />
      </view>
    </>
  );
}

// Ten thousand dots in two `points` calls: one mark set each natively, drawn again only for a new
// sample or a new size. Roles resolve natively, so light and dark need no redraw.
export function ScatterDemo() {
  const seed = useLocal(1);
  const t = useSay();
  const paint = (ctx: CanvasContext, { width, height }: CanvasSize) => {
    let state = (seed.value * 2654435761) % 4294967296 || 1;
    const random = () => (state = (state * 1664525 + 1013904223) % 4294967296) / 4294967296;
    const normal = () => Math.sqrt(-2 * Math.log(random() || 1e-9)) * Math.cos(2 * Math.PI * random());
    const cluster = (x: number, y: number, spread: number) => {
      const xy: number[] = [];
      for (let i = 0; i < 5000; i++) xy.push(width * (x + spread * normal()), height * (y + spread * normal()));
      return xy;
    };
    ctx.strokeStyle = 'line-strong';
    ctx.beginPath(); ctx.moveTo(0.5, 0); ctx.lineTo(0.5, height - 0.5); ctx.lineTo(width, height - 0.5); ctx.stroke();
    ctx.globalAlpha = 0.45;
    ctx.fillStyle = 'chart-1'; ctx.points(cluster(0.35, 0.6, 0.12), 1.25);
    ctx.fillStyle = 'chart-2'; ctx.points(cluster(0.68, 0.35, 0.09), 1.25);
  };
  return (
    <>
      <canvas data-testid="lab-scatter-canvas" paint={paint} aria-label={t(labels.scatter)}
        className="h-56 rounded-xl bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-scatter-shuffle" size="sm" onClick={() => seed.set(seed.value + 1)} label={t(labels.shuffle)} />
        <Readout testId="lab-scatter-sample" state={`sample=${seed.value}`}>{t(readouts.scatter(seed.value))}</Readout>
      </view>
    </>
  );
}

const ink = (ctx: CanvasContext, lines: readonly (readonly number[])[]) => {
  ctx.strokeStyle = 'accent'; ctx.fillStyle = 'accent';
  ctx.lineWidth = 3; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
  for (const line of lines) {
    // A tap leaves a dot.
    if (line.length === 2) { ctx.points(line, 1.5); continue; }
    ctx.beginPath(); ctx.moveTo(line[0], line[1]);
    for (let i = 2; i < line.length; i += 2) ctx.lineTo(line[i], line[i + 1]);
    ctx.stroke();
  }
};

// A pad drawn from its pointer handler: a move appends one segment and the page does not render;
// the stroke is kept when it ends, and `paint` draws every kept stroke. Native flattens a long
// append chain, so the pad never redraws its history.
const pad = (ctx: CanvasContext) => {
  ctx.strokeStyle = 'accent'; ctx.lineWidth = 3; ctx.lineCap = 'round';
};

export function SketchDemo() {
  const canvas = useCanvas();
  const pen = useRef({ line: [] as number[] });
  const strokes = useLocal<readonly (readonly number[])[]>([]);
  const t = useSay();
  const onPointer = (event: PointerEvent) => {
    const { x, y } = event;
    const p = pen.current;
    if (event.phase === 'down') {
      p.line = [x, y];
      canvas.append(ctx => { ctx.fillStyle = 'accent'; ctx.points([x, y], 1.5); });
    } else if (event.phase === 'move' && p.line.length) {
      const [x0, y0] = p.line.slice(-2);
      p.line.push(x, y);
      canvas.append(ctx => { pad(ctx); ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x, y); ctx.stroke(); });
    } else if ((event.phase === 'up' || event.phase === 'cancel') && p.line.length) {
      strokes.set([...strokes.value, p.line]);
      p.line = [];
    }
  };
  const clear = () => { strokes.set([]); pen.current = { line: [] }; canvas.draw(() => {}); };
  return (
    <>
      <canvas data-testid="lab-sketch-pad" ref={canvas} paint={ctx => ink(ctx, strokes.value)} aria-label={t(labels.drawingPad)} onPointer={onPointer}
        className="h-48 rounded-xl border border-line bg-surface" />
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-sketch-clear" size="sm" onClick={clear} label={t(labels.clear)} />
        <Readout testId="lab-sketch-strokes" state={`strokes=${strokes.value.length}`}>{t(readouts.sketch(strokes.value.length))}</Readout>
      </view>
    </>
  );
}

// A card painted from its `paint` prop, so it follows the box's size: a conic and a radial gradient, an image
// that shows once loaded, and text set by its alignment and baseline.
export function CardDemo() {
  const t = useSay();
  const paint = (ctx: CanvasContext, { width, height }: CanvasSize) => {
    const sky = ctx.createLinearGradient(0, 0, 0, height);
    sky.addColorStop(0, 'chart-1'); sky.addColorStop(1, 'chart-2');
    ctx.fillStyle = sky; ctx.fillRect(0, 0, width, height);
    const sun = ctx.createRadialGradient(width - 56, 48, 4, width - 56, 48, 44);
    sun.addColorStop(0, '#fff7d6'); sun.addColorStop(1, '#fff7d600');
    ctx.fillStyle = sun; ctx.fillRect(width - 112, 0, 112, 96);
    const ring = ctx.createConicGradient(0, 40, height - 40);
    (['chart-3', 'chart-4', 'chart-5', 'chart-3'] as const).forEach((color, i, all) => ring.addColorStop(i / (all.length - 1), color));
    ctx.strokeStyle = ring; ctx.lineWidth = 6;
    ctx.beginPath(); ctx.arc(40, height - 40, 22, 0, 2 * Math.PI); ctx.stroke();
    ctx.drawImage('public/mark.png', 26, height - 54, 28, 28);
    ctx.fillStyle = '#ffffff'; ctx.textBaseline = 'top';
    ctx.font = 'bold 44px sans-serif'; ctx.fillText('21°', 20, 18);
    ctx.font = '15px sans-serif'; ctx.globalAlpha = 0.85; ctx.fillText('18° / 26°', 22, 70);
    ctx.textAlign = 'right'; ctx.textBaseline = 'bottom'; ctx.font = '13px monospace';
    ctx.fillText(`${Math.round(width)} × ${Math.round(height)}`, width - 16, height - 14);
  };
  return <canvas data-testid="lab-card-canvas" paint={paint} aria-label={t(labels.forecast(21, 18, 26))} className="h-44 rounded-xl" />;
}

// A trace fed by a Logic stream: each sample appends one segment without rendering the page; the
// readout says only whether it streams, and the last sample once paused. At the right edge one draw
// clears it and the trace starts over.
type Trace = { x: number; y: number; width: number };
const STEP = 4;
const segment = (ctx: CanvasContext, { width, height }: CanvasSize, trace: Trace, value: number) => {
  trace.width = width;
  const y = 8 + (height - 16) * (1 - value);
  ctx.strokeStyle = 'chart-2'; ctx.lineWidth = 2; ctx.lineCap = 'round';
  ctx.beginPath(); ctx.moveTo(trace.x, trace.x ? trace.y : y); ctx.lineTo(trace.x + STEP, y); ctx.stroke();
  trace.x += STEP; trace.y = y;
};

export function LiveDemo({ view }: Needs<{}, { liveSeries(): AsyncGenerator<number, void> }>) {
  const canvas = useCanvas();
  const trace = useRef<Trace>({ x: 0, y: 0, width: 0 }).current;
  const t = useSay();
  const last = useRef<number | null>(null);
  const series = useAction(view.actions.liveSeries, {
    onData(value) {
      last.current = value;
      if (trace.x === 0 || trace.x + STEP > trace.width) {
        trace.x = 0;
        canvas.draw((ctx, size) => { grid(ctx, size); segment(ctx, size, trace, value); });
      } else {
        canvas.append((ctx, size) => segment(ctx, size, trace, value));
      }
    },
  });
  const running = series.pending;
  const toggle = () => {
    if (running) series.cancel();
    else { trace.x = 0; series.run(); }
  };
  return (
    <>
      <canvas data-testid="lab-live-canvas" ref={canvas} aria-label={t(labels.liveTrace)} className="h-32 rounded-xl bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-live-toggle" size="sm" onClick={toggle} label={t(running ? labels.pause : labels.play)} />
        <Readout testId="lab-live-value" state={`value=${running ? 'live' : last.current ?? 'none'}`}>{t(readouts.live(running, last.current))}</Readout>
      </view>
    </>
  );
}

const grid = (ctx: CanvasContext, { width, height }: CanvasSize) => {
  ctx.strokeStyle = 'line'; ctx.setLineDash([2, 4]);
  for (const f of [0.25, 0.5, 0.75]) {
    ctx.beginPath(); ctx.moveTo(0, height * f); ctx.lineTo(width, height * f); ctx.stroke();
  }
};

// A bar and a ring with a value a screen reader hears as a share, and both with none.
export function ProgressDemo() {
  const done = useLocal(40);
  const t = useSay();
  return (
    <>
      <ProgressBar value={done.value} label="Upload" testId="lab-progress-bar" />
      <ProgressBar label="Syncing" testId="lab-progress-busy" />
      <view className="flex-row gap-4 items-center">
        <ProgressRing value={done.value} label="Storage" valueText={`${done.value} of 100 GB`} testId="lab-progress-ring" />
        <ProgressRing label="Connecting" testId="lab-progress-spin" />
        <Button variant="primary" data-testid="lab-progress-more" size="sm" onClick={() => done.set(Math.min(100, done.value + 20))} label={t(labels.more)} />
      </view>
    </>
  );
}

const field = 'px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm';

// A radio group, a stepped slider, a slider styled by its parts, two switches and a growing field.
export function ControlsDemo() {
  const size = useLocal('m');
  const volume = useLocal(40);
  const scrub = useLocal(30);
  const power = useLocal(false);
  const notes = useLocal('');
  const t = useSay();
  const [small, medium, large, extra] = t(labels.sizes).split('|');
  return (
    <>
      <view role="radiogroup" data-testid="lab-controls-size" aria-label={t(labels.size)} className="gap-1 text-sm">
        {[{ value: 's', label: small }, { value: 'm', label: medium }, { value: 'l', label: large }, { value: 'xl', label: extra, disabled: true }].map(option => (
          <button key={option.value} role="radio" aria-checked={size.value === option.value} disabled={option.disabled}
            data-testid={`lab-controls-size-${option.value}`} onClick={() => size.set(option.value)}
            className="flex-row items-center gap-2 py-1 rounded-control focus-visible:ring-2 focus-visible:ring-focus disabled:text-faint">
            <view className={size.value === option.value ? 'size-4 rounded-full border-4 border-accent-solid' : 'size-4 rounded-full border border-line-strong'} />
            <text>{option.label}</text>
          </button>
        ))}
      </view>
      <slider data-testid="lab-controls-volume" bind={volume} min={0} max={100} step={10} aria-label={t(labels.volume)} />
      <slider data-testid="lab-controls-scrub" bind={scrub} max={180} secondaryValue={Math.min(180, scrub.value + 45)} aria-label={t(labels.scrub)}
        aria-valuetext={t(labels.scrubTime(`${Math.floor(scrub.value / 60)}:${String(scrub.value % 60).padStart(2, '0')}`, '3:00'))}
        className="text-accent-solid px-0 track:h-[3px] active:track:h-[6px] thumb:size-0 active:thumb:size-4 focus-visible:thumb:size-4 focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus" />
      <switch data-testid="lab-controls-power" bind={power} aria-label={t(labels.power)} className="text-sm track:w-11 track:h-6 checked:track:bg-accent-solid thumb:size-5 active:thumb:w-6">{t(labels.power)}</switch>
      <switch data-testid="lab-controls-locked" value disabled onChange={() => {}} aria-label={t(labels.lockedOn)} className="text-sm">{t(labels.lockedOn)}</switch>
      <textarea data-testid="lab-controls-notes" bind={notes} rows={3} maxRows={6} aria-label={t(labels.notes)} placeholder={t(labels.severalLines)} className={field} />
      <Readout testId="lab-controls-values" state={`size=${size.value} volume=${volume.value} notes=${notes.value.length}`}>
        {t(readouts.controls(size.value, volume.value, notes.value.length))}
      </Readout>
    </>
  );
}

// A `<select>` draws no chevron of its own: the field keeps one in its end padding, as Liuli's Select does.
const selectField = 'ps-3 pe-10 py-2 rounded-lg border border-line-strong bg-surface text-sm';
const SelectChevron = () => (
  <view aria-hidden className="absolute inset-y-0 end-3 flex-row items-center pointer-events-none">
    <vector paths={[{ d: 'M5 9L12 16L19 9', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }]} className="shrink-0 size-5 text-muted" />
  </view>
);

// One select with an option that cannot be chosen, and a narrow one whose long label stays on one line.
export function SelectDemo() {
  const plan = useLocal('');
  const billing = useLocal('q');
  const t = useSay();
  const [monthly, quarterly, yearly] = t(labels.plans).split('|');
  const [long, short] = t(labels.billings).split('|');
  return (
    <>
      <view className="relative">
        <select data-testid="lab-input-plan" bind={plan} aria-label={t(labels.billingPlan)} placeholder={t(labels.choosePlan)} className={selectField}
          options={[{ value: 'monthly', label: monthly }, { value: 'quarterly', label: quarterly, disabled: true }, { value: 'yearly', label: yearly }]} />
        <SelectChevron />
      </view>
      <view className="relative w-40">
        <select data-testid="lab-controls-billing" bind={billing} aria-label={t(labels.billing)} className={selectField}
          options={[{ value: 'q', label: long }, { value: 'm', label: short }]} />
        <SelectChevron />
      </view>
      <Readout testId="lab-select-values" state={`plan=${plan.value} billing=${billing.value}`}>{t(readouts.select(plan.value, billing.value))}</Readout>
    </>
  );
}

// A compound control: the group provides size and selection; options read them, here as rows of an rtl List.
type ChoiceState = { size: 'sm' | 'md'; picked: Local<string> | null; menu: string };
const ChoiceGroup = createContext<ChoiceState>({ size: 'md', picked: null, menu: '' });
const choices = Object.freeze(['alpha', 'beta', 'gamma']);

export function SharedDemo() {
  const size = useLocal<'sm' | 'md'>('md');
  const picked = useLocal('alpha');
  const menu = useId();
  const t = useSay();
  return (
    <>
      <view className="flex-row gap-2">
        <Button data-testid="lab-choices-size" size="sm" variant="secondary" onClick={() => size.set(size.value === 'md' ? 'sm' : 'md')} label={t(labels.changeSize)} />
      </view>
      <popover id={menu} aria-label={t(labels.choiceMenu)} data-testid="lab-choices-menu" className="p-3 rounded-lg bg-surface border border-line">
        <text id="lab-choices-menu-text">{`menu for ${picked.value}`}</text>
      </popover>
      <ChoiceGroup.Provider value={{ size: size.value, picked, menu }}>
        <view dir="rtl">
          <List data-testid="lab-choices-list" className="h-36 rounded-lg border border-line" items={choices} getKey={item => item}
            renderItem={item => <Choice value={item} />} />
        </view>
      </ChoiceGroup.Provider>
    </>
  );
}

function Choice({ value }: { value: string }) {
  const group = useContext(ChoiceGroup);
  const id = useId();
  const on = group.picked?.value === value;
  return (
    <view className="flex-row items-center border-b border-line">
      <button id={id} data-testid={`lab-choice-${value}`} onClick={() => group.picked?.set(value)}
        className={`grow flex-row justify-between px-3 ${group.size === 'sm' ? 'py-1 text-xs' : 'py-3 text-sm'} ${on ? 'bg-accent-soft' : ''}`}>
        <text data-testid={`lab-choice-${value}-label`}>{value}</text>
        <text data-testid={`lab-choice-${value}-state`}>{`${group.size}${on ? ' on' : ''}`}</text>
      </button>
      <button data-testid={`lab-choice-${value}-more`} popoverTarget={group.menu} aria-label={`More for ${value}`} className="px-3 py-2 text-sm">⋯</button>
    </view>
  );
}

// Fragments add no box: the terms sit directly in the column, and a keyed group moves as one.
export function PiecesDemo() {
  const words = useLocal([['GPU', 'draws the page'], ['View', 'describes it'], ['Logic', 'owns the data']]);
  const note = useLocal(false);
  const t = useSay();
  return (
    <>
      <view className="flex-row gap-2">
        <Button variant="primary" data-testid="lab-fragments-rotate" size="sm" onClick={() => words.set([...words.value.slice(1), words.value[0]])} label={t(labels.rotate)} />
        <Button data-testid="lab-fragments-note" size="sm" variant="secondary" onClick={() => note.set(!note.value)} label={t(note.value ? labels.hideNote : labels.showNote)} />
      </view>
      <view data-testid="lab-fragments-list" className="gap-1">
        {note.value && <text data-testid="lab-fragments-hint" className="text-xs">{t(labels.pieceNote)}</text>}
        {words.value.map(([word, meaning]) => <Fragment key={word}><Term word={word} meaning={meaning} /></Fragment>)}
      </view>
    </>
  );
}

/** The Drawing, Media, Web pages and Controls & composition groups: every demo the text table names, drawn by its body. */
export const drawingDemos = {
  gradients: GradientsDemo,
  borders: BordersDemo,
  rings: RingsDemo,
  vectors: VectorsDemo,
  transforms: TransformsDemo,
  plot: PlotDemo,
  scatter: ScatterDemo,
  sketch: SketchDemo,
  card: CardDemo,
  live: LiveDemo,
  scratch: ScratchDemo,
  kaleidoscope: KaleidoscopeDemo,
  calls: CallsDemo,
};
export const mediaDemos = {
  video: VideoDemo,
};
export const webDemos = {
  webview: WebViewDemo,
  webScheme: WebSchemeDemo,
  webScroll: WebScrollDemo,
  webDrags: WebDragsDemo,
  webMotion: WebMotionDemo,
};
// The card navigates; the button inside it is its own control and keeps the press to itself.
export function BlockLinkDemo() {
  const liked = useLocal(false);
  const t = useSay();
  return (
    <>
      <link data-testid="lab-block-link-card" to={{ page: 'motion-target' }}
        className="flex-row items-center gap-3 p-3 rounded-xl bg-surface-raised border border-line transition-colors duration-150 hover:bg-surface-sunken active:bg-accent-soft focus-visible:ring-2 focus-visible:ring-accent">
        <view className="w-12 h-12 rounded-lg bg-accent-solid items-center justify-center">
          <vector paths={[{ d: 'M5 3L19 12L5 21Z', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }]} className="shrink-0 w-6 h-6 text-on-accent-solid" />
        </view>
        <view className="flex-1 gap-0.5">
          <text className="text-sm font-semibold">{t(labels.cardTitle)}</text>
          <text className="text-xs text-muted">{t(labels.cardLine)}</text>
        </view>
        <button data-testid="lab-block-link-like" aria-pressed={liked.value} onClick={() => liked.set(!liked.value)}
          className={`px-3 h-9 rounded-full text-xs font-semibold active:opacity-70 ${liked.value ? 'bg-accent-solid text-on-accent-solid' : 'bg-surface-sunken'}`}>
          {t(liked.value ? labels.liked : labels.like)}
        </button>
      </link>
      <Readout testId="lab-block-link-state" state={`liked=${liked.value}`}>{t(readouts.liked(liked.value))}</Readout>
    </>
  );
}

export const controlDemos = {
  controls: ControlsDemo,
  blockLink: BlockLinkDemo,
  select: SelectDemo,
  shared: SharedDemo,
  pieces: PiecesDemo,
  progress: ProgressDemo,
};
