// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Invoice, Stacked, Shortened } from '../../core/src/MetadataList/MetadataList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("MetadataList.lead", "Use a metadata list for the facts about one record.")}>
        <Invoice />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("MetadataList.examples.Stacked", "Each label over its value, two to a line")}>
          <Stacked />
        </Stage>
        <Stage caption={doc("MetadataList.examples.Shortened", "The first facts, and the rest a press away")}>
          <Shortened />
        </Stage>
      </PageSection>
    </>
  );
}
