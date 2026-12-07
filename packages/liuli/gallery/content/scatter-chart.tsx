// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Groups, Bubbles, LogScale, TimeScale } from '../../charts/src/ScatterChart/ScatterChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ScatterChart.lead", "Use a scatter chart to see whether two measures go together, and how points spread.")}>
        <Groups />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("ScatterChart.examples.Bubbles", "Bubbles sized by a third number")}>
          <Bubbles />
        </Stage>
        <Stage caption={doc("ScatterChart.examples.LogScale", "A log scale for numbers that span powers of ten")}>
          <LogScale />
        </Stage>
        <Stage caption={doc("ScatterChart.examples.TimeScale", "A time scale on round days")}>
          <TimeScale />
        </Stage>
      </PageSection>
    </>
  );
}
