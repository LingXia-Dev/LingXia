// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Storage, Sales } from '../../charts/src/TreemapChart/TreemapChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TreemapChart.lead", "Use a treemap to show what makes up a whole when there are many parts.")}>
        <Storage />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TreemapChart.examples.Sales", "Units sold by product, one colour")}>
          <Sales />
        </Stage>
      </PageSection>
    </>
  );
}
