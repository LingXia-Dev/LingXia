// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Toolbar, Variants, Sizes, StateDefault, StateBusy, StateDisabled, InRows } from '../../core/src/IconButton/IconButton.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("IconButton.lead", "Use an icon button for an action people know by its icon, where a word would crowd the row.")}>
        <Toolbar />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("IconButton.examples.Variants", "Primary, secondary, quiet and destructive; quiet by default")}>
          <Variants />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("IconButton.examples.Sizes", "32, 40 and 48 points square")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("IconButton.examples.StateDefault", "Default") })}>
            <StateDefault />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("IconButton.examples.StateBusy", "While busy") })}>
            <StateBusy />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("IconButton.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("IconButton.examples.InRows", "At the end of a row, named with the row it acts on")}>
          <InRows />
        </Stage>
      </PageSection>
    </>
  );
}
