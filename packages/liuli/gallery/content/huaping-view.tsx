// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Whiteboard, InText, Previews, Empty } from '../../huaping/src/HuapingView/HuapingView.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("HuapingView.lead", "Use HuapingView to show a sketch or a diagram people can move around in.")} bare>
        <Whiteboard />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("HuapingView.examples.InText", "Inside a text")} bare>
          <InText />
        </Stage>
        <Stage caption={doc("HuapingView.examples.Previews", "A list of drawings")} bare>
          <Previews />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("HuapingView.examples.Empty", "Nothing drawn yet") })}>
            <Empty />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
