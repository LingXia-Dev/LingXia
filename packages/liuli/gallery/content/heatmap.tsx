// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Hours, Calendar } from '../../charts/src/Heatmap/Heatmap.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Heatmap.lead", "Use a heatmap to see where a number peaks across two dimensions, or across the days of a year.")}>
        <Hours />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Heatmap.examples.Calendar", "A calendar of days, one column a week")}>
          <Calendar />
        </Stage>
      </PageSection>
    </>
  );
}
