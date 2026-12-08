// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Budget, Spending, Legends, Readout, StateLoading, StateEmpty, StateError } from '../../charts/src/Chart/Chart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Chart.lead", "Use the chart frame around a plot of your own, so it reads and behaves like Liuli's charts.")}>
        <Budget />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Chart.examples.Spending", "Eight parts, each in its own chart colour")}>
          <Spending />
        </Stage>
        <Stage caption={doc("Chart.examples.Legends", "Squares for bars and slices, strokes for lines; the second can hide a series")}>
          <Legends />
        </Stage>
        <Stage caption={doc("Chart.examples.Readout", "The readout: the chosen datum in words and figures")}>
          <Readout />
        </Stage>
      </PageSection>
      <PageSection title={t('section.chart.states')} note={t('section.chart.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("Chart.examples.StateLoading", "While loading") })}>
            <StateLoading />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Chart.examples.StateEmpty", "With no data") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Chart.examples.StateError", "After a failure") })}>
            <StateError />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
