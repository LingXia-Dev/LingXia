// Generated from the doc file by scripts/generate.mjs; do not edit.
import { WrappedSelect, Info, StateHelp, StateWarning, StateError, StateDisabled } from '../../core/src/Field/Field.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Field.lead", "Use a field to give a control Liuli's label, help text and status when Liuli has no component for it yet.")}>
        <WrappedSelect />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Field.examples.Info", "A note behind an info button beside the label")}>
          <Info />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Field.examples.StateHelp", "With help") })}>
            <StateHelp />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Field.examples.StateWarning", "Warning") })}>
            <StateWarning />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Field.examples.StateError", "With an error") })}>
            <StateError />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Field.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
