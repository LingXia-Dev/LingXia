// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Actions, Tags, FromStart } from '../../core/src/OverflowList/OverflowList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("OverflowList.lead", "Use an overflow list when a line of tags or actions must keep to one row at any width.")}>
        <Actions />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("OverflowList.examples.Tags", "Tags, then a count")}>
          <Tags />
        </Stage>
        <Stage caption={doc("OverflowList.examples.FromStart", "Folding from the start of a path")}>
          <FromStart />
        </Stage>
      </PageSection>
    </>
  );
}
