// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Players, Single } from '../../charts/src/RadarChart/RadarChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("RadarChart.lead", "Use a radar chart to compare a few things on several measures of one scale.")}>
        <Players />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("RadarChart.examples.Single", "One series, its rim a round number")}>
          <Single />
        </Stage>
      </PageSection>
    </>
  );
}
