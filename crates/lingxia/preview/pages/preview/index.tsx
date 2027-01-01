// The desktop media preview: `lx.media.preview` over a window. Rust owns the session (the items,
// which one shows, the timers and how it ends); this page draws `data` and reports what the person
// and the media do. Every report names its session and item, so one from a page behind is ignored.
import { useKeyCommand, useLocal, useVideo, type PinchEvent, type Video } from '@lingxia/view';

type Item = { src: string; kind: 'image' | 'video'; rotation: number; fit: 'contain' | 'cover' | 'fill' };
type Labels = { label: string; close: string; previous: string; next: string; play: string; pause: string; failed: string };
type Data = {
  session: number;
  items: Item[];
  index: number;
  /** Bumped to show the item in view again from its start. */
  epoch: number;
  showIndex: boolean;
  /** One video that loops by itself: it never ends. */
  loopOne: boolean;
  labels: Labels;
};
type At = { session: number; index: number };
type View = {
  data: Data | { session: 0 };
  actions: {
    go: (at: At) => Promise<null>;
    loaded: (at: At) => Promise<null>;
    ended: (at: At) => Promise<null>;
    failed: (at: At & { message: string }) => Promise<null>;
    close: (at: { session: number }) => Promise<null>;
  };
};

const line = (d: string) => ({ d, fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' }) as const;
const glyphs = {
  close: [line('M6 6l12 12M18 6L6 18')],
  previous: [line('M15 5l-7 7 7 7')],
  next: [line('M9 5l7 7-7 7')],
  play: [{ d: 'M8 5.5v13l10.5-6.5z', fill: 'currentColor' }],
  pause: [{ d: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z', fill: 'currentColor' }],
} as const;

const fits = { contain: 'object-contain', cover: 'object-cover', fill: 'object-fill' } as const;
const button = 'size-11 items-center justify-center rounded-full bg-media/60 text-on-media hover:bg-media/80 active:bg-media focus-visible:ring-2 focus-visible:ring-on-media';

function Glyph({ name }: { name: keyof typeof glyphs }) {
  return <vector aria-hidden paths={glyphs[name]} viewBox={[0, 0, 24, 24]} className="size-6" />;
}

const clock = (seconds: number) => {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
};

// A picture shown whole; pinch, Ctrl + wheel or a trackpad zooms it, and the zoom's pan moves it.
function Picture({ item, at, report, failed, label }: { item: Item; at: At; report: View["actions"]; failed: string; label: string }) {
  const zoom = useLocal({ scale: 1, x: 0, y: 0 });
  const broken = useLocal(false);
  const pinch = (event: PinchEvent) => {
    if (event.phase !== 'move') return;
    zoom.set(was => {
      const scale = Math.min(4, Math.max(1, was.scale * event.scale));
      return scale === 1 ? { scale, x: 0, y: 0 } : { scale, x: was.x + event.panX, y: was.y + event.panY };
    });
  };
  const { scale, x, y } = zoom.value;
  return (
    <view onPinch={pinch} aria-label={label} className="size-full overflow-hidden items-center justify-center">
      {broken.value
        ? <text className="text-on-media/70 text-base">{failed}</text>
        : <image src={item.src} alt="" data-testid={`lx-preview-image-${at.index}`}
          onLoad={() => { void report.loaded(at); }}
          onError={event => { broken.set(true); void report.failed({ ...at, message: event.error.message ?? event.error.code }); }}
          style={{ rotate: item.rotation, scale, translate: [x, y] }}
          className={`size-full ${fits[item.fit]}`} />}
    </view>
  );
}

function Movie({ item, at, loop, report, labels }: { item: Item; at: At; loop: boolean; report: View['actions']; labels: Labels }) {
  const player: Video = useVideo();
  const playing = !player.paused && !player.ended;
  const toggle = () => { void (playing ? player.pause() : player.play()).catch(() => {}); };
  const broken = useLocal(false);
  const progress = player.duration ? Math.min(1, player.currentTime / player.duration) : 0;
  if (broken.value) return <text className="text-on-media/70 text-base">{labels.failed}</text>;
  return (
    <view className="size-full">
      <video player={player} src={item.src} autoPlay loop={loop} aria-label={labels.label} data-testid={`lx-preview-video-${at.index}`}
        onPlaying={() => { void report.loaded(at); }}
        onEnded={() => { void report.ended(at); }}
        onError={event => { broken.set(true); void report.failed({ ...at, message: event.error.message ?? event.error.code }); }}
        style={{ rotate: item.rotation }}
        className={`size-full ${fits[item.fit]}`} />
      <view className="absolute inset-x-0 bottom-0 flex-row items-center gap-3 px-4 pb-6">
        <button aria-label={playing ? labels.pause : labels.play} onClick={toggle} data-testid="lx-preview-play" className={button}>
          <Glyph name={playing ? 'pause' : 'play'} />
        </button>
        <view className="grow h-1 rounded-full bg-on-media/25 overflow-hidden">
          <view style={{ width: `${progress * 100}%` }} className="h-full bg-on-media" />
        </view>
        <text className="text-sm text-on-media tabular-nums">{`${clock(player.currentTime)} / ${clock(player.duration ?? 0)}`}</text>
      </view>
    </view>
  );
}

// ← and → step through the items, as every desktop viewer's do.
function Arrows({ go, index }: { go: (next: number) => void; index: number }) {
  useKeyCommand('ArrowLeft', () => go(index - 1));
  useKeyCommand('ArrowRight', () => go(index + 1));
  return null;
}

export function render({ data, actions }: View) {
  if (!('items' in data)) return <view className="absolute inset-0 bg-transparent" />;
  const { session, items, index, epoch, showIndex, loopOne, labels } = data;
  const go = (next: number) => { if (next !== index && next >= 0 && next < items.length) void actions.go({ session, index: next }); };
  const close = () => { void actions.close({ session }); };
  const many = items.length > 1;
  return (
    <dialog open onOpenChange={close} closedBy="closerequest" aria-label={labels.label} data-testid="lx-preview"
      className="w-full h-full rounded-none bg-media-canvas p-0">
      {many && <Arrows go={go} index={index} />}
      <scroll snapIndex={index} onSnapIndexChange={go} className="size-full overflow-x-auto snap-x snap-always">
        <view className="flex-row h-full">
          {items.map((item, place) => {
            const at = { session, index: place };
            // Only the item in view and its neighbours load; a video plays only in view.
            const near = Math.abs(place - index) <= 1;
            return (
              <view key={place === index ? `item-${place}-${epoch}` : `item-${place}`} className="w-full h-full shrink-0 snap-start items-center justify-center">
                {!near ? null
                  : item.kind === 'video'
                    ? place === index && <Movie item={item} at={at} loop={loopOne} report={actions} labels={labels} />
                    : <Picture item={item} at={at} report={actions} failed={labels.failed} label={labels.label} />}
              </view>
            );
          })}
        </view>
      </scroll>
      {/* The count at the top center and close at the top right, clear of the macOS window buttons at the top left. */}
      {/* On a capsule as the buttons are, so it reads over a light picture too. */}
      <view className="absolute inset-x-0 top-0 h-19 items-center justify-center">
        {showIndex && many && (
          <text role="status" data-testid="lx-preview-index" className="rounded-full bg-media/60 px-3 py-1 text-sm font-medium text-on-media tabular-nums">
            {`${index + 1} / ${items.length}`}
          </text>
        )}
      </view>
      <button aria-label={labels.close} onClick={close} data-testid="lx-preview-close" className={`absolute right-4 top-4 ${button}`}>
        <Glyph name="close" />
      </button>
      {many && index > 0 && (
        <button aria-label={labels.previous} onClick={() => go(index - 1)} data-testid="lx-preview-previous" className={`absolute left-4 top-1/2 -translate-y-1/2 ${button}`}>
          <Glyph name="previous" />
        </button>
      )}
      {many && index < items.length - 1 && (
        <button aria-label={labels.next} onClick={() => go(index + 1)} data-testid="lx-preview-next" className={`absolute right-4 top-1/2 -translate-y-1/2 ${button}`}>
          <Glyph name="next" />
        </button>
      )}
    </dialog>
  );
}
