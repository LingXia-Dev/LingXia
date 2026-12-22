// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Profit, Members } from '../../charts/src/WaterfallChart/WaterfallChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("WaterfallChart.lead", "Use a waterfall chart to show how a starting amount is moved, step by step, to a total.")}>
        <Profit />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("WaterfallChart.examples.Members", "Members won and lost from a starting count")}>
          <Members />
        </Stage>
      </PageSection>
    </>
  );
}
