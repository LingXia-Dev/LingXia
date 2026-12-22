// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Orders, Grouped, Signed, Month, Target, Trend, Errors, WithLines, WithLinesShared, Sizes, StateSelected, StateLoading, StateEmpty, StateError } from '../../charts/src/BarChart/BarChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("BarChart.lead", "Use a bar chart to compare amounts across a few categories.")}>
        <Orders />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("BarChart.examples.Grouped", "Two series side by side; the legend shows and hides each")}>
          <Grouped />
        </Stage>
        <Stage caption={doc("BarChart.examples.Signed", "Above and below zero, on one line")}>
          <Signed />
        </Stage>
        <Stage caption={doc("BarChart.examples.Month", "Thirty bars: narrower, with the labels that fit")}>
          <Month />
        </Stage>
        <Stage caption={doc("BarChart.examples.Target", "A target and an average, their labels clear of the figures")}>
          <Target />
        </Stage>
        <Stage caption={doc("BarChart.examples.Trend", "The trend across the bars, and the week a challenge ran")}>
          <Trend />
        </Stage>
        <Stage caption={doc("BarChart.examples.Errors", "Means with their intervals as error bars")}>
          <Errors />
        </Stage>
        <Stage caption={doc("BarChart.examples.WithLines", "With lines: orders and conversion, each on its own scale")}>
          <WithLines />
        </Stage>
        <Stage caption={doc("BarChart.examples.WithLinesShared", "With lines on the bars' scale: sales against a target")}>
          <WithLinesShared />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("BarChart.examples.Sizes", "Small without labels, and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.barChart.states')} note={t('section.barChart.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("BarChart.examples.StateSelected", "One chosen") })}>
            <StateSelected />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("BarChart.examples.StateLoading", "While loading") })}>
            <StateLoading />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("BarChart.examples.StateEmpty", "With no data") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("BarChart.examples.StateError", "After a failure") })}>
            <StateError />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
