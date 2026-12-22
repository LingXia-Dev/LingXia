import { childrenToArray, cx, elementKey, useElement, useLocal, type Child, type Local } from '@lingxia/view';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { PageControl } from '../PageControl/PageControl';
import { carouselRecipe as r } from './Carousel.recipe';
import { dataOf } from '../internal/data';

export type CarouselDots = 'below' | 'over' | 'none';

/** Which page is in view: a View-local cell, or a value with its change handler, or neither (the carousel holds it). */
export type CarouselBinding =
  | {
      /** A View-local cell holding the page, from 0: to start on another, or to read or set it from outside. */
      bind?: Local<number>;
      value?: never;
      onChange?: (page: number) => void;
    }
  | {
      bind?: never;
      /** The page in view, from 0, held by the caller: in Logic state, or to open at a deep link. */
      value: number;
      /** Runs with the page a swipe, a dot or a button moves to. */
      onChange: (page: number) => void;
    };

export type CarouselProps = CarouselBinding & {
  /** Names the pages for assistive tech: "Photos of the house". */
  label: string;
  /** The pages, one child each; every page is as wide as the carousel, or `itemWidth`. Key the children of a list that changes, so each page keeps its own state. */
  children: Child;
  /** Each dot's accessible name, written by the app, from index 0: `(index, count) => \`Photo ${index + 1} of ${count}\``. Defaults to "2 of 5" in the page's language. */
  itemLabel?: (index: number, count: number) => string;
  /** `over` lays the dots on the bottom edge of the pages, for pictures; `none` leaves paging to the swipe and the buttons. @default 'below' */
  dots?: CarouselDots;
  /** Each item's width in px: a rail of cards, several in view, that stops on each. Without it a page fills the carousel. */
  itemWidth?: number;
  /** Round buttons over the side edges that move a page; with a pointer, where a swipe is not to hand. @default false */
  hasButtons?: boolean;
  /** With the buttons: past the last page comes the first, and before the first the last. @default false */
  loop?: boolean;
  /** The previous button's accessible name: "Previous photo". Defaults to "Previous" in the page's language. */
  previousLabel?: string;
  /** The next button's accessible name: "Next photo". Defaults to "Next" in the page's language. */
  nextLabel?: string;
  className?: string;
  /** On the root; the dots get `<testid>-dots`, the buttons `<testid>-previous` and `<testid>-next`. */
  'data-testid'?: string;
};

// The rail's gap in px, as the recipe sets it.
const railGap = 12;

/** A few pages to swipe through, one at a time, with dots that follow; or a rail of cards. */
export function Carousel({
  label, children, bind, value, onChange, itemLabel = (index: number, count: number) => liuliText('@liuli.itemOf', { page: index + 1, count }), dots = 'below', itemWidth, hasButtons = false, loop = false, previousLabel = liuliText('@liuli.previousItem'), nextLabel = liuliText('@liuli.nextItem'), className, 'data-testid': testId, ...attributes
}: CarouselProps) {
  const local = useLocal(0);
  const cell = bind ?? local;
  const page = {
    value: value ?? cell.value,
    set(next: number) {
      if (value === undefined) cell.set(next);
      onChange?.(next);
    },
  };
  const follow = onChange ? { snapIndex: page.value, onSnapIndexChange: page.set } : { snapBind: cell };
  const dotsFollow = onChange ? { value: page.value, onChange: page.set } : { bind: cell };
  const pages = childrenToArray(children);
  const box = useElement();
  const rail = itemWidth !== undefined;
  // On a rail the last stops share one end; the furthest a page can go is the one that brings the end into view.
  const room = box.box?.width;
  const last = rail && room !== undefined
    ? Math.min(pages.length - 1, Math.max(0, Math.ceil((pages.length * (itemWidth + railGap) - railGap - room) / (itemWidth + railGap))))
    : pages.length - 1;
  const at = Math.min(Math.max(0, Math.round(page.value)), last);
  const step = (direction: -1 | 1) => {
    const next = at + direction;
    page.set(next < 0 ? (loop ? last : 0) : next > last ? (loop ? 0 : last) : next);
  };
  const button = (direction: -1 | 1) => {
    const isShown = loop ? last > 0 : direction < 0 ? at > 0 : at < last;
    return isShown && (
      <view className={cx(r.button.base, direction < 0 ? r.button.start : r.button.end)}>
        <view className={r.button.chip}>
          <IconButton
            label={direction < 0 ? previousLabel : nextLabel}
            icon={direction < 0 ? 'chevron-start' : 'chevron-end'}
            variant="ghost"
            size="sm"
            onClick={() => step(direction)}
            data-testid={testId && `${testId}-${direction < 0 ? 'previous' : 'next'}`}
          />
        </view>
      </view>
    );
  };
  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
      <view className={r.frame.base}>
        <scroll ref={box} {...follow} className={r.scroll.base}>
          <view role="list" aria-label={label} className={cx(r.track.base, rail && r.track.rail)}>
            {pages.map((content, index) => (
              <view key={elementKey(content) ?? `page-${index}`} role="listitem" style={rail ? { width: itemWidth } : undefined} className={cx(r.page.base, !rail && r.page.full)}>
                {content}
              </view>
            ))}
          </view>
        </scroll>
        {hasButtons && button(-1)}
        {hasButtons && button(1)}
      </view>
      {dots !== 'none' && last > 0 && (
        <PageControl
          label={label}
          count={last + 1}
          {...dotsFollow}
          itemLabel={itemLabel}
          tone={dots === 'over' ? 'on-media' : 'accent'}
          className={dots === 'over' ? r.dots.over : undefined}
          data-testid={testId && `${testId}-dots`}
        />
      )}
    </view>
  );
}
