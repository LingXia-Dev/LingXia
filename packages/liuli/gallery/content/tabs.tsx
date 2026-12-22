// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Sections, Icons, Fitted, StateUnderline, StateDisabled } from '../../core/src/Tabs/Tabs.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Tabs.lead", "Use tabs to switch one area between a few peers. Each tab is a place, not an action.")}>
        <Sections />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Tabs.examples.Icons", "Icons and a count; icon-only tabs")}>
          <Icons />
        </Stage>
        <Stage caption={doc("Tabs.examples.Fitted", "Six tabs as wide as their labels; the row scrolls and the chosen tab is brought into view")}>
          <Fitted />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Tabs.examples.StateUnderline", "Default") })}>
            <StateUnderline />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Tabs.examples.StateDisabled", "A disabled tab") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
