// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Spending, Solid, Merged, Sizes, StateSelected, StateWhole, StateLoading, StateEmpty, StateError } from '../../charts/src/PieChart/PieChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("PieChart.lead", "Use a pie chart to show how one total divides into a few parts.")}>
        <Spending />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("PieChart.examples.Solid", "A solid pie, when no total is needed")}>
          <Solid />
        </Stage>
        <Stage caption={doc("PieChart.examples.Merged", "Eight parts: four keep a slice, the rest share a neutral one")}>
          <Merged />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("PieChart.examples.Sizes", "Small and large, the legend left out")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.pieChart.states')} note={t('section.pieChart.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("PieChart.examples.StateSelected", "One chosen") })}>
            <StateSelected />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("PieChart.examples.StateWhole", "One part") })}>
            <StateWhole />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("PieChart.examples.StateLoading", "While loading") })}>
            <StateLoading />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("PieChart.examples.StateEmpty", "With no data") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("PieChart.examples.StateError", "After a failure") })}>
            <StateError />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
