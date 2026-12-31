import { type Child, type Color, type PointerInputEvent, cx, useLocal, useRef } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { type HuapingChannelAction, useHuapingChannel } from '../channel';
import { shownColor } from '../draw/color';
import { shownBounds } from '../draw/svg';
import { linkedAt } from '../edit/act';
import { isTransparent } from '../geometry/outline';
import { huapingText } from '../i18n/text';
import { checkHeight } from '../internal/checkHeight';
import { type Camera, fitted, kept, onDrawing, panned, settledCamera, zoomStep, zoomedAt } from '../internal/camera';
import type { HuapingFonts } from '../draw/marks';
import { useLook } from '../internal/look';
import { fileNotice, NoDrawing } from '../internal/NoDrawing';
import { usePicture } from '../internal/Picture';
import { OpenAt } from '../internal/OpenAt';
import { Reach } from '../internal/Reach';
import { Sheet } from '../internal/Sheet';
import { stageRecipe as stage } from '../internal/stage.recipe';
import { spoken } from '../internal/names';
import { type LiveDrawing, useDrawing } from '../internal/useDrawing';
import { useDrawingValue } from '../internal/usePageDrawing';
import { usePictures } from '../internal/usePictures';
import { ZoomBar } from '../internal/ZoomBar';
import { type HuapingNavHandle, readOnlyCalls, tellNav, useNavBoard, useNavPlace } from '../nav';
import { type Box, boundsOf, union } from '../geometry/box';
import { PAPER } from '../schema/defaults';
import type { Drawing } from '../schema/types';
import { textOf } from '../schema/words';
import { huapingViewRecipe as r } from './HuapingView.recipe';

export { HuapingProvider, type HuapingChannelAction, type HuapingProviderProps } from '../channel';
export type { HuapingFonts } from '../draw/marks';
export { type HuapingEditorTool, type HuapingImageOptions, type HuapingNavHandle, type HuapingNavState, useHuapingNav } from '../nav';

/** What one finger does: move the drawing, or scroll the page around it. */
export type HuapingViewDragMode = 'pan' | 'scroll';

/** What a view shows: a drawing the page has, or one of the app's sources. */
export type HuapingViewSubject =
  | {
      /** A fixed drawing, from `parseDrawing`, or a file's text; null while it loads. */
      drawing: Drawing | string | null;
      channel?: never;
      drawingKey?: never;
      recoveryActions?: never;
    }
  | {
      drawing?: never;
      /** The page's `syncDrawing` action, for a drawing that changes while it is read. Defaults to the one of a `HuapingProvider` around it. */
      channel?: HuapingChannelAction;
      /** Which drawing of the app's sources to show. */
      drawingKey: string;
      /** The app's own buttons beside why the drawing cannot be shown: Open again. */
      recoveryActions?: Child;
    };

/** Props of `HuapingView`. */
export type HuapingViewProps = HuapingViewSubject & {
  /** What the drawing is, for a screen reader: "Checkout flow". Defaults to the source label, then the words in the drawing. */
  label?: string;
  /** Font families the page declares, for lettering in the drawing: `{ hand: 'Kalam, sans-serif' }`. Without one the system's fonts are used. */
  fonts?: HuapingFonts;
  /** Its height, and its place in the page: `h-80`, `grow`. */
  className?: string;
  'data-testid'?: string;
} & (HuapingViewReading | HuapingViewButton);

/** What a drawing that is read can do. */
export type HuapingViewReading = {
  /** What dragging with one finger does. `scroll` leaves it, and the wheel, to the page around a drawing that sits in a text; two fingers, or dragging with a mouse, still move it. @default 'pan' */
  dragMode?: HuapingViewDragMode;
  /** Opens the link of an element that was pressed. Without it links do nothing and are not marked. */
  onLinkClick?: (href: string, details: { readonly elementId: string }) => void;
  /** From `useHuapingNav()`: moves the view and takes a picture from the page's own buttons, and tells the zoom. */
  nav?: HuapingNavHandle;
  /** An element to open at, once: where an agent's change landed (a tool result's `page`). The view then goes where the person moves it. */
  openAt?: string;
  /** Whether the board shows its zoom controls. Give false when the page has its own, through `nav`. @default true */
  hasZoomBar?: boolean;
  onClick?: undefined;
};

/** A drawing that is one button, as in a gallery. */
export type HuapingViewButton = {
  /** Makes the drawing one button: it then shows all of itself and takes no other gesture. Its name is `label`. */
  onClick: () => void;
  dragMode?: never;
  onLinkClick?: never;
  nav?: never;
  openAt?: never;
  hasZoomBar?: never;
};

const nobody: ReadonlySet<string> = new Set();
const THUMBNAIL_EDGE = { left: 12, top: 12, right: 12, bottom: 12 };
/** How far a finger may slip and still press. */
const SLIP = 8;
/** A touch this soon after a pinch is the finger the pinch left behind, which presses nothing. */
const AFTER_PINCH_MS = 500;

/** A hand-drawn drawing, read: pan, zoom, fit, press a link. */
export function HuapingView(props: HuapingViewProps) {
  useNavPlace(props.onClick ? undefined : props.nav);
  return props.drawingKey === undefined ? <FixedBoard {...props} drawing={props.drawing ?? null} /> : <LiveBoard {...props} drawingKey={props.drawingKey} />;
}

function FixedBoard({ drawing: value, ...props }: BoardProps & { drawing: Drawing | string | null }) {
  const { drawing, hasFailed } = useDrawingValue(value);
  if (drawing) return <Board {...props} drawing={drawing} />;
  return <view className={cx(r.root.base, props.className)} data-testid={props['data-testid']}><NoDrawing live={{ hasFailed: false, isMissing: hasFailed, retry: () => Promise.resolve() }} /></view>;
}

type BoardProps = Omit<HuapingViewProps, 'drawing' | 'channel' | 'drawingKey'>;

function LiveBoard({ channel, drawingKey, ...props }: BoardProps & { channel?: HuapingChannelAction; drawingKey: string }) {
  const live = useDrawing(useHuapingChannel(channel), drawingKey, 'reader');
  if (live.drawing) return <Board key={drawingKey} {...props} drawing={live.drawing} label={props.label ?? live.state?.label} live={live} />;
  return (
    <view className={cx(r.root.base, props.className)} data-testid={props['data-testid']}>
      <NoDrawing live={live} actions={props.recoveryActions} />
    </view>
  );
}

type OpenProps = BoardProps & { drawing: Drawing; live?: LiveDrawing };

function Board(props: OpenProps) {
  return props.onClick ? <Thumbnail {...props} onClick={props.onClick} /> : <OpenBoard {...props} />;
}

const summaries = new WeakMap<Drawing, string>();
/** What a screen reader says the drawing is, made once and not with every step of a pan. */
function summed(drawing: Drawing): string {
  let summary = summaries.get(drawing);
  if (summary === undefined) summaries.set(drawing, (summary = spoken(textOf(drawing))));
  return summary;
}

/** The whole drawing as one button. */
function Thumbnail({ drawing, label, fonts, onClick, className, 'data-testid': testId }: BoardProps & { drawing: Drawing; onClick: () => void }) {
  const size = useLocal({ width: 0, height: 0 });
  const camera = useLocal<Camera | null>(null);
  const { look, shapes } = useLook(drawing, fonts);
  const { pictures, count } = usePictures(drawing);
  const { elements } = drawing;
  const rest = fitted(shownBounds(elements), size.value, 1, THUMBNAIL_EDGE);
  return (
    <view
      className={cx(r.root.base, className)}
      style={isTransparent(look.paper) ? undefined : { backgroundColor: shownColor(look.paper, look.isDark, PAPER) as Color }}
      onLayout={({ width, height }) => {
        checkHeight('HuapingView', { width, height });
        if (width !== size.value.width || height !== size.value.height) size.set({ width, height });
      }}
    >
      <Sheet elements={elements} hidden={nobody} faded={nobody} camera={camera} rest={rest} size={size.value} look={look} shapes={shapes} pictures={pictures} pictureCount={count} />
      <button aria-label={label ?? huapingText('@huaping.summary', { text: summed(drawing) })} data-testid={testId} className={stage.press} onClick={onClick} />
    </view>
  );
}

function OpenBoard({ drawing, label, fonts, dragMode = 'pan', onLinkClick, onClick, nav, openAt, hasZoomBar = true, className, live, recoveryActions, 'data-testid': testId }: OpenProps) {
  const missing = live?.missing ?? (live?.isGone ? undefined : live?.state?.missing);
  const words = missing && fileNotice(missing);
  // Null while the whole drawing is shown: it then follows the box and the drawing as they change.
  const camera = useLocal<Camera | null>(null);
  const size = useLocal({ width: 0, height: 0 });
  const cursor = useLocal<'link' | 'pan' | 'panning'>('pan');
  const pinchedAt = useRef(-Infinity);
  const drag = useRef<{ x: number; y: number; isMoved: boolean } | null>(null);
  const bounds = useRef<{ elements: Drawing['elements']; box: ReturnType<typeof shownBounds> } | null>(null);
  const { look, shapes } = useLook(drawing, fonts);
  const { pictures, count, isComing } = usePictures(drawing);
  const { elements } = drawing;
  if (bounds.current?.elements !== elements) {
    const isFirst = bounds.current === null;
    bounds.current = { elements, box: shownBounds(elements) };
    // A drawing that grew is shown smaller. The page hears of it once this render is done.
    if (nav && !isFirst) void Promise.resolve().then(() => { if (!camera.value && size.value.width) tellNav(nav, { zoom: fitted(bounds.current!.box, size.value).zoom }); });
  }
  const { box } = bounds.current;
  const rest = fitted(box, size.value);
  const at = () => camera.value ?? rest;
  const move = (next: Camera) => camera.set(kept(next, box, size.value));
  /** A move that is done, which the page may follow. */
  const settle = (next: Camera | null) => {
    if (next) move(next);
    else camera.set(null);
    tellNav(nav, { zoom: (next ?? rest).zoom });
  };
  const { toImage, node: picture } = usePicture(() => elements, look, shapes, pictures, isComing);
  const opened = useRef<string | undefined>(undefined);
  const showBox = (around: Box) => settle(fitted(around, size.value));
  const zoomTo = (zoom: number) => settle(settledCamera(zoomedAt(at(), size.value.width / 2, size.value.height / 2, zoom / at().zoom)));
  const boxAround = (ids: string | Iterable<string>) => {
    const all = new Set(ids);
    return union(elements.filter(({ id, isDeleted }) => all.has(id) && !isDeleted).map(boundsOf));
  };
  const show = (ids: string | Iterable<string>) => {
    const around = boxAround(ids);
    if (around) showBox(around);
  };
  const refused = useLocal(false);
  const target = {
    ...readOnlyCalls(problem => { if (live) live.tell(problem); else refused.set(true); }),
    toImage,
    fit: () => settle(null),
    show,
    showBox,
    setZoom: zoomTo,
  };
  const arrive = useNavBoard(nav, target);

  const linkAt = (x: number, y: number) => (onLinkClick ? linkedAt(elements, onDrawing(at(), x, y), SLIP / at().zoom) : null);

  const onPointer = (event: PointerInputEvent) => {
    const { phase, x, y } = event;
    // A mouse scrolls the page with its wheel, so its drag is always the drawing's.
    const canPan = dragMode === 'pan' || event.pointerType === 'mouse';
    if (phase === 'hover') {
      const next = linkAt(x, y) ? 'link' : 'pan';
      if (next !== cursor.value) cursor.set(next);
    } else if (phase === 'down') drag.current = { x, y, isMoved: event.pointerType === 'touch' && event.timeStamp - pinchedAt.current < AFTER_PINCH_MS };
    else if (phase === 'move' && drag.current) {
      const { x: fromX, y: fromY, isMoved } = drag.current;
      if (!isMoved && Math.hypot(x - fromX, y - fromY) < (event.pointerType === 'mouse' ? 3 : SLIP)) return;
      if (canPan) {
        if (!isMoved) cursor.set('panning');
        move(panned(at(), x - fromX, y - fromY));
      }
      drag.current = { x, y, isMoved: true };
    } else if (phase === 'up' || phase === 'cancel') {
      const isPress = phase === 'up' && drag.current !== null && !drag.current.isMoved;
      if (drag.current?.isMoved && canPan) cursor.set('pan');
      drag.current = null;
      if (!isPress) return;
      const element = linkAt(x, y);
      if (element?.link) onLinkClick?.(element.link, { elementId: element.id });
      else if (event.taps === 2) {
        if (camera.value) settle(null);
        else settle(settledCamera(zoomedAt(rest, x, y, 2.5)));
      }
    }
  };

  const paper = shownColor(look.paper, look.isDark, PAPER);
  return (
    <view
      className={cx(r.root.base, className)}
      data-testid={testId}
      style={isTransparent(look.paper) ? undefined : { backgroundColor: paper as Color }}
      onLayout={({ width, height }) => {
        checkHeight('HuapingView', { width, height });
        const isFirst = !size.value.width;
        if (width !== size.value.width || height !== size.value.height) size.set({ width, height });
        const first = isFirst && openAt !== undefined ? boxAround([openAt]) : null;
        if (isFirst) opened.current = openAt;
        const { zoom } = fitted(first ?? box, { width, height });
        if (first) camera.set(kept(fitted(first, { width, height }), box, { width, height }));
        arrive({ readOnly: true, tool: 'hand', zoom });
        if (first || !camera.value) tellNav(nav, { zoom });
      }}
    >
      {picture}
      {openAt !== undefined && size.value.width > 0 && <OpenAt id={openAt} opened={opened} onOpen={id => show([id])} />}
      <Sheet elements={elements} hidden={nobody} faded={nobody} camera={camera} rest={rest} size={size.value} look={look} shapes={shapes} pictures={pictures} pictureCount={count} />
      <view
        role="group"
        aria-label={label ?? huapingText('@huaping.summary', { text: summed(drawing) })}
        className={cx(r.board.base, r.board[cursor.value])}
        onPointer={onPointer}
        pointerAxis={dragMode === 'pan' ? 'both' : 'none'}
        onPinch={({ phase, x, y, scale, panX, panY, timeStamp }) => {
          pinchedAt.current = timeStamp;
          const next = zoomedAt(panned(at(), panX, panY), x, y, scale);
          if (phase === 'end' || phase === 'cancel') settle(settledCamera(next));
          else move(next);
        }}
        onWheel={dragMode === 'pan' ? ({ deltaX, deltaY }) => move(panned(at(), -deltaX, -deltaY)) : undefined}
      />
      <Reach elements={elements} camera={camera} rest={rest} size={size.value} onLinkClick={onLinkClick} onBack={box === null ? undefined : () => settle(null)} testId={testId} />
      {box === null && (
        <view className={stage.notice}>
          <text className={stage.noticeText}>{huapingText('@huaping.empty')}</text>
        </view>
      )}
      {(words || live?.isLost || live?.isGone) && (
        <view role="status" className={r.lost.base} data-testid={testId && `${testId}-lost`}>
          <text className={r.lost.text}>{words ? words.title + ' ' + words.description : huapingText(live?.isGone ? '@huaping.gone' : '@huaping.lostReader')}</text>
          {live?.isLost && !live.isGone && <Button size="sm" variant="secondary" label={huapingText('@huaping.reconnect')} clickAction={live.retry} />}
          {recoveryActions}
        </view>
      )}
      {!words && !live?.isLost && !live?.isGone && (refused.value || live?.problem?.code === 'READ_ONLY') && (
        <view role="alert" className={r.lost.base}>
          <text className={r.lost.text}>{huapingText('@huaping.problem', { code: 'READ_ONLY', by: 'none', name: '' })}</text>
          <Button size="sm" variant="ghost" label={huapingText('@huaping.dismiss')} onClick={() => { if (live) live.dismiss(); else refused.set(false); }} />
        </view>
      )}
      {hasZoomBar && box !== null && (
        <view className={r.zoom.base}>
          <ZoomBar
            camera={camera}
            rest={rest}
            testId={testId && `${testId}-zoom`}
            onFit={() => settle(null)}
            onActual={() => zoomTo(1)}
            onStep={direction => zoomTo(zoomStep(at().zoom, direction))}
          />
        </view>
      )}
    </view>
  );
}
