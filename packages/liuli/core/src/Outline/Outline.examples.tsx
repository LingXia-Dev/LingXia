import { useEnv, useLocal } from '@lingxia/view';
import { Outline, type OutlineItem } from './Outline';

const items: readonly OutlineItem[] = [
  { id: 'first-day', level: 2, label: 'Your first day' },
  { id: 'first-week', level: 2, label: 'Your first week' },
  { id: 'accounts', level: 3, label: 'Accounts to request' },
  { id: 'first-month', level: 2, label: 'Your first month' },
];
const body: Record<string, string> = {
  'first-day': 'Collect your badge at reception and set up your laptop with IT. Your manager walks you round the floor before lunch.',
  'first-week': 'Meet your team, read the handbook and pick a starter task from the board.',
  accounts: 'Email, chat, the code host and the design library. Each takes a day to come through.',
  'first-month': 'Ship your starter task and book a check-in with your manager for the end of the month.',
};

/** Beside the page it moves (above it on a phone): pressing a heading scrolls there, and the tint follows the reading. */
export function OnThisPage() {
  const current = useLocal<string | null>('first-day');
  const isSide = useEnv().sizeClass === 'regular';
  return (
    <view className={isSide ? 'flex-row items-start gap-6' : 'gap-4'}>
      <Outline items={items} bind={current} title="On this page" className={isSide ? 'w-48 shrink-0' : undefined} data-testid="outline" />
      <scroll onVisibleChange={event => { const at = event.current ?? event.items[0]?.id; if (at !== undefined) current.set(at); }} className="grow min-w-0 h-60" data-testid="page">
        <view className="gap-3 pb-40">
          {items.map(item => (
            <view key={item.id} className="gap-1">
              <text id={item.id} role="heading" aria-level={item.level} className={item.level === 2 ? 'text-callout font-semibold text-text' : 'text-body font-semibold text-text'}>{item.label}</text>
              <text className="text-body text-muted">{body[item.id]}</text>
            </view>
          ))}
        </view>
      </scroll>
    </view>
  );
}

/** A course's sections, each done, in progress or locked. */
export function Progress() {
  const current = useLocal<string | null>('first-week');
  return <Outline items={[{ id: 'basics', level: 1, label: 'Basics' }, ...items, { id: 'blank', level: 3, label: '' }]} value={current.value} onChange={id => current.set(id)} status={{ 'first-day': 'done', 'first-week': 'current', accounts: 'locked' }} data-testid="course" />;
}

/** The home tile. */
export function Specimen() {
  return <Outline items={items.slice(0, 2)} value="first-week" status={{ 'first-day': 'done' }} titleHidden className="w-36" />;
}
