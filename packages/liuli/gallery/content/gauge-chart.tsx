// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Score, Rings, Bullets } from '../../charts/src/GaugeChart/GaugeChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("GaugeChart.lead", "Use a gauge chart to show how far a measure has come against its scale.")}>
        <Score />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("GaugeChart.examples.Rings", "Three goals as rings")}>
          <Rings />
        </Stage>
        <Stage caption={doc("GaugeChart.examples.Bullets", "Sales by region on shaded ranges, each against its goal")}>
          <Bullets />
        </Stage>
      </PageSection>
    </>
  );
}
