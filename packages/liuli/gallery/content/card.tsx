// Generated from the doc file by scripts/generate.mjs; do not edit.
import { WithActions, Variants, Floating, ToPage, StateUnselected, StateSelected, StateDisabled, Choice, Several } from '../../core/src/Card/Card.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Card.lead", "Use a card to group content that belongs together, and a clickable card when the whole card opens or chooses something.")} bare>
        <WithActions />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Card.examples.Variants", "Outlined, raised and sunken")} bare>
          <Variants />
        </Stage>
        <Stage caption={doc("Card.examples.Floating", "Floating, over a map or a picture")} bare>
          <Floating />
        </Stage>
        <Stage caption={doc("Card.examples.ToPage", "Going to a page, with a Like button of its own")} bare>
          <ToPage />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Card.examples.StateUnselected", "Clickable") })}>
            <StateUnselected />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Card.examples.StateSelected", "Selected") })}>
            <StateSelected />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Card.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Card.examples.Choice", "Choosing a plan")} bare>
          <Choice />
        </Stage>
        <Stage caption={doc("Card.examples.Several", "Choosing topics to follow")} bare>
          <Several />
        </Stage>
      </PageSection>
    </>
  );
}
