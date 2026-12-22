// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Units, Icons, Hug, Sizes, StateTwo, StateFive, StateDisabled, Appearance, Filter } from '../../core/src/SegmentedControl/SegmentedControl.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("SegmentedControl.lead", "Use a segmented control to set one value from a few short choices, applied at once.")}>
        <Units />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("SegmentedControl.examples.Icons", "A view switcher of icons alone, and icons beside labels")}>
          <Icons />
        </Stage>
        <Stage caption={doc("SegmentedControl.examples.Hug", "As wide as its segments, above what it sorts")}>
          <Hug />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("SegmentedControl.examples.Sizes", "Small and medium")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("SegmentedControl.examples.StateTwo", "Two choices") })}>
            <StateTwo />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("SegmentedControl.examples.StateFive", "Five choices") })}>
            <StateFive />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("SegmentedControl.examples.StateDisabled", "A disabled segment") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("SegmentedControl.examples.Appearance", "At the end of a setting row")}>
          <Appearance />
        </Stage>
        <Stage caption={doc("SegmentedControl.examples.Filter", "Filtering a list")}>
          <Filter />
        </Stage>
      </PageSection>
    </>
  );
}
