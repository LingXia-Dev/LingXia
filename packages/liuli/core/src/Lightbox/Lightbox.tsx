import { useLocal, type Local, type PointerEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { PageControl } from '../PageControl/PageControl';
import { lightboxRecipe as r } from './Lightbox.recipe';
import { dataOf } from '../internal/data';

export interface LightboxImage {
  src: string;
  /** What the picture shows. */
  alt: string;
  /** A line under the picture, in view while it is. */
  caption?: string;
}

/** Which picture is in view: a View-local cell, or a value with its change handler, or neither (the lightbox holds it). */
export type LightboxIndex =
  | {
      /** A View-local cell holding which picture is in view, from 0. Set it before opening to start there. */
      bind?: Local<number>;
      index?: never;
      onIndexChange?: never;
    }
  | {
      bind?: never;
      /** The picture in view, from 0, held by the caller: in Logic state, or to open at the one pressed. */
      index: number;
      /** Runs with the picture a swipe or a dot moves to. */
      onIndexChange: (index: number) => void;
    };

export type LightboxProps = LightboxIndex & {
  /** Whether it is shown. A closed lightbox renders nothing. */
  isOpen: boolean;
  /** Called with `false` on a close request: Escape, back, the close button. */
  onOpenChange: (isOpen: boolean) => void;
  /** The lightbox's accessible name: "Photos of the house". */
  label: string;
  images: readonly LightboxImage[];
  /** The picture it opens on when the lightbox holds it. @default 0 */
  defaultIndex?: number;
  /** The close button's name: "Close". Defaults to "Close" in the page's language. */
  closeLabel?: string;
  /** Where the viewer is, written by the app: `(page, count) => \`${page + 1} of ${count}\``. Shown at the top, and each dot's name. Defaults to "2 of 5" in the page's language. */
  pageLabel?: (page: number, count: number) => string;
  /** A button in the bar shows the picture in view at twice its size, and a drag moves it around. Swiping between pictures waits until it is shown whole again. @default false */
  hasZoom?: boolean;
  /** The zoom button's name while the picture is whole: "Zoom in". Defaults to "Zoom in" in the page's language. */
  zoomInLabel?: string;
  /** The zoom button's name while it is enlarged: "Zoom out". Defaults to "Zoom out" in the page's language. */
  zoomOutLabel?: string;
  'data-testid'?: string;
};

/** How far `hasZoom` enlarges the picture. */
const zoomScale = 2;

/** Pictures one at a time over the whole screen, shown whole. */
export function Lightbox({ isOpen, onOpenChange, label, images, bind, index, onIndexChange, defaultIndex = 0, closeLabel = liuliText('@liuli.close'), pageLabel = (page: number, count: number) => liuliText('@liuli.pictureOf', { page: page + 1, count }), hasZoom = false, zoomInLabel = liuliText('@liuli.zoomIn'), zoomOutLabel = liuliText('@liuli.zoomOut'), 'data-testid': testId, ...attributes }: LightboxProps) {
  const local = useLocal('page', defaultIndex);
  const zoomed = useLocal('zoomed', false);
  // Where the enlarged picture has been moved to, in points, and where the drag moving it began.
  const pan = useLocal<readonly [number, number]>('pan', [0, 0]);
  const grab = useLocal<readonly [number, number, number, number] | null>('grab', null);
  const isZoomed = hasZoom && zoomed.value;
  const cell = bind ?? local;
  const page = onIndexChange !== undefined ? { value: index ?? 0 } : cell;
  const follow = onIndexChange !== undefined ? { snapIndex: index ?? 0, onSnapChange: onIndexChange } : { snapBind: cell };
  const dotsFollow = onIndexChange !== undefined ? { value: index ?? 0, onChange: onIndexChange } : { bind: cell };
  const at = Math.min(Math.max(0, Math.round(page.value)), Math.max(0, images.length - 1));
  const unzoom = () => { zoomed.set(false); pan.set([0, 0]); grab.set(null); };
  const close = () => { unzoom(); onOpenChange(false); };
  // Half the box each way: at twice the size, that brings each edge of the box into view and no further.
  const move = (event: PointerEvent) => {
    if (event.phase === 'down') grab.set([event.x, event.y, pan.value[0], pan.value[1]]);
    else if (event.phase === 'move' && grab.value) {
      const [x, y, fromX, fromY] = grab.value;
      const limit = (value: number, size: number) => Math.min(size / 2, Math.max(-size / 2, value));
      pan.set([limit(fromX + event.x - x, event.width), limit(fromY + event.y - y, event.height)]);
    } else if (event.phase === 'up' || event.phase === 'cancel') grab.set(null);
  };
  return (
    <dialog
      open={isOpen}
      onClose={close}
      closedBy="closerequest"
      aria-label={label}
      data-testid={testId} {...dataOf(attributes)}
      className={r.panel.base}
    >
      <view className={r.bar.base}>
        <text role="status" className={r.count.base}>{images.length > 1 ? pageLabel(at, images.length) : ''}</text>
        <view className={r.actions.base}>
          {hasZoom && images[at] !== undefined && (
            <button aria-label={isZoomed ? zoomOutLabel : zoomInLabel} onClick={() => (isZoomed ? unzoom() : zoomed.set(true))} data-testid={testId && `${testId}-zoom`} className={r.close.base}>
              <Glyph name={isZoomed ? 'zoom-out' : 'zoom-in'} className={r.closeIcon.base} />
            </button>
          )}
          <button aria-label={closeLabel} onClick={close} data-testid={testId && `${testId}-close`} className={r.close.base}>
            <Glyph name="close" className={r.closeIcon.base} />
          </button>
        </view>
      </view>
      {isZoomed ? (
        <view onPointer={move} pointerAxis="both" data-testid={testId && `${testId}-stage`} className={r.stage.base}>
          <image src={images[at].src} alt={images[at].alt} style={{ scale: zoomScale, translate: pan.value }} className={r.image.base} />
        </view>
      ) : (
        <scroll {...follow} className={r.scroll.base}>
          <view role="list" aria-label={label} className={r.track.base}>
            {images.map((image, index) => (
              <view key={`image-${index}`} role="listitem" className={r.page.base}>
                <image src={image.src} alt={image.alt} className={r.image.base} />
              </view>
            ))}
          </view>
        </scroll>
      )}
      {images[at]?.caption !== undefined && <text className={r.caption.base}>{images[at].caption}</text>}
      {images.length > 1 && !isZoomed && (
        <PageControl label={label} count={images.length} {...dotsFollow} tone="on-media" pageLabel={index => pageLabel(index, images.length)} data-testid={testId && `${testId}-dots`} />
      )}
    </dialog>
  );
}
