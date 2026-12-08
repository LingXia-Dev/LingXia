// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Weight, Area, Smooth, Series, Marks, Gaps, Goal, Events, Errors, LogScale, Sizes, StateSingle, StateLoading, StateEmpty, StateError, Selected } from '../../charts/src/LineChart/LineChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("LineChart.lead", "Use a line chart to show how a number moves over time.")}>
        <Weight />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("LineChart.examples.Area", "An area: an amount, measured from zero")}>
          <Area />
        </Stage>
        <Stage caption={doc("LineChart.examples.Smooth", "Smoothed: through every reading, never beyond one")}>
          <Smooth />
        </Stage>
        <Stage caption={doc("LineChart.examples.Series", "Three series, told apart by dash and colour")}>
          <Series />
        </Stage>
        <Stage caption={doc("LineChart.examples.Marks", "The highest and lowest, worked out from the data")}>
          <Marks />
        </Stage>
        <Stage caption={doc("LineChart.examples.Gaps", "Missing readings stay gaps")}>
          <Gaps />
        </Stage>
        <Stage caption={doc("LineChart.examples.Goal", "A goal across the plot, named with its value")}>
          <Goal />
        </Stage>
        <Stage caption={doc("LineChart.examples.Events", "A release and an outage marked where they happened, and the trend")}>
          <Events />
        </Stage>
        <Stage caption={doc("LineChart.examples.Errors", "Readings with their error bars")}>
          <Errors />
        </Stage>
        <Stage caption={doc("LineChart.examples.LogScale", "A log scale: each power of ten the same height")}>
          <LogScale />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("LineChart.examples.Sizes", "Small without labels, and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.lineChart.states')} note={t('section.lineChart.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("LineChart.examples.StateSingle", "With one value: a dot, since one point makes no line") })}>
            <StateSingle />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("LineChart.examples.StateLoading", "While loading") })}>
            <StateLoading />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("LineChart.examples.StateEmpty", "With no data") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("LineChart.examples.StateError", "After a failure") })}>
            <StateError />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("LineChart.examples.Selected", "Drag across the plot, or use the arrow keys, to read a month")}>
          <Selected />
        </Stage>
      </PageSection>
    </>
  );
}
