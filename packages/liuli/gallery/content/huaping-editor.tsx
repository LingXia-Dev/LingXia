// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Whiteboard, Blank } from '../../huaping/src/HuapingEditor/HuapingEditor.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("HuapingEditor.lead", "Use HuapingEditor to let people sketch an idea, or to review what an agent drew.")} bare>
        <Whiteboard />
      </Lead>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("HuapingEditor.examples.Blank", "An empty board") })}>
            <Blank />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
