// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Country, Sizes, StateEmpty, StateChosen, StateInvalid, StateDisabled, Required, Grouped } from '../../core/src/Select/Select.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Select.lead", "Use a select when there are too many options to show at once, or the choice matters less than the space.")}>
        <Country />
      </Lead>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Select.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Select.examples.StateEmpty", "Nothing chosen") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Select.examples.StateChosen", "Chosen") })}>
            <StateChosen />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Select.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Select.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Select.examples.Required", "Inviting someone, after a send with no role")}>
          <Required />
        </Stage>
        <Stage caption={doc("Select.examples.Grouped", "A time zone, grouped by region")}>
          <Grouped />
        </Stage>
      </PageSection>
    </>
  );
}
