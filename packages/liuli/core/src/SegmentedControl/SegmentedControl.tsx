import { cx, haptics, useElement, type Local, type ElementHandle } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import { Glyph } from '../internal/Glyph';
import { segmentedControlRecipe as r } from './SegmentedControl.recipe';
import { dataOf } from '../internal/data';
import { useInCluster } from '../internal/cluster';
import { useBoxes } from '../internal/boxes';
import { warnOnce } from '../internal/warn';

export type SegmentedControlSize = 'sm' | 'md';
/** `fill` shares the row equally; `content` is as wide as its segments, for a toolbar or a header. */
export type SegmentedControlWidth = 'fill' | 'content';

export type SegmentedOption<V extends string = string> = {
  /** What `value` and `onChange` carry; literal values type them: `'km' | 'mi'`. */
  value: V;
  /** The segment's text and accessible name; with `labelHidden`, its name alone. */
  label: string;
  /** @default false */
  disabled?: boolean;
} & (
  | {
      /** An icon by name from the set, or a definition, before the label. */
      icon?: IconRef;
      labelHidden?: false;
    }
  | {
      icon: IconRef;
      /** Shows the icon alone, for a view switcher; the label still names the segment. @default false */
      labelHidden: true;
    }
);

export type SegmentedControlBinding<V extends string = string> =
  | {
      /** A View-local cell the control reads and writes. */
      bind: Local<V>;
      value?: never;
      onChange?: (value: V) => void;
    }
  | {
      bind?: never;
      /** The chosen segment's value. */
      value: V;
      /** Runs with the segment chosen by a tap or by arrowing onto it, typed as the items' values. */
      onChange: (value: V) => void;
    };

export type SegmentedControlProps<V extends string = string> = SegmentedControlBinding<V> & {
  /** A `useElement()` handle on the control; focusing it focuses the chosen segment: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** Names the group for assistive tech: "Units", "Sort". */
  label: string;
  /** Two to five choices, in order; they stack when the row cannot hold them. */
  items: readonly SegmentedOption<V>[];
  /** @default 'md' */
  size?: SegmentedControlSize;
  /** @default 'fill' */
  width?: SegmentedControlWidth;
  /** A press leaves the focused editor editing, its caret, selection and keyboard kept: for a format bar. @default false */
  keepFocus?: boolean;
  className?: string;
  /** On the group; each segment gets `<testid>-<value>`. */
  'data-testid'?: string;
};

// A segment's side padding, both sides, in px: what its measured content leaves out (`px-2`, `px-3`).
const iconSide: Record<SegmentedControlSize, number> = { sm: 16, md: 20 };
const segmentPadding: Record<SegmentedControlSize, number> = { sm: 16, md: 24 };

/**
 * One value from a few, as a row of segments with a thumb on the chosen one. A radio group: one Tab
 * stop, arrows move and choose on arrival. It sets a value or a view's mode; for sections of a page, use Tabs.
 */
export function SegmentedControl<V extends string = string>(props: SegmentedControlProps<V>) {
  const { label, items, size = 'md', width = 'fill', keepFocus, className, 'data-testid': testId } = props;
  const chosen = props.bind ? props.bind.value : props.value;
  // -1 when the value names no segment, which an empty one says on purpose: no thumb, nothing checked, every segment still pickable.
  const index = items.findIndex(option => option.value === chosen);
  if (index < 0 && chosen !== '' && items.length > 0) warnOnce(`SegmentedControl "${label}": value "${chosen}" matches no segment, so none is chosen`);
  const choose = (value: V) => {
    if (value === chosen) return;
    haptics();
    if (props.bind) (props.bind.set as unknown as (next: V) => void)(value);
    props.onChange?.(value);
  };
  const share = 100 / Math.max(1, items.length);
  // Labels keep their width at either width, so they decide; segments place the thumb in a row.
  const own = useElement();
  const root = props.ref ?? own;
  const labelBoxes = useBoxes(), segmentBoxes = useBoxes();
  const labels = items.map((_, at) => labelBoxes.of(at).value?.width);
  const extents = items.map((_, at) => segmentBoxes.of(at).value?.width);
  const room = root.box?.width;
  const isStacked = room !== undefined && labels.every(each => each !== undefined)
    && labels.reduce<number>((sum, each) => sum + (each ?? 0) + segmentPadding[size], 0) > room + 0.5;
  const isUneven = !isStacked && extents.every(each => each !== undefined) && extents.some(each => Math.abs((each ?? 0) - (extents[0] ?? 0)) > 0.5);
  const thumb = isStacked
    ? { height: `${share}%` as const, translate: [0, `${index * 100}%`] as const }
    : isUneven
      ? { width: extents[index], translate: [extents.slice(0, index).reduce<number>((sum, each) => sum + (each ?? 0), 0), 0] as const }
      : { width: `${share}%` as const, translate: [`${index * 100}%`, 0] as const };
  const flow = isStacked ? 'stacked' : 'row';
  const inGlassBar = useInCluster();
  const isClustered = inGlassBar && !isStacked;
  return (
    <view ref={root} role="radiogroup" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, inGlassBar && r.root.overGlass, isClustered && r.root.clustered, r.root[flow], r.root.width[width], className)}>
      {/* One box a segment wide, moved by its own width per segment, in a left-to-right box that
          right-to-left mirrors; stacked, one segment tall. */}
      {index >= 0 && (
        <view aria-hidden className={r.track.base}>
          <view dir="ltr" className={r.track.inner}>
            <view className={cx(r.thumb.base, inGlassBar && r.thumb.overGlass, isClustered && r.root.clustered, r.thumb[flow], items.some(option => option.labelHidden) && r.thumb.edged)} style={thumb} />
          </view>
        </view>
      )}
      {items.map((option, at) => {
        const isChecked = at === index;
        return (
          <button
            key={option.value}
            role="radio"
            aria-checked={isChecked}
            aria-label={option.label}
            data-state={isChecked ? 'on' : 'off'}
            disabled={option.disabled}
            keepFocus={keepFocus || undefined}
            data-testid={testId && `${testId}-${option.value}`}
            onClick={() => choose(option.value)}
            // Its content box is the whole segment: the padding sits on the content inside.
            onLayout={segmentBoxes.of(at).report}
            className={cx(r.segment.base, r.segment.size[size], isClustered && r.root.clustered, r.segment[flow], !isStacked && r.segment.width[width])}
          >
            <view onLayout={labelBoxes.of(at).report} aria-hidden className={cx(r.content.base, r.content.pad[size], r.content[flow])}>
              {option.icon !== undefined && <Glyph name={option.icon} side={iconSide[size]} className={cx(r.icon.size[size], isChecked || inGlassBar ? r.icon.selected : r.icon.other)} />}
              {!option.labelHidden && <text className={cx(r.label.base, r.label[flow], r.label.size[size], isChecked || inGlassBar ? r.label.selected : r.label.other)}>{option.label}</text>}
            </view>
          </button>
        );
      })}
    </view>
  );
}
