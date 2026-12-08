// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Country, Clearable, Assignee, OwnMatching, WithIcons, Sizes, StateEmpty, StateChosen, StateInvalid, StateDisabled, Shipping } from '../../core/src/Combobox/Combobox.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Combobox.lead", "Use a combobox to choose one option from a list too long to scan, by typing part of its name.")}>
        <Country />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Combobox.examples.Clearable", "Clearable: the clear button takes the choice back")}>
          <Clearable />
        </Stage>
        <Stage caption={doc("Combobox.examples.Assignee", "A second line for options with similar names; one that cannot be chosen is dimmed")}>
          <Assignee />
        </Stage>
        <Stage caption={doc("Combobox.examples.OwnMatching", "The app matches by its own rule: a code finds its airport")}>
          <OwnMatching />
        </Stage>
        <Stage caption={doc("Combobox.examples.WithIcons", "An icon before each option, found by its mark as well as its name")}>
          <WithIcons />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Combobox.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("Combobox.examples.StateEmpty", "Nothing chosen") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Combobox.examples.StateChosen", "Chosen") })}>
            <StateChosen />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Combobox.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Combobox.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Combobox.examples.Shipping", "In a form")}>
          <Shipping />
        </Stage>
      </PageSection>
    </>
  );
}
