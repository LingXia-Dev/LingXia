// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Day, Stay, Weekdays, MondayFirst, Booking } from '../../core/src/Calendar/Calendar.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Calendar.lead", "Use a calendar where people choose a day, or a span of days, by looking at a month.")}>
        <Day />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Calendar.examples.Stay", "A span: the first press starts it, the second ends it; past days cannot be chosen")}>
          <Stay />
        </Stage>
        <Stage caption={doc("Calendar.examples.Weekdays", "Days the app rules out are dimmed")}>
          <Weekdays />
        </Stage>
        <Stage caption={doc("Calendar.examples.MondayFirst", "A timetable's week, Monday first for every user")}>
          <MondayFirst />
        </Stage>
        <Stage caption={doc("Calendar.examples.Booking", "Week numbers, and a span of two to seven days: once it starts, days too near or too far are out")}>
          <Booking />
        </Stage>
      </PageSection>
    </>
  );
}
