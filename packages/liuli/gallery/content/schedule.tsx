// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Week, Month, Agenda, Day } from '../../core/src/Schedule/Schedule.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Schedule.lead", "Use a schedule to show events across a day, a week or a month.")}>
        <Week />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Schedule.examples.Month", "A month: each day's first two events and how many more")}>
          <Month />
        </Stage>
        <Stage caption={doc("Schedule.examples.Agenda", "A list: the week's events under their days, the view a phone opens on")}>
          <Agenda />
        </Stage>
        <Stage caption={doc("Schedule.examples.Day", "One day, read only")}>
          <Day />
        </Stage>
      </PageSection>
    </>
  );
}
