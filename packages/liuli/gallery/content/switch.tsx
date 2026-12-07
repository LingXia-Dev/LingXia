// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Basic, InList, WithInfo, Saved, LabelHidden, SavedLabelHidden, Sizes, StateOff, StateOn, StateReadOnlyOn, StateDisabledOff, StateDisabledOn } from '../../core/src/Switch/Switch.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Switch.lead", "Use a switch for a setting that takes effect the moment it flips. On a form that is sent later, use a checkbox.")}>
        <Basic />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Switch.examples.InList", "As rows in a list, beside an Item")}>
          <InList />
        </Stage>
        <Stage caption={doc("Switch.examples.WithInfo", "With an info button: the words beside the track, which alone flips it")}>
          <WithInfo />
        </Stage>
        <Stage caption={doc("Switch.examples.Saved", "Saved by an action: busy while it runs, undone with a note if it fails")}>
          <Saved />
        </Stage>
        <Stage caption={doc("Switch.examples.LabelHidden", "With its label hidden, in a row that names it")}>
          <LabelHidden />
        </Stage>
        <Stage caption={doc("Switch.examples.SavedLabelHidden", "Label hidden, when the action fails: a mark beside it, or a line in its Item")}>
          <SavedLabelHidden />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Switch.examples.Sizes", "Small (36 by 20) for dense rows, medium (44 by 26) by default")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Switch.examples.StateOff", "Off") })}>
            <StateOff />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Switch.examples.StateOn", "On") })}>
            <StateOn />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Switch.examples.StateReadOnlyOn", "Read only, on") })}>
            <StateReadOnlyOn />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Switch.examples.StateDisabledOff", "Disabled, off") })}>
            <StateDisabledOff />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Switch.examples.StateDisabledOn", "Disabled, on") })}>
            <StateDisabledOn />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
