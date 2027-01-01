import { type Local, useEnv, useRef } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Icon } from '@liulidesign/core/Icon';
import { type Box, boundsOf, overlaps } from '../geometry/box';
import { huapingText } from '../i18n/text';
import type { DrawingElement } from '../schema/types';
import { type Camera, type Size, layerOrigin, visibleBox } from './camera';
import { keyOf, namesOf } from './names';
import { stageRecipe as r } from './stage.recipe';

/** As many as a person would step through on one screen, and far below what a page may hold. */
const MOST = 200;

export interface ReachProps {
  readonly elements: readonly DrawingElement[];
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly size: Size;
  /** Opens an element's link; without it elements are only named. */
  readonly onLinkClick?: (href: string, details: { readonly elementId: string }) => void;
  /** Selects an element, which makes the elements a list to choose from. */
  readonly onSelect?: (id: string) => void;
  readonly selected?: ReadonlySet<string>;
  /** Offered when nothing of the drawing is in sight. */
  readonly onBack?: () => void;
  /** The height of the bars at the bottom. @default 0 */
  readonly bottom?: number;
  readonly testId?: string;
}

/** Across, then down, as a page is read; what starts within half its height of a row belongs to it. */
function inReadingOrder(items: Listed[], rtl: boolean) {
  return items.sort((a, b) => {
    const isSameRow = Math.abs(a.box.y - b.box.y) < Math.min(a.box.height, b.box.height) / 2;
    if (!isSameRow) return a.box.y - b.box.y;
    return rtl ? b.box.x + b.box.width - a.box.x - a.box.width : a.box.x - b.box.x;
  });
}

interface Listed {
  readonly element: DrawingElement;
  readonly box: Box;
}

interface ItemsProps extends Pick<ReachProps, 'onLinkClick' | 'onSelect' | 'selected' | 'testId'> {
  readonly items: readonly Listed[];
  readonly nameOf: (element: DrawingElement) => string;
  /** What of the drawing they are shown for. */
  readonly view: Box;
  readonly zoom: number;
  /** The layer's zero. */
  readonly left: number;
  readonly top: number;
}

interface ItemProps extends Pick<ReachProps, 'onLinkClick' | 'onSelect'> {
  readonly id: string;
  readonly name: string;
  readonly link: string | null;
  readonly isSelected: boolean;
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
  readonly testId?: string;
}

/** One of them, by plain values, so that a change to the drawing renders only those it is about. */
function Item({ id, name, link, isSelected, left, top, width, height, onLinkClick, onSelect, testId }: ItemProps) {
  const place = { left, top, width, height };
  const badge = (
    <view className={r.badge} style={{ left: width - 12, top: -12 }}>
      <Icon name="link" size="sm" />
    </view>
  );
  if (onSelect)
    return <button role="option" aria-selected={isSelected} aria-label={name} data-testid={testId} className={r.itemPress} style={place} onClick={() => onSelect(id)}>{link && !isSelected ? badge : null}</button>;
  if (link && onLinkClick)
    return <button aria-label={huapingText('@huaping.link', { text: name })} data-testid={testId} className={r.itemPress} style={place} onClick={() => onLinkClick(link, { elementId: id })}>{badge}</button>;
  return <view role="img" aria-label={name} data-testid={testId} className={r.item} style={place} />;
}

/** Apart from the layer they are on, which moves with every step of a pan while they stay as they are. */
function Items({ items, nameOf, view, zoom, left, top, onLinkClick, onSelect, selected, testId }: ItemsProps) {
  // Only as much of a huge element as is near the screen: a box has a largest size too.
  const near = (from: number, length: number, start: number, room: number) => [Math.max(from, start), Math.min(from + length, start + room)];
  const keys = new Set<string>();
  return (
    <>
      {items.map(({ element, box }) => {
        const [x1, x2] = near(box.x, box.width, view.x, view.width);
        const [y1, y2] = near(box.y, box.height, view.y, view.height);
        let key = keyOf(element.id);
        while (keys.has(key)) key += '~';
        keys.add(key);
        return (
          <Item
            key={key}
            id={element.id}
            name={nameOf(element)}
            link={element.link ?? null}
            isSelected={selected?.has(element.id) ?? false}
            left={x1 * zoom - left}
            top={y1 * zoom - top}
            width={Math.max(1, (x2 - x1) * zoom)}
            height={Math.max(1, (y2 - y1) * zoom)}
            onLinkClick={onLinkClick}
            onSelect={onSelect}
            testId={testId && `${testId}-${key}`}
          />
        );
      })}
    </>
  );
}

/** The elements on screen as boxes that can be named, focused and found by a test: a canvas shows none of that. */
export function Reach({ elements, camera, rest, size, onBack, bottom = 0, ...item }: ReachProps) {
  const rtl = useEnv().direction === 'rtl';
  const kept = useRef<{ rtl: boolean; elements: readonly DrawingElement[]; view: Box; zoom: number; items: readonly Listed[]; nameOf: (element: DrawingElement) => string } | null>(null);
  const at = camera.value ?? rest;
  const seen = visibleBox(at, size);
  const last = kept.current;
  const isInside = last && seen.x >= last.view.x && seen.y >= last.view.y && seen.x + seen.width <= last.view.x + last.view.width && seen.y + seen.height <= last.view.y + last.view.height;
  if (!last || !isInside || last.rtl !== rtl || last.elements !== elements || last.zoom !== at.drawnAt) {
    // Half a screen further each way, so a pan does not list them again at every step.
    const view = visibleBox(at, size, Math.max(size.width, size.height) / 2);
    const items: Listed[] = [];
    for (const element of elements) {
      if (element.isDeleted || (element.type === 'text' && element.containerId)) continue;
      const box = boundsOf(element);
      if (overlaps(view, box) || (box.width === 0 && box.height === 0)) items.push({ element, box });
    }
    kept.current = { rtl, elements, view, zoom: at.drawnAt, items: inReadingOrder(items, rtl).slice(0, MOST), nameOf: namesOf(elements) };
  }
  const { items, nameOf, view } = kept.current!;
  const { at: [left, top], translate } = layerOrigin(at);
  const isLost = onBack !== undefined && camera.value !== null && size.width > 0 && items.length < MOST && !items.some(({ box }) => overlaps(seen, box));
  const list = (
    <view
      role={item.onSelect ? 'listbox' : 'group'}
      aria-label={huapingText('@huaping.canvas')}
      className={r.reach}
      style={{ left: 0, top: 0, width: 0, height: 0, translate, scale: at.zoom / at.drawnAt, transformOrigin: [0, 0] }}
    >
      <Items {...item} items={items} nameOf={nameOf} view={view} zoom={at.drawnAt} left={left} top={top} />
    </view>
  );
  if (!isLost) return list;
  return (
    <>
      {list}
      <view className={r.back} style={{ bottom: bottom + 24 }}>
        <Button size="sm" variant="secondary" startIcon="expand" label={huapingText('@huaping.backToDrawing')} onClick={onBack} className={r.backPress} data-testid={item.testId && `${item.testId}-back`} />
      </view>
    </>
  );
}
