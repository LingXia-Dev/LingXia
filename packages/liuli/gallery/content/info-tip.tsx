// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Storage, Parts, Below, Beside, Sizes, StateClosed, StatePressed, StateOpen, InForm } from '../../core/src/InfoTip/InfoTip.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("InfoTip.lead", "Use an info tip for a short note that explains what is beside it. Tap the info button to open it.")}>
        <Storage />
      </Lead>
      <PageSection title={t('section.parts')}>
        <Stage caption={doc("InfoTip.examples.Parts", "The note over its button")} bare>
          <Parts />
        </Stage>
      </PageSection>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("InfoTip.examples.Below", "Opening below, where there is no room above")}>
          <Below />
        </Stage>
        <Stage caption={doc("InfoTip.examples.Beside", "At the side of the button")}>
          <Beside />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("InfoTip.examples.Sizes", "Small and medium")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("InfoTip.examples.StateClosed", "Closed") })}>
            <StateClosed />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("InfoTip.examples.StatePressed", "Pressed") })}>
            <StatePressed />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("InfoTip.examples.StateOpen", "Open") })}>
            <StateOpen />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("InfoTip.examples.InForm", "Next to a field label")}>
          <InForm />
        </Stage>
      </PageSection>
    </>
  );
}
