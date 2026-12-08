// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Phones, LineItems, Links, Ordered, StateDisabled } from '../../core/src/ListInput/ListInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ListInput.lead", "Use a list input when one field holds several values that are typed, not picked.")}>
        <Phones />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("ListInput.examples.LineItems", "Columns: fields side by side, headed once and lined up down the rows")}>
          <LineItems />
        </Stage>
        <Stage caption={doc("ListInput.examples.Links", "Empty and required: the error says what to add")}>
          <Links />
        </Stage>
        <Stage caption={doc("ListInput.examples.Ordered", "Ordered: drag a row by its grip, or move it with the arrow keys")}>
          <Ordered />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("ListInput.examples.StateDisabled", "Disabled, with the reason") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
