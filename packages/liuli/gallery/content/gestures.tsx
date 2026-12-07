import { t, useLocal, useView, type MessageKey } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { useGesture, usePanZoom, zone } from '@liulidesign/core/gestures';
import { PageSection, Stage } from '../components/Layout';

const cards: MessageKey[] = [
  'content.gestures.harbour', 'content.gestures.orchard', 'content.gestures.ridge', 'content.gestures.market',
  'content.gestures.lighthouse', 'content.gestures.vineyard', 'content.gestures.oldTown', 'content.gestures.dunes',
];

/** A swipe steps through cards; the buttons, the arrow keys and a screen reader's adjust do the same. */
function Deck() {
  const at = useLocal(0);
  const go = (by: number) => at.set(Math.min(cards.length - 1, Math.max(0, at.value + by)));
  // Pushed toward the reading start, the next card comes in from the end.
  const place = t(cards[at.value]);
  const g = useGesture({ axis: 'x', onSwipe: e => go(e.inline === 'start' ? 1 : -1), onAdjust: e => go(e.direction === 'increment' ? 1 : -1) });
  return (
    <view className="gap-3">
      <view {...g.props} aria-label={t('content.gestures.places')} aria-valuenow={at.value + 1} aria-valuemin={1} aria-valuemax={cards.length}
        aria-valuetext={t('content.gestures.placeOf', { place, index: at.value + 1, total: cards.length })} data-testid="deck" data-state={`card=${at.value + 1}`}
        className="h-36 items-center justify-center gap-1 rounded-container bg-accent-soft">
        <text className="text-title font-semibold text-on-accent-soft">{place}</text>
        <text className="text-footnote text-on-accent-soft">{t('content.gestures.indexOf', { index: at.value + 1, total: cards.length })}</text>
      </view>
      <view className="flex-row justify-between">
        <IconButton label={t('content.gestures.previous')} icon="chevron-start" isDisabled={at.value === 0} onClick={() => go(-1)} data-testid="deck-previous" />
        <IconButton label={t('content.gestures.next')} icon="chevron-end" isDisabled={at.value === cards.length - 1} onClick={() => go(1)} data-testid="deck-next" />
      </view>
    </view>
  );
}

// Sliding the held finger up this far lets go without sending.
const CANCEL_DISTANCE = 60;

/** Hold to record, slide up to cancel, release to send; a press toggles recording for keys and readers. */
function HoldToRecord() {
  const recording = useLocal(false);
  const discard = useLocal(false);
  const outcome = useLocal('');
  const start = () => { recording.set(true); outcome.set(''); };
  const stop = (send: boolean) => {
    recording.set(false);
    discard.set(false);
    outcome.set(send ? 'Sent' : 'Discarded');
  };
  const g = useGesture({
    onHold: start,
    onHoldMove: e => discard.set(e.dy < -CANCEL_DISTANCE),
    onHoldEnd: e => stop(!e.cancelled && e.dy >= -CANCEL_DISTANCE),
  });
  const label = outcome.value === 'Sent' ? t('content.gestures.sent') : outcome.value === 'Discarded' ? t('content.gestures.discarded')
    : recording.value ? (discard.value ? t('content.gestures.releaseToDiscard') : t('content.gestures.recording')) : t('content.gestures.holdToRecord');
  return (
    <view className="items-center gap-2">
      <button {...g.props} onClick={() => (recording.value ? stop(true) : start())} aria-pressed={recording.value}
        aria-label={t('content.gestures.record')} data-testid="record" data-state={`recording=${recording.value} outcome=${outcome.value || 'none'}`}
        className={recording.value ? (discard.value ? 'size-18 items-center justify-center rounded-full bg-danger text-on-danger' : 'size-18 items-center justify-center rounded-full bg-accent-solid text-on-accent-solid scale-110 transition-transform duration-fast')
          : 'size-18 items-center justify-center rounded-full bg-surface-sunken text-text transition-transform duration-fast'}>
        <Icon name="microphone" size="lg" />
      </button>
      <text role="status" className="text-footnote text-muted">{label}</text>
    </view>
  );
}

/** One page of a feed: tap pauses, a double tap on a half skips, a hold plays fast. The scroll around it pages. */
function FeedPage({ index }: { index: number }) {
  const { env } = useView();
  const paused = useLocal(false);
  const position = useLocal(30);
  const fast = useLocal(false);
  const g = useGesture({
    axis: 'none',
    onTap: () => paused.set(!paused.value),
    onDoubleTap: e => position.set(Math.max(0, position.value + (zone(e, { columns: 2, direction: env.direction }).column === 0 ? -10 : 10))),
    onHold: () => fast.set(true),
    onHoldEnd: () => fast.set(false),
  });
  return (
    <view {...g.props} role="listitem" data-testid={`feed-${index}`} data-state={`paused=${paused.value} at=${position.value} fast=${fast.value}`}
      className={index % 2 === 0 ? 'h-56 w-full shrink-0 snap-start items-center justify-center gap-1 bg-media' : 'h-56 w-full shrink-0 snap-start items-center justify-center gap-1 bg-accent-solid'}>
      <text className={index % 2 === 0 ? 'text-title font-semibold text-on-media' : 'text-title font-semibold text-on-accent-solid'}>{t('content.gestures.clip', { index: index + 1 })}</text>
      <text className={index % 2 === 0 ? 'text-footnote text-on-media tabular-nums' : 'text-footnote text-on-accent-solid tabular-nums'}>
        {t('content.gestures.clipState', { paused: String(paused.value), position: `0:${String(position.value).padStart(2, '0')}`, fast: String(fast.value) })}
      </text>
    </view>
  );
}

function Feed() {
  const page = useLocal(0);
  return (
    <scroll snapBind={page} data-testid="feed" className="h-56 overflow-y-auto snap-y snap-always rounded-container">
      <view role="list" aria-label={t('content.gestures.clips')}>
        {[0, 1, 2].map(index => <FeedPage key={`clip-${index}`} index={index} />)}
      </view>
    </scroll>
  );
}

/** Pinch, double tap, drag and the wheel; the buttons zoom for everyone else. */
function Picture() {
  const z = usePanZoom({ max: 4 });
  return (
    <view className="gap-2">
      <view {...z.props} aria-label={t('content.gestures.bayAtSunrise')} data-testid="picture" data-state={`zoom=${z.scale.toFixed(2)}`} className="h-56 overflow-hidden rounded-container bg-media">
        <image src="public/photos/photo-1.png" alt="" style={{ scale: z.scale, translate: [z.x, z.y] }}
          className={z.settling ? 'size-full object-contain transition-transform duration-slow ease-standard' : 'size-full object-contain'} />
      </view>
      <view className="flex-row justify-end gap-1">
        <IconButton label={t('content.gestures.zoomOut')} icon="zoom-out" isDisabled={!z.zoomed} onClick={() => z.zoomBy(0.5)} data-testid="picture-out" />
        <IconButton label={t('content.gestures.zoomIn')} icon="zoom-in" isDisabled={z.scale >= 4} onClick={() => z.zoomBy(2)} data-testid="picture-in" />
        <Button label={t('content.gestures.whole')} size="sm" width="content" isDisabled={!z.zoomed} onClick={() => z.reset()} data-testid="picture-reset" />
      </view>
    </view>
  );
}

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.gestures.lead')}</text>
      <text className="text-body text-muted">{t('content.gestures.shortcut')}</text>
      <PageSection title={t('content.gestures.swipe')} note={t('content.gestures.swipeNote')}>
        <Stage caption={t('content.gestures.swipeCaption')}>
          <Deck />
        </Stage>
      </PageSection>
      <PageSection title={t('content.gestures.hold')} note={t('content.gestures.holdNote')}>
        <Stage caption={t('content.gestures.holdCaption')}>
          <HoldToRecord />
        </Stage>
      </PageSection>
      <PageSection title={t('content.gestures.feed')} note={t('content.gestures.feedNote')}>
        <Stage caption={t('content.gestures.feedCaption')}>
          <Feed />
        </Stage>
      </PageSection>
      <PageSection title={t('content.gestures.zoomAndPan')} note={t('content.gestures.zoomNote')}>
        <Stage caption={t('content.gestures.zoomCaption')}>
          <Picture />
        </Stage>
      </PageSection>
    </>
  );
}
