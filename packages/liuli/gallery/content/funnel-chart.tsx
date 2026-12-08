// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Checkout, Hiring } from '../../charts/src/FunnelChart/FunnelChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("FunnelChart.lead", "Use a funnel chart for a process people move through in order, and where they drop out.")}>
        <Checkout />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("FunnelChart.examples.Hiring", "A hiring round, smaller, in the second colour")}>
          <Hiring />
        </Stage>
      </PageSection>
    </>
  );
}
