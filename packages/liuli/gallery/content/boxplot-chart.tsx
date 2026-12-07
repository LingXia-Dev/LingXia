// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Latency, Delivery } from '../../charts/src/BoxplotChart/BoxplotChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("BoxplotChart.lead", "Use a box plot to compare how values spread within groups, not only their middle.")}>
        <Latency />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("BoxplotChart.examples.Delivery", "Days to deliver by courier, smaller")}>
          <Delivery />
        </Stage>
      </PageSection>
    </>
  );
}
