import { useEnv } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Schedule } from '@liulidesign/core/Schedule';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const times = [['2027-06-07T09:30', '2027-06-07T10:30'], ['2027-06-07T18:00', '2027-06-07T19:00'], ['2027-06-08T10:00', '2027-06-08T15:00'], ['2027-06-09T11:00', '2027-06-09T12:30'], ['2027-06-10', '2027-06-10'], ['2027-06-11T21:00', '2027-06-11T23:00']];

export function render() {
  const w = words(useEnv().language).week;
  return (
    <page title={w.title} className="gap-4 bg-canvas px-5 pt-3">
      <text role="heading" aria-level={1} className="text-3xl font-bold text-text">{w.title}</text>
      <Schedule label={w.label} today="2027-06-07" now={600} hours={[8, 22]} onEventClick={() => undefined}
        events={w.events.map((title, i) => ({ id: `e${i}`, title, start: times[i]![0]!, end: times[i]![1]!, hue: ([1, 5, 3, 2, 7, 6] as const)[i]!, ...(w.room[i] ? { detail: w.room[i]! } : {}) }))} />
    </page>
  );
}
