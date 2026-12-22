// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Visits, Budget } from '../../charts/src/SankeyChart/SankeyChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("SankeyChart.lead", "Use a sankey chart for an amount that flows between stages, each flow as wide as its amount.")}>
        <Visits />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("SankeyChart.examples.Budget", "Income and spending through one budget")}>
          <Budget />
        </Stage>
      </PageSection>
    </>
  );
}
