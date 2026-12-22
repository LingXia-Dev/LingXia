// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Notifications, AtLeastOne, WithUnavailable, SelectAll, WithEndContent, Divided, Inline, Sizes, StateDisabled } from '../../core/src/CheckboxList/CheckboxList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("CheckboxList.lead", "Use a checkbox list when a question has a few answers and any number of them can be chosen.")}>
        <Notifications />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("CheckboxList.examples.AtLeastOne", "A rule about the group, shown while the choice breaks it")}>
          <AtLeastOne />
        </Stage>
        <Stage caption={doc("CheckboxList.examples.WithUnavailable", "An option that cannot be chosen stays in the list, with its reason")}>
          <WithUnavailable />
        </Stage>
        <Stage caption={doc("CheckboxList.examples.SelectAll", "A box that chooses all, with a dash while some are chosen")}>
          <SelectAll />
        </Stage>
        <Stage caption={doc("CheckboxList.examples.WithEndContent", "Something at the end of each option: a size, a price")}>
          <WithEndContent />
        </Stage>
        <Stage caption={doc("CheckboxList.examples.Divided", "Rows ruled apart, for a longer list in settings")}>
          <Divided />
        </Stage>
        <Stage caption={doc("CheckboxList.examples.Inline", "Horizontal, for two or three short options")}>
          <Inline />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("CheckboxList.examples.Sizes", "Small and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("CheckboxList.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
