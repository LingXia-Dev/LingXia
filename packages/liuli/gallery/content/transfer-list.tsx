// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Members, Columns } from '../../core/src/TransferList/TransferList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TransferList.lead", "Use a transfer list when people pick many items and need to see both sides.")}>
        <Members />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TransferList.examples.Columns", "A short list without the searches")}>
          <Columns />
        </Stage>
      </PageSection>
    </>
  );
}
