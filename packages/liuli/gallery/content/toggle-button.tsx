// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Filters, Icons, Toolbar, Group, Sizes, StateOff, StateOn, StateDisabled, StateDisabledOn, WordWrap } from '../../core/src/ToggleButton/ToggleButton.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ToggleButton.lead", "Use a toggle button to turn one option on or off right where it applies.")}>
        <Filters />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("ToggleButton.examples.Icons", "An icon beside the label, an icon that changes when on, and icon-only")}>
          <Icons />
        </Stage>
        <Stage caption={doc("ToggleButton.examples.Toolbar", "Ghost, in a toolbar beside icon buttons")}>
          <Toolbar />
        </Stage>
        <Stage caption={doc("ToggleButton.examples.Group", "Attached in a ButtonGroup, sized by it")}>
          <Group />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("ToggleButton.examples.Sizes", "Small, medium and large, on")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("ToggleButton.examples.StateOff", "Off") })}>
            <StateOff />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("ToggleButton.examples.StateOn", "On") })}>
            <StateOn />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("ToggleButton.examples.StateDisabled", "Disabled, off") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("ToggleButton.examples.StateDisabledOn", "Disabled, on") })}>
            <StateDisabledOn />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("ToggleButton.examples.WordWrap", "A view option beside what it changes")}>
          <WordWrap />
        </Stage>
      </PageSection>
    </>
  );
}
