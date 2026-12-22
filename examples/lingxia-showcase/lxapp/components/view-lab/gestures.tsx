// Gestures & pointer demos of the View catalogue: each is the body of one demo.
import { Fragment, useElement, useEnv, useLocal, type PointerInputEvent } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

// A card the finger moves along its track: it springs to the nearest of three points, a flick
// carries it one on; arrows and assistive tech step it, and `bind` follows where it lands.
// A box read in render and a pointer scrubbed over it: the marker follows x, arrows and a
// screen reader step it, and a vertical drag still scrolls the page. Its reset button is also
// one of its reader actions.
export function ScrubDemo() {
  const count = 12;
  const plot = useElement();
  const at = useLocal(3);
  const last = useLocal('none');
  const width = plot.box?.width ?? 0;
  const size = plot.box ? `${plot.box.width}x${plot.box.height}` : null;
  const t = useSay();
  return (
    <>
      <view ref={plot} data-testid="lab-scrub-plot" pointerAxis="x" aria-label={t(labels.month)} aria-valuenow={at.value} aria-valuemin={0} aria-valuemax={count - 1}
        aria-valuetext={`Month ${at.value + 1}`} aria-actions="lab-scrub-start"
        onPointer={event => {
          if (event.phase !== 'leave' && event.phase !== 'cancel' && event.width > 0)
            at.set(Math.max(0, Math.min(count - 1, Math.floor(event.x / event.width * count))));
          last.set(`${event.phase} ${event.pointerType}`);
        }}
        onAdjust={({ direction }) => {
          at.set(direction === 'increment' ? Math.min(count - 1, at.value + 1) : Math.max(0, at.value - 1));
          last.set(`${direction} keyboard`);
        }}
        className="flex-row h-24 rounded-xl bg-surface-sunken">
        <view style={{ width: width ? (at.value + 0.5) * width / count : 0 }} />
        <view data-testid="lab-scrub-marker" className="w-0.5 self-stretch bg-accent" />
      </view>
      <Readout data-testid="lab-scrub-state" state={`box=${size ?? 'none'} at=${at.value} last=${last.value}`}>
        {t(readouts.scrub(size, at.value, last.value))}
      </Readout>
      <Button id="lab-scrub-start" data-testid="lab-scrub-start" size="sm" variant="secondary" onClick={() => at.set(0)} label={t(labels.backToStart)} />
    </>
  );
}

export function DragDemo() {
  const at = useLocal(0);
  const last = useLocal('none');
  const t = useSay();
  return (
    <>
      <view className="h-20 rounded-xl bg-surface-sunken p-2">
        <view drag="x" dragSnapPoints={[0, 112, 224]} snapBind={at} aria-label={t(labels.card)} data-testid="lab-drag-card"
          onDragStart={() => last.set('dragging')} onDragEnd={({ index }) => last.set(`released at ${index}`)}
          className="w-20 h-16 rounded-lg bg-accent items-center justify-center duration-500 ease-spring-bouncy">
          <text className="text-sm text-on-accent">{t(labels.drag)}</text>
        </view>
      </view>
      <Readout data-testid="lab-drag-state" state={`at=${at.value} last=${last.value}`}>{t(readouts.drag(at.value, last.value))}</Readout>
      <Button data-testid="lab-drag-reset" size="sm" variant="secondary" onClick={() => at.set(0)} label={t(labels.backToStart)} />
    </>
  );
}

// A panel holding a list: pulled up it opens before the list scrolls; pulled down from the list,
// the list returns to its top before the panel closes, all in one gesture.
export function DragChainDemo() {
  const at = useLocal(1);
  const t = useSay();
  return (
    <>
      <view className="h-56 rounded-xl bg-surface-sunken overflow-hidden">
        <view drag="y" dragSnapPoints={[0, 96]} snapBind={at} aria-label={t(labels.panel)} data-testid="lab-chain-panel"
          className="h-56 rounded-t-xl bg-surface-raised">
          <text data-testid="lab-chain-title" className="p-3 text-sm font-semibold">{t(labels.pullUp)}</text>
          <scroll data-testid="lab-chain-list" className="grow basis-0">
            {Array.from({ length: 20 }, (_, i) => (
              <text key={`c${i}`} data-testid={`lab-chain-row-${i + 1}`} className="px-3 py-2 text-sm border-b border-line">{`Item ${i + 1}`}</text>
            ))}
          </scroll>
        </view>
      </view>
      <Readout data-testid="lab-chain-state" state={`at=${at.value}`}>{t(readouts.chain(at.value))}</Readout>
    </>
  );
}

// A sheet with detents: dragged between half and full height, dragged off it closes, and its scrim
// fades with how much of it is on screen. Its list scrolls once the sheet is fully open.
export function DetentsDemo() {
  const open = useLocal(false);
  const detent = useLocal(1);
  const closed = useLocal(0);
  const safeBottom = useEnv().safeArea?.bottom ?? 0;
  const t = useSay();
  return (
    <>
      <view className="flex-row gap-2 items-center">
        <Button variant="primary" data-testid="lab-detents-open" onClick={() => open.set(true)} label={t(labels.openSheet)} />
        <Readout data-testid="lab-detents-state" state={`open=${open.value} at=${detent.value} closed=${closed.value}`}>{t(readouts.sheet(open.value, detent.value, closed.value))}</Readout>
      </view>
      <dialog open={open.value} onOpenChange={() => { closed.set(closed.value + 1); open.set(false); }} closedBy="any" aria-label={t(labels.places)}
        drag="y" dragSnapPoints={[0, '45%', '100%']} snapBind={detent} data-testid="lab-detents-sheet"
        style={{ paddingBottom: 16 + safeBottom }}
        className="mt-auto mb-0 w-full h-[85dvh] p-4 gap-3 rounded-t-3xl bg-surface-raised transition-transform duration-300 ease-spring starting:translate-y-full exit:translate-y-full">
        <view className="self-center w-10 h-1 rounded-full bg-line-strong" />
        <text data-testid="lab-detents-title" role="heading" aria-level={3} className="text-base font-semibold">{t(labels.places)}</text>
        <scroll data-testid="lab-detents-list" className="grow basis-0">
          {Array.from({ length: 30 }, (_, i) => <text key={`p${i}`} data-testid={`lab-detents-row-${i + 1}`} className="py-2 text-sm">{`Place ${i + 1}`}</text>)}
        </scroll>
      </dialog>
    </>
  );
}

export function SwipeRowsDemo() {
  const items = useLocal(['Groceries', 'Dentist', 'Rent']);
  const last = useLocal('none');
  const remove = (item: string) => { items.set(items.value.filter(other => other !== item)); last.set(`deleted ${item}`); };
  const t = useSay();
  return (
    <>
      <view className="overflow-hidden bg-surface">
        {items.value.map((item, index) => (
          <Fragment key={item}>
            {index > 0 && <view className="h-px bg-line" />}
            <SwipeRow item={item} onOpen={() => last.set(`opened ${item}`)} onArchive={() => last.set(`archived ${item}`)} onDelete={() => remove(item)} />
          </Fragment>
        ))}
      </view>
      <Readout data-testid="lab-swipe-state" state={`rows=${items.value.length} last=${last.value}`}>{t(readouts.rows(items.value.length, last.value))}</Readout>
    </>
  );
}

// A pager: a horizontal scroll that stops on every page (`snap-always`), its page bound both ways.
export function PagerDemo() {
  const page = useLocal(0);
  const pages = ['Morning', 'Noon', 'Evening'];
  const t = useSay();
  return (
    <>
      <scroll data-testid="lab-pager-scroll" snapBind={page} className="w-72 overflow-x-auto snap-x snap-always rounded-xl bg-surface-sunken">
        <view className="flex-row">
          {pages.map(name => (
            <view key={name} className="snap-start shrink-0 w-72 h-28 items-center justify-center">
              <text className="text-lg font-semibold">{name}</text>
            </view>
          ))}
        </view>
      </scroll>
      <view className="flex-row gap-2 items-center">
        <view className="grow"><Readout data-testid="lab-pager-state" state={`page=${page.value}`}>{t(readouts.pages(page.value))}</Readout></view>
        <Button data-testid="lab-pager-next" size="sm" variant="secondary" onClick={() => page.set((page.value + 1) % pages.length)} label={t(labels.next)} />
      </view>
    </>
  );
}

// A pressable row holding its own controls: each press goes to the innermost control under it.
export function NestedControlsDemo() {
  const opened = useLocal(0);
  const wifi = useLocal(true);
  const removed = useLocal(0);
  const t = useSay();
  return (
    <>
      <button data-testid="lab-nested-row" onClick={() => opened.set(opened.value + 1)} className="rounded-xl bg-surface-sunken px-4 py-3">
        <view className="flex-row items-center gap-3">
          <text translate="no" className="grow text-sm">Wi-Fi</text>
          <switch translate="no" data-testid="lab-nested-switch" bind={wifi} aria-label="Wi-Fi" />
          <button data-testid="lab-nested-remove" onClick={() => removed.set(removed.value + 1)} className="rounded-lg px-2 py-1 text-sm text-danger">{t(labels.remove)}</button>
        </view>
      </button>
      <Readout data-testid="lab-nested-state" state={`opened=${opened.value} wifi=${wifi.value} removed=${removed.value}`}>{t(readouts.nested(opened.value, wifi.value, removed.value))}</Readout>
    </>
  );
}

export function SwipeRow({ item, onOpen, onArchive, onDelete }: { item: string; onOpen: () => void; onArchive: () => void; onDelete: () => void }) {
  const open = useLocal(0);
  const t = useSay();
  const id = item.toLowerCase();
  const strip = 'h-full items-center-safe justify-center text-sm font-medium';
  return (
    <view className="grid *:col-start-1 *:row-start-1 h-12">
      <view className="flex-row absolute top-0 bottom-0 right-0 w-[144px]">
        <button id={`archive-${id}`} data-testid={`lab-swipe-archive-${id}`} onClick={() => { open.set(0); onArchive(); }}
          className={`${strip} w-[72px] bg-accent-solid text-on-accent-solid`}>{t(labels.archive)}</button>
        <button id={`delete-${id}`} data-testid={`lab-swipe-delete-${id}`} onClick={onDelete}
          className={`${strip} w-[72px] bg-danger-solid text-on-danger-solid`}>{t(labels.delete)}</button>
      </view>
      <button drag="x" dragSnapPoints={[0, -144, '-100%']} snapBind={open} aria-actions={`archive-${id} delete-${id}`}
        data-testid={`lab-swipe-row-${id}`} onClick={onOpen} onDragEnd={({ index }) => { if (index === 2) onDelete(); }}
        className="absolute inset-0 px-4 justify-center items-start text-start bg-surface text-sm text-text">{item}</button>
    </view>
  );
}

// A 24-point button: a finger that lands just outside it still presses it.
export function SmallTargetDemo() {
  const taps = useLocal(0);
  const t = useSay();
  return (
    <>
      <view className="flex-row items-center gap-3 p-6 rounded-xl bg-surface-sunken">
        <button data-testid="lab-small-button" aria-label={t(labels.close)} onClick={() => taps.set(taps.value + 1)}
          className="w-6 h-6 rounded-md bg-accent-solid active:bg-accent-solid-pressed" />
      </view>
      <Readout data-testid="lab-small-state" state={`taps=${taps.value}`}>{t(readouts.taps(taps.value))}</Readout>
    </>
  );
}

// Pointer crossings on nested boxes, as a sequence: O is the outer box, I the button inside it.
export function HoverDemo() {
  const crossings = useLocal('');
  const cross = (mark: string) => () => crossings.set(crossings.value + mark);
  const t = useSay();
  return (
    <view data-testid="lab-crossing" onPointerEnter={cross('O+')} onPointerLeave={cross('O-')} className="flex-row items-center gap-3 p-3 rounded-xl border border-line">
      <button data-testid="lab-crossing-inner" aria-label={t(labels.clear)} onPointerEnter={cross('I+')} onPointerLeave={cross('I-')} onClick={() => crossings.set('')}
        className="rounded-lg px-3 py-1.5 bg-surface-sunken hover:bg-accent-soft text-sm">{t(labels.clear)}</button>
      <Readout data-testid="lab-crossing-log" state={crossings.value || 'none'}>{t(readouts.crossings(crossings.value))}</Readout>
    </view>
  );
}

// Pull to refresh belongs to a whole page, so the demo is a page of its own.
export function PullDemo() {
  const t = useSay();
  return (
    <view className="flex-row">
      <Button data-testid="lab-pull-open" size="sm" variant="secondary" to={{ page: 'pull-to-refresh' }} label={t(labels.openPull)} />
    </view>
  );
}

/** The Gestures and the Pointer & touch groups: every demo the text table names, drawn by its body. */
export const gestureDemos = {
  stops: DragDemo,
  chain: DragChainDemo,
  sheet: DetentsDemo,
  rows: SwipeRowsDemo,
  pages: PagerDemo,
  pull: PullDemo,
};
// A stage that zooms by every source and pans by the wheel; a finger left from a pinch moves it.
export function PinchDemo() {
  const zoom = useLocal(1);
  const pan = useLocal({ x: 0, y: 0 });
  const last = useLocal('none');
  const t = useSay();
  const clamp = (value: number) => Math.min(4, Math.max(1, value));
  return (
    <>
      <view data-testid="lab-pinch-stage" aria-label={t(labels.photo)} className="h-48 rounded-xl overflow-hidden bg-surface-sunken items-center justify-center"
        onPinch={event => {
          if (event.phase === 'move') {
            zoom.set(clamp(zoom.value * event.scale));
            pan.set({ x: pan.value.x + event.panX, y: pan.value.y + event.panY });
          }
          last.set(`${event.phase} ${event.source}`);
        }}
        onWheel={event => {
          if (event.phase === 'move') pan.set({ x: pan.value.x - event.deltaX, y: pan.value.y - event.deltaY });
          last.set(`wheel ${event.phase}`);
        }}
        onPointer={event => {
          if (event.phase === 'up' && event.taps === 2) zoom.set(zoom.value > 1 ? 1 : 2);
          else if (event.phase === 'down' || event.phase === 'up' || event.phase === 'cancel') last.set(`pointer ${event.phase}`);
        }}>
        <view data-testid="lab-pinch-picture" className="w-24 h-24 rounded-lg bg-accent"
          style={{ translate: [pan.value.x, pan.value.y], scale: zoom.value }} />
      </view>
      <Readout data-testid="lab-pinch-state" state={`zoom=${zoom.value.toFixed(2)} last=${last.value}`}>
        {t(readouts.pinch(zoom.value.toFixed(2), last.value))}
      </Readout>
      <Button data-testid="lab-pinch-reset" size="sm" variant="secondary" onClick={() => { zoom.set(1); pan.set({ x: 0, y: 0 }); }} label={t(labels.backToStart)} />
    </>
  );
}

// Every finger on the pads is its own pointer: the readout lists the ids held.
export function PadsDemo() {
  const held = useLocal<number[]>([]);
  const t = useSay();
  return (
    <>
      <view data-testid="lab-pads" aria-label={t(labels.twoPads)} multiPointer className="flex-row h-32 gap-2"
        onPointer={({ phase, pointerId }) => {
          if (phase === 'down') held.set([...held.value, pointerId].sort());
          else if (phase === 'up' || phase === 'cancel') held.set(held.value.filter(id => id !== pointerId));
        }}>
        <view className="flex-1 rounded-xl bg-accent-soft" />
        <view className="flex-1 rounded-xl bg-accent-soft" />
      </view>
      <Readout data-testid="lab-pads-state" state={`held=${held.value.join(',') || 'none'}`}>
        {t(readouts.pads(held.value.join(', ') || 'none'))}
      </Readout>
    </>
  );
}

// A box that takes the wheel from the page around it, vertical only: the page still scrolls sideways.
export function WheelDemo() {
  const moved = useLocal(0);
  const last = useLocal('none');
  const t = useSay();
  return (
    <>
      <view data-testid="lab-wheel-box" pointerAxis="y" className="h-24 rounded-xl bg-surface-sunken items-center justify-center"
        onWheel={event => {
          if (event.phase === 'move') moved.set(moved.value + event.deltaY);
          last.set(event.momentum ? 'glide' : event.phase);
        }}>
        <text className="text-sm text-muted tabular-nums">{Math.round(moved.value)}</text>
      </view>
      <Readout data-testid="lab-wheel-state" state={`moved=${Math.round(moved.value)} last=${last.value}`}>
        {t(readouts.wheel(Math.round(moved.value), last.value))}
      </Readout>
    </>
  );
}

// A button held to record, clicked to toggle; and pager pages that hear taps and holds but keep
// no axis, so every swipe still pages.
export function HoldDemo() {
  const held = useLocal(false);
  const clicks = useLocal(0);
  const page = useLocal(0);
  const last = useLocal('none');
  const t = useSay();
  const hear = (event: PointerInputEvent) => {
    if (event.phase === 'hold') held.set(true);
    else if (event.phase === 'up' || event.phase === 'cancel') held.set(false);
    if (event.phase !== 'move') last.set(event.phase);
  };
  return (
    <>
      <button data-testid="lab-hold-button" pointerHold onPointer={hear} onClick={() => clicks.set(clicks.value + 1)}
        className={`rounded-xl px-4 py-3 items-center text-sm font-medium ${held.value ? 'bg-accent-solid text-on-accent-solid' : 'bg-accent-soft text-text'}`}>
        {t(held.value ? labels.recording : labels.holdToRecord)}
      </button>
      <scroll data-testid="lab-hold-pager" snapBind={page} className="w-72 overflow-x-auto snap-x snap-always rounded-xl bg-surface-sunken">
        <view className="flex-row">
          {['One', 'Two'].map(name => (
            <view key={name} data-testid={`lab-hold-page-${name.toLowerCase()}`} pointerAxis="none" pointerHold onPointer={hear}
              className="snap-start shrink-0 w-72 h-28 items-center justify-center">
              <text className="text-lg font-semibold">{name}</text>
            </view>
          ))}
        </view>
      </scroll>
      <Readout data-testid="lab-hold-state" state={`held=${held.value} clicks=${clicks.value} page=${page.value} last=${last.value}`}>
        {t(readouts.hold(held.value, clicks.value, page.value, last.value))}
      </Readout>
    </>
  );
}

export const pointerDemos = {
  pointer: ScrubDemo,
  small: SmallTargetDemo,
  hover: HoverDemo,
  nested: NestedControlsDemo,
  pinch: PinchDemo,
  pads: PadsDemo,
  wheel: WheelDemo,
  hold: HoldDemo,
};
