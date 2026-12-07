// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Revision, Inline, Block, NoChanges } from '../../jinshu/src/JinshuDiff/JinshuDiff.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("JinshuDiff.lead", "Use JinshuDiff to show what changed between two versions of a document.")} bare>
        <Revision />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("JinshuDiff.examples.Inline", "Inline")} bare>
          <Inline />
        </Stage>
        <Stage caption={doc("JinshuDiff.examples.Block", "Block")} bare>
          <Block />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("JinshuDiff.examples.NoChanges", "No changes") })}>
            <NoChanges />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
