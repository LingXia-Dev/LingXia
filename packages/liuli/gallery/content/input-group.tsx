// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Price, Website, Invite, Checked, Sizes, StateDisabled } from '../../core/src/InputGroup/InputGroup.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("InputGroup.lead", "Use an input group when a field needs fixed text, a choice or an action joined to it to make one value.")}>
        <Price />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("InputGroup.examples.Website", "Fixed text before the field")}>
          <Website />
        </Stage>
        <Stage caption={doc("InputGroup.examples.Invite", "A field and its action")}>
          <Invite />
        </Stage>
        <Stage caption={doc("InputGroup.examples.Checked", "Help and a status for the group as a whole")}>
          <Checked />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("InputGroup.examples.Sizes", "The group sets the size of its controls")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("InputGroup.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
