// Scrolling demos of the View catalogue: each is the body of one demo.
import { List, reveal, useAction, useLocal } from '@lingxia/view';
import { Pager } from './kit';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay, type Needs } from './demo';
import { labels, readouts } from './text';
import type { HeldChoice, HeldSnap } from '../../shared/held-snap';

export function JumpDemo() {
  return (
    <>
      <view className="flex-row gap-2">
        <Button data-testid="lab-reveal-far" size="sm" variant="secondary" onClick={() => reveal('lab-reveal-row-25')} label="Row 25" />
        <Button data-testid="lab-reveal-first" size="sm" variant="secondary" onClick={() => reveal('lab-reveal-row-0')} label="Row 0" />
      </view>
      <scroll data-testid="lab-reveal-scroll" className="h-32 rounded-xl bg-surface-sunken">
        {Array.from({ length: 30 }, (_, i) => (
          <text key={`row-${i}`} id={`lab-reveal-row-${i}`} data-testid={`lab-reveal-row-${i}`} className="h-8 px-3 text-sm text-text">{`Row ${i}`}</text>
        ))}
      </scroll>
    </>
  );
}

export function StickyDemo() {
  const t = useSay();
  const days = t(labels.stickyDays).split('|');
  const rows = t(labels.stickyRows).split('|');
  const groups: [string, string[]][] = [[days[0], rows.slice(0, 2)], [days[1], rows.slice(2, 5)], [days[2], rows.slice(5)]];
  return (
    <scroll data-testid="lab-sticky-scroll" className="h-48 rounded-lg border border-line">
      {groups.map(([day, items]) => (
        <view key={day}>
          <text className="sticky top-0 px-3 py-1.5 text-xs font-semibold bg-surface-sunken">{day}</text>
          {items.map(item => <text key={item} className="px-3 py-3 text-sm border-b border-line">{item}</text>)}
        </view>
      ))}
    </scroll>
  );
}

// A sideways scroll that stops on a page; `bind` reads the page it rests on and moves it.
export function SnapDemo() {
  const page = useLocal(0);
  const t = useSay();
  return (
    <>
      <scroll data-testid="motion-pager-scroll" snapBind={page} className="w-72 overflow-x-auto snap-x snap-always rounded-xl bg-surface-sunken">
        <view className="flex-row">
          {t(labels.dayParts).split('|').map(name => (
            <view key={name} className="snap-start shrink-0 w-72 h-24 items-center justify-center">
              <text className="text-lg font-semibold">{name}</text>
            </view>
          ))}
        </view>
      </scroll>
      <view className="flex-row gap-2 items-center">
        <view className="grow"><Readout data-testid="motion-pager-state" state={`page=${page.value}`}>{t(readouts.pages(page.value))}</Readout></view>
        <Button variant="primary" data-testid="motion-pager-next" size="sm" onClick={() => page.set((page.value + 1) % 3)} label={t(labels.next)} />
      </view>
    </>
  );
}

// A pager and a panel whose index lives in the page's data: a swipe waits for Logic's answer, the
// last page and the panel's top are refused and spring back. `Slow answer` delays Logic by 250 ms.
type HeldActions = { holdPage(choice: HeldChoice): Promise<void>; holdPanel(choice: HeldChoice): Promise<void> };

export function HeldDemo({ view }: Needs<{ held: HeldSnap }, HeldActions>) {
  const { data, actions } = view;
  const held = data.held;
  const slow = useLocal(true);
  const refused = useLocal<'none' | 'page' | 'panel'>('none');
  // Called straight from `onSnapIndexChange`, so the element waits for the answer; a refusal is shown.
  const page = useAction(actions.holdPage);
  const panel = useAction(actions.holdPanel);
  const t = useSay();
  return (
    <>
      <scroll data-testid="lab-held-pager" snapIndex={held.page} onSnapIndexChange={async index => refused.set((await page.run({ index, slow: slow.value })).ok ? 'none' : 'page')}
        className="w-72 overflow-x-auto snap-x snap-always rounded-xl bg-surface-sunken">
        <view className="flex-row">
          {t(labels.dayParts).split('|').map((name, index) => (
            <view key={name} data-testid={`lab-held-page-${index}`} className="snap-start shrink-0 w-72 h-24 items-center justify-center">
              <text className="text-lg font-semibold">{name}</text>
            </view>
          ))}
        </view>
      </scroll>
      <view className="h-36 w-72 rounded-xl bg-surface-sunken overflow-hidden">
        <view drag="y" dragSnapPoints={[0, 48, 96]} snapIndex={held.panel} onSnapIndexChange={async index => refused.set((await panel.run({ index, slow: slow.value })).ok ? 'none' : 'panel')}
          aria-label={t(labels.panel)} data-testid="lab-held-panel" className="h-36 rounded-t-xl bg-surface-raised p-3">
          <view className="self-center w-10 h-1 rounded-full bg-line-strong" />
        </view>
      </view>
      <Readout data-testid="lab-held-state" state={`page=${held.page} panel=${held.panel} refused=${refused.value}`}>{t(readouts.held(held.page, held.panel, refused.value))}</Readout>
      <switch data-testid="lab-held-slow" bind={slow} aria-label={t(labels.slowAnswer)} className="text-sm">{t(labels.slowAnswer)}</switch>
    </>
  );
}

// A pager with dots under the pages, a tap on one jumps there; the pages read "n of m" as a list.
export function DotsDemo() {
  const page = useLocal(0);
  const t = useSay();
  return (
    <>
      <Pager bind={page} label="Checkout steps" data-testid="lab-kit-pager-view" className="w-72">
        {['Plan', 'Pay', 'Done'].map(name => (
          <view key={name} className="h-28 items-center justify-center rounded-xl bg-surface-sunken">
            <text className="text-lg font-semibold">{name}</text>
          </view>
        ))}
      </Pager>
      <Readout data-testid="lab-kit-pager-state" state={`page=${page.value}`}>{t(readouts.pages(page.value))}</Readout>
    </>
  );
}

export function ContainedDemo() {
  const t = useSay();
  return (
    <scroll data-testid="lab-overscroll" className="h-24 rounded-lg border border-line overscroll-contain">
      <view className="p-3 gap-2">
        {Array.from({ length: 8 }, (_, i) => <text key={String(i)} className="text-xs">{`${t(labels.containedRow)} ${i + 1}`}</text>)}
      </view>
    </scroll>
  );
}

// A shadow at each edge with more content beyond it, from the edges the scroll reports.
export function EdgesDemo() {
  const many = useLocal(true);
  const start = useLocal(true);
  const end = useLocal(false);
  const t = useSay();
  const rows = many.value ? 12 : 2;
  return (
    <>
      <view className="relative h-32 rounded-lg border border-line overflow-hidden">
        <scroll data-testid="lab-edges-scroll" className="h-full"
          scrollEdgeAction={({ edge, at }) => (edge === 'start' ? start : end).set(at)}>
          <view className="p-3 gap-2">
            {Array.from({ length: rows }, (_, i) => <text key={String(i)} className="text-sm">{`${t(labels.edgeRow)} ${i + 1}`}</text>)}
          </view>
        </scroll>
        <view aria-hidden data-testid="lab-edges-top" className={`absolute top-0 left-0 right-0 h-3 bg-linear-to-b from-text/10 to-transparent transition-opacity duration-150 ${start.value ? 'opacity-0' : 'opacity-100'}`} />
        <view aria-hidden data-testid="lab-edges-bottom" className={`absolute bottom-0 left-0 right-0 h-3 bg-linear-to-t from-text/10 to-transparent transition-opacity duration-150 ${end.value ? 'opacity-0' : 'opacity-100'}`} />
      </view>
      <view className="flex-row items-center gap-2">
        <Button data-testid="lab-edges-few" size="sm" variant="secondary" onClick={() => many.set(false)} label={t(labels.edgesFew)} />
        <Button data-testid="lab-edges-many" size="sm" variant="secondary" onClick={() => many.set(true)} label={t(labels.edgesMany)} />
        <Readout data-testid="lab-edges-state" state={`start=${start.value} end=${end.value}`}>{t(readouts.edges(start.value, end.value))}</Readout>
      </view>
    </>
  );
}

// Frozen rows in a frozen array: a List reuses the rows it already rendered.
const rows = Object.freeze(Array.from({ length: 40 }, (_, index) => Object.freeze({ id: `row-${index + 1}`, label: `Row ${index + 1}` })));

export function FilterDemo() {
  const query = useLocal('');
  const picked = useLocal('');
  const t = useSay();
  const shown = Object.freeze(rows.filter(row => row.label.toLowerCase().includes(query.value.toLowerCase())));
  return (
    <>
      <input type="search" data-testid="lab-controls-search" bind={query} aria-label={t(labels.filterRows)} placeholder={t(labels.filterRows)}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm" />
      <List data-testid="lab-controls-list" className="h-48 rounded-lg border border-line" items={shown} getKey={row => row.id}
        renderItem={row => (
          <button data-testid={`lab-controls-${row.id}`} onClick={() => picked.set(row.label)} className="px-3 py-2 border-b border-line text-sm text-start">{row.label}</button>
        )} />
      <Readout data-testid="lab-filter-values" state={`query=${query.value} picked=${picked.value}`}>{t(readouts.filter(shown.length, picked.value))}</Readout>
    </>
  );
}

/** The Scrolling group: every demo the text table names, drawn by its body. */
export const scrollingDemos = {
  jump: JumpDemo,
  sticky: StickyDemo,
  snap: SnapDemo,
  held: HeldDemo,
  dots: DotsDemo,
  contained: ContainedDemo,
  edges: EdgesDemo,
  filter: FilterDemo,
};
