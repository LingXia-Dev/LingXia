// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Labels, Empty, WithIconsAndDescriptions, StateDisabled, Team } from '../../core/src/MultiSelect/MultiSelect.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("MultiSelect.lead", "Use a multi-select to choose several things from a long list.")}>
        <Labels />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("MultiSelect.examples.Empty", "Empty and required, with an error")}>
          <Empty />
        </Stage>
        <Stage caption={doc("MultiSelect.examples.WithIconsAndDescriptions", "An icon and a second line in the list; the token keeps the name")}>
          <WithIconsAndDescriptions />
        </Stage>
        <Stage caption={doc("MultiSelect.examples.StateDisabled", "Disabled, with the reason")}>
          <StateDisabled />
        </Stage>
        <Stage caption={doc("MultiSelect.examples.Team", "A long list: search it, choose all; past three, the rest are counted")}>
          <Team />
        </Stage>
      </PageSection>
    </>
  );
}
