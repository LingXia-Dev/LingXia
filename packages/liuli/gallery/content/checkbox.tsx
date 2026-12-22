// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Basic, WithInfo, Sizes, StateOff, StateOn, StateInvalid, StateReadOnly, StateDisabled, StateMixed, Controlled, Saved } from '../../core/src/Checkbox/Checkbox.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Checkbox.lead", "Use a checkbox for one on/off choice that takes effect when the form is sent.")}>
        <Basic />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Checkbox.examples.WithInfo", "With an info button beside it")}>
          <WithInfo />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Checkbox.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateOff", "Off") })}>
            <StateOff />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateOn", "On") })}>
            <StateOn />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateReadOnly", "Read only, on") })}>
            <StateReadOnly />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Checkbox.examples.StateMixed", "Mixed") })}>
            <StateMixed />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Checkbox.examples.Controlled", "Terms on a sign-up form, with an error")}>
          <Controlled />
        </Stage>
        <Stage caption={doc("Checkbox.examples.Saved", "Saved by an action: busy while it runs, undone with a note if it fails")}>
          <Saved />
        </Stage>
      </PageSection>
    </>
  );
}
