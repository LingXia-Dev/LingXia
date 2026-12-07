// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Activity, Formats } from '../../core/src/Timestamp/Timestamp.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Timestamp.lead", "Use a timestamp to say when something happened.")}>
        <Activity />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Timestamp.examples.Formats", "Relative, date, time, and date with time")}>
          <Formats />
        </Stage>
      </PageSection>
    </>
  );
}
