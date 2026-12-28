import { cx, reveal, useElement, useId, useLocal, type Child, type Local } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import { Glyph } from '../internal/Glyph';
import { tabsRecipe as r } from './Tabs.recipe';
import { dataOf } from '../internal/data';
import { useBoxes } from '../internal/boxes';
import { warnOnce } from '../internal/warn';

/** `fill` shares the row; `content` makes each tab as wide as its label. Either row scrolls when the labels do not fit. */
export type TabsWidth = 'fill' | 'content';

export type TabItem = {
  /** What `value` and `onChange` carry. */
  value: string;
  /** The tab's text and accessible name; with `labelHidden`, its name alone. */
  label: string;
  /** A short count after the label, such as unread items: "3". Read with the name ("Inbox, 3"), not announced when it changes. */
  badge?: string;
  /** @default false */
  disabled?: boolean;
  /** Drawn in place of `icon` while the tab is chosen: the same shape filled, `star-filled`. */
  selectedIcon?: IconRef;
} & (
  | {
      /** An icon by name from the set, or a definition, before the label. */
      icon?: IconRef;
      labelHidden?: false;
    }
  | {
      icon: IconRef;
      /** Shows the icon alone; the label still names the tab. @default false */
      labelHidden: true;
    }
);

export type TabsBinding =
  | {
      /** A View-local cell the control reads and writes. */
      bind: Local<string>;
      value?: never;
      onChange?: (value: string) => void;
    }
  | {
      bind?: never;
      /** The chosen tab's value. */
      value: string;
      /** Runs with the tab chosen by a tap or by arrowing onto it. */
      onChange: (value: string) => void;
    };

export type TabsProps = TabsBinding & {
  /** Names the tab list for assistive tech: "Range", "Sections". */
  label: string;
  /** The tabs, in order. */
  items: readonly TabItem[];
  /** How wide a tab is. `content` suits many tabs or long labels. @default 'fill' */
  width?: TabsWidth;
  /** The chosen tab's panel. */
  children?: Child;
  className?: string;
  /** On the tab list; each tab gets `<testid>-<value>`, the panel `<testid>-panel`. */
  'data-testid'?: string;
};

/** Tabs over one panel: one Tab stop for the row, arrows move between tabs and choose on arrival. */
export function Tabs({ label, items, bind, value: own, onChange: ownChange, width = 'fill', children, className, 'data-testid': testId, ...attributes }: TabsProps) {
  const value = bind ? bind.value : own;
  const onChange = (next: string) => { bind?.set(next); ownChange?.(next); };
  const id = useId();
  // -1 when the value names no tab (not loaded yet, or removed): nothing is drawn chosen.
  const index = items.findIndex(item => item.value === value);
  const chosen = items[index];
  if (index < 0 && items.length > 0) warnOnce(`Tabs "${label}": value "${value}" matches no tab, so none is chosen`);
  // Each tab is measured: a tab never narrower than its label leaves equal shares once one is long.
  const frame = useElement();
  const boxes = useBoxes();
  const widths = items.map((_, at) => boxes.of(at).value?.width);
  const isMeasured = widths.every(each => each !== undefined);
  const total = widths.reduce<number>((sum, each) => sum + (each ?? 0), 0);
  const isEven = isMeasured && widths.every(each => Math.abs((each ?? 0) - (widths[0] ?? 0)) <= 0.5);
  const room = frame.box?.width;
  // A row wider than its frame fades at each edge it runs under, so a cut label reads as more tabs.
  const edges = useLocal<{ start: boolean; end: boolean }>({ start: true, end: false });
  const under = !edges.value.start && !edges.value.end ? 'both' : !edges.value.start ? 'start' : !edges.value.end ? 'end' : undefined;
  const overflows = room !== undefined && isMeasured && total > room + 0.5;
  const share = 100 / Math.max(1, items.length);
  const place = index < 0 ? undefined : width === 'fill' && (!isMeasured || isEven)
    ? { width: `${share}%` as const, translate: [`${index * 100}%`, 0] as const }
    : isMeasured
      ? { width: widths[index], translate: [widths.slice(0, index).reduce<number>((sum, each) => sum + (each ?? 0), 0), 0] as const }
      : undefined;
  return (
    <view className={cx(r.root.base, className)}>
      <view ref={frame} className={r.frame.base}>
        <scroll className={cx(r.scroller.base, overflows && under && r.scroller.more[under])} scrollEdgeAction={({ edge, at }) => edges.set({ ...edges.value, [edge]: at })}>
          <view role="tablist" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.list.base, r.list.underline)}>
            {/* One box a tab wide, moved along the row. It moves in a left-to-right box that
                right-to-left mirrors, so the same translate slides it toward the end either way. */}
            {place && items.length > 0 && (
              <view aria-hidden className={r.track.base}>
                <view dir="ltr" className={r.track.inner}>
                  <view className={cx(r.indicator.base, r.indicator.underline)} style={place} />
                </view>
              </view>
            )}
            {items.map((item, at) => {
              const selected = at === index;
              const tabId = `${id}-${item.value}`;
              return (
                <button
                  key={item.value}
                  role="tab"
                  id={tabId}
                  aria-label={item.badge === undefined ? item.label : `${item.label}, ${item.badge}`}
                  aria-selected={selected}
                  data-state={selected ? 'on' : 'off'}
                  disabled={item.disabled}
                  data-testid={testId && `${testId}-${item.value}`}
                  onClick={() => { if (!selected) onChange(item.value); }}
                  // Its content box is the whole tab: the padding sits on the content inside.
                  onLayout={boxes.of(at).report}
                  className={cx(r.tab.base, r.tab[width], r.tab.underline)}
                >
                  <view aria-hidden className={cx(r.content.base, r.content.pad[width])}>
                    {item.icon !== undefined && <Glyph name={selected ? item.selectedIcon ?? item.icon : item.icon} side={20} className={cx(r.icon.base, selected ? r.icon.selected : r.icon.unselected)} />}
                    {!item.labelHidden && <text className={cx(r.label.base, r.label.underline, selected ? r.label.selected : r.label.unselected)}>{item.label}</text>}
                    {item.badge !== undefined && (
                      <view className={r.badge.base}>
                        <text className={cx(r.badge.label, selected ? r.label.selected : r.label.unselected)}>{item.badge}</text>
                      </view>
                    )}
                  </view>
                </button>
              );
            })}
          </view>
        </scroll>
        {/* A restored or programmatically selected tab also needs revealing. Run once
            after layout for each selection, so scrolling away remains possible. */}
        {chosen && <view key={chosen.value} aria-hidden className={r.current.base}
          data-testid={testId && `${testId}-reveal`} onLayout={() => reveal(`${id}-${chosen.value}`)} />}
      </view>
      {/* Kept while no tab is chosen, so content for a value still loading stays on screen. */}
      {children !== undefined && (
        <view role="tabpanel" aria-label={chosen?.label ?? label} data-testid={testId && `${testId}-panel`} className={r.panel.base}>
          {children}
        </view>
      )}
    </view>
  );
}
