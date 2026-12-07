// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Guests, Weight, Price, Budget, Sizes, StateEmpty, StateAtMinimum, StateInvalid, StateDisabled } from '../../core/src/NumberInput/NumberInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("NumberInput.lead", "Use a number input for an amount people type or nudge: a count, a weight, a price.")}>
        <Guests />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("NumberInput.examples.Weight", "A unit after the number, and steps of a tenth")}>
          <Weight />
        </Stage>
        <Stage caption={doc("NumberInput.examples.Price", "A typed number: a currency sign, no steppers, marked optional")}>
          <Price />
        </Stage>
        <Stage caption={doc("NumberInput.examples.Budget", "Formatted once left, and checked then")}>
          <Budget />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("NumberInput.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("NumberInput.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("NumberInput.examples.StateAtMinimum", "At the minimum") })}>
            <StateAtMinimum />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("NumberInput.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("NumberInput.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
