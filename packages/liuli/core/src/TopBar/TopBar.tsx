import { cx, useEnv, type Child } from '@lingxia/view';
import { ClusterContext } from '../internal/cluster';
import { dataOf } from '../internal/data';
import { useLargeText } from '../internal/largeText';
import { topBarRecipe as r } from './TopBar.recipe';

function occupied(content: Child): boolean {
  return Array.isArray(content) ? content.some(occupied) : content != null && typeof content !== 'boolean' && content !== '';
}

export type TopBarScrollEdgeEffect = 'auto' | 'none';

export interface TopBarProps {
  /** The page's title: a string is drawn as its heading; a node is drawn as given. It follows `startContent`. */
  heading?: Child;
  /** At the start, before the heading: a way back, a menu. */
  startContent?: Child;
  /** At the bar's middle while everything fits: a SearchField, a segmented control. */
  centerContent?: Child;
  /** At the end: the page's actions, a row of IconButtons. */
  endContent?: Child;
  /** Draws each occupied region as its own piece of glass; a button inside that names no variant is `ghost`. The bar does not float by itself: place it over the scroll, and pad the scroll by the bar's height. @default false */
  glass?: boolean;
  /** Only with `glass`: fades what scrolls under it at the bar's edge, unlike a View's own, which is `none` unless asked; `none` where the page masks its own scroll. @default 'auto' */
  scrollEdgeEffect?: TopBarScrollEdgeEffect;
  className?: string;
  'data-testid'?: string;
}

/**
 * A page's own header row, for a page that draws no host navigation bar. The page already keeps its
 * content clear of system bars; a host capsule floats over the bar's row, so the bar keeps its
 * content clear of it.
 */
export function TopBar({ heading, startContent, centerContent, endContent, glass = false, scrollEdgeEffect, className, 'data-testid': testId, ...attributes }: TopBarProps) {
  // At large text the center takes its own row under the title and the actions.
  const isStacked = useLargeText() && occupied(centerContent);
  const capsuleClear = useCapsuleClearance();
  const start = typeof heading === 'string'
    ? <text role="heading" aria-level={1} className={cx(r.heading.base, glass && r.heading.glass)}>{heading}</text>
    : heading;
  const surface = (content: Child) => glass
    ? <view className={r.root.cluster} style={{ scrollEdgeEffect: scrollEdgeEffect ?? 'auto' }}><ClusterContext.Provider value="bar"><>{content}</></ClusterContext.Provider></view>
    : content;
  const center = occupied(centerContent) && <view className={isStacked ? r.center.stacked : r.center.base}>{surface(centerContent)}</view>;
  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, glass && r.root.glass, className)} style={capsuleClear}>
      <view className={r.start.base}>
        {(occupied(startContent) || occupied(start)) && surface(<>{startContent}{start}</>)}
      </view>
      {!isStacked && center}
      <view className={r.end.base}>{occupied(endContent) && surface(endContent)}</view>
      {isStacked && center}
    </view>
  );
}

/**
 * The capsule is a local occlusion, not an inset: pad the side it floats on by its width plus a gap.
 * Padding, not a spacer, so a wrap can never leave the actions under it.
 */
function useCapsuleClearance(): { paddingLeft: number } | { paddingRight: number } | undefined {
  const env = useEnv();
  const capsule = env.capsule;
  if (!capsule) return undefined;
  const width = env.viewport.width;
  return capsule.x > width / 2 ? { paddingRight: width - capsule.x + 8 } : { paddingLeft: capsule.x + capsule.width + 8 };
}
