import { cx, useLocal, useVideo, type Local } from '@lingxia/view';
import { useGesture, type SwipeEvent } from '../gestures/useGesture';
import { usePanZoom } from '../gestures/usePanZoom';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { PageControl } from '../PageControl/PageControl';
import { VideoPlayer } from '../VideoPlayer/VideoPlayer';
import { lightboxRecipe as r } from './Lightbox.recipe';
import { dataOf } from '../internal/data';

export type LightboxItemType = 'image' | 'video';

export interface LightboxItem {
  /** `video` plays the file or stream at `src` with its controls; a picture by default. @default 'image' */
  type?: LightboxItemType;
  src: string;
  /** What the picture or the video shows: a picture's alternative text, a video's name. */
  alt: string;
  /** A line under the picture or video, in view while it is. */
  caption?: string;
  /** A video's still before its first frame. */
  poster?: string;
}

/** Which item is in view: a View-local cell, or a value with its change handler, or neither (the lightbox holds it). */
export type LightboxBinding =
  | {
      /** A View-local cell holding which picture is in view, from 0. Set it before opening to start there. */
      bind?: Local<number>;
      value?: never;
      onChange?: never;
    }
  | {
      bind?: never;
      /** The picture in view, from 0, held by the caller: in Logic state, or to open at the one pressed. */
      value: number;
      /** Runs with the picture a swipe or a dot moves to. */
      onChange: (picture: number) => void;
    };

export type LightboxProps = LightboxBinding & {
  /** Whether it is shown. A closed lightbox renders nothing. */
  open: boolean;
  /** Called with `false` on a close request: Escape, back, the close button, a swipe down. */
  onOpenChange: (open: boolean) => void;
  /** The lightbox's accessible name: "Photos of the house". */
  label: string;
  /** Pictures and videos, one at a time. */
  items: readonly LightboxItem[];
  /** A video plays as it comes into view. Every video pauses when it leaves the view or the lightbox closes. @default false */
  autoPlay?: boolean;
  /** The close button's name: "Close". Defaults to "Close" in the page's language. */
  closeLabel?: string;
  /** Where the viewer is, written by the app, from index 0: `(index, count) => \`${index + 1} of ${count}\``. Shown at the top, and each dot's name. Defaults to "2 of 5" in the page's language. */
  itemLabel?: (index: number, count: number) => string;
  /** On a picture, pinch, a double tap or the bar's button enlarges it, up to four times, and a drag moves it around. Swiping between pictures waits until it is shown whole again. @default false */
  hasZoom?: boolean;
  /** The zoom button's name while the picture is whole: "Zoom in". Defaults to "Zoom in" in the page's language. */
  zoomInLabel?: string;
  /** The zoom button's name while it is enlarged: "Zoom out". Defaults to "Zoom out" in the page's language. */
  zoomOutLabel?: string;
  'data-testid'?: string;
};

/** How far the zoom button enlarges the picture, and the most a pinch reaches. */
const zoomStep = 2;
const maxZoom = 4;

/** Pictures and videos one at a time over the whole screen, shown whole. */
export function Lightbox({ open, onOpenChange, label, items, autoPlay = false, bind, value, onChange, closeLabel = liuliText('@liuli.close'), itemLabel = (index: number, count: number) => liuliText('@liuli.pictureOf', { page: index + 1, count }), hasZoom = false, zoomInLabel = liuliText('@liuli.zoomIn'), zoomOutLabel = liuliText('@liuli.zoomOut'), 'data-testid': testId, ...attributes }: LightboxProps) {
  const local = useLocal(0);
  const cell = bind ?? local;
  const current = onChange !== undefined ? value ?? 0 : cell.value;
  const at = Math.min(Math.max(0, Math.round(current)), Math.max(0, items.length - 1));
  const item = items[at];
  const isVideo = item?.type === 'video';
  // One player, for the video in view; the others show their still until they come into view.
  const player = useVideo();
  // A pause or play the player refuses already shows in its own controls.
  const quiet = (sent: Promise<void> | undefined) => void sent?.catch(() => {});
  const go = (next: number) => {
    if (next !== at && isVideo) quiet(player.pause());
    if (onChange !== undefined) onChange(next);
    else cell.set(next);
  };
  const follow = { snapIndex: at, onSnapIndexChange: go };
  const dotsFollow = { value: at, onChange: go };
  const swiped = (event: SwipeEvent) => { if (event.direction === 'down') close(); };
  const canZoom = hasZoom && !isVideo;
  // A new item in view, however it got there, is shown whole.
  const zoom = usePanZoom({ max: maxZoom, onSwipe: swiped, resetKey: at });
  const swipe = useGesture({ axis: 'y', onSwipe: swiped, enabled: !canZoom && !isVideo });
  const isZoomed = canZoom && zoom.zoomed;
  const close = () => { zoom.reset(); if (isVideo) quiet(player.pause()); onOpenChange(false); };
  const stage = canZoom ? zoom.props : swipe.props;
  return (
    <dialog
      open={open}
      onOpenChange={close}
      closedBy="closerequest"
      aria-label={label}
      data-testid={testId} {...dataOf(attributes)}
      className={r.panel.base}
    >
      <view className={r.bar.base}>
        <text role="status" className={r.count.base}>{items.length > 1 ? itemLabel(at, items.length) : ''}</text>
        <view className={r.actions.base}>
          {canZoom && item !== undefined && (
            <button aria-label={isZoomed ? zoomOutLabel : zoomInLabel} onClick={() => (isZoomed ? zoom.reset() : zoom.zoomBy(zoomStep))} data-testid={testId && `${testId}-zoom`} className={r.close.base}>
              <Glyph name={isZoomed ? 'zoom-out' : 'zoom-in'} className={r.closeIcon.base} />
            </button>
          )}
          <button aria-label={closeLabel} onClick={close} data-testid={testId && `${testId}-close`} className={r.close.base}>
            <Glyph name="close" className={r.closeIcon.base} />
          </button>
        </view>
      </view>
      <scroll {...follow} className={r.scroll.base}>
        <view role="list" aria-label={label} className={r.track.base}>
          {items.map((each, place) => (
            <view key={`item-${place}`} role="listitem" className={r.page.base}>
              {each.type === 'video'
                ? place === at
                  ? <VideoPlayer player={player} label={each.alt} src={each.src} poster={each.poster} autoPlay={autoPlay} data-testid={testId && `${testId}-video-${place}`} className={r.video.base} />
                  : <image src={each.poster ?? ''} alt={each.alt} className={r.image.base} />
                : (
                  // Every page keeps the same frame, so the picture in view gaining the gestures rebuilds no image.
                  <view {...(place === at ? stage : {})} aria-label={each.alt} data-testid={place === at ? testId && `${testId}-stage` : undefined} className={r.stage.base}>
                    <image src={each.src} alt="" style={place === at && canZoom ? { scale: zoom.scale, translate: [zoom.x, zoom.y] } : undefined}
                      className={place === at && zoom.settling ? cx(r.image.base, r.image.settling) : r.image.base} />
                  </view>
                )}
            </view>
          ))}
        </view>
      </scroll>
      {item?.caption !== undefined && <text className={r.caption.base}>{item.caption}</text>}
      {items.length > 1 && !isZoomed && (
        <PageControl label={label} count={items.length} {...dotsFollow} tone="on-media" itemLabel={itemLabel} data-testid={testId && `${testId}-dots`} />
      )}
    </dialog>
  );
}
