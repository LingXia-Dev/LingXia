import { useLocal } from '@lingxia/view';
import type { ChartSeries } from '../Chart/Chart';
import { RadarChart } from './RadarChart';

const skills = [
  { skill: 'Speed', ana: 8, ben: 6 }, { skill: 'Accuracy', ana: 6, ben: 9 }, { skill: 'Stamina', ana: 7, ben: 5 },
  { skill: 'Teamwork', ana: 9, ben: 7 }, { skill: 'Strategy', ana: 5, ben: 8 }, { skill: 'Defence', ana: 6, ben: 6 },
];
const players: readonly ChartSeries<(typeof skills)[number]>[] = [{ field: 'ana', label: 'Ana' }, { field: 'ben', label: 'Ben' }];

/** Two players' scores out of ten over each other: tap near a spoke to read both; the legend shows and hides each. */
export function Players() {
  const skill = useLocal<string | null>(null);
  return (
    <RadarChart
      rows={skills}
      x="skill"
      y={players}
      label="Scores by skill"
      title="Scores"
      description="Out of 10"
      domainMax={10}
      bind={skill}
      defaultHiddenSeries={[]}
      data-testid="players"
    />
  );
}

const coffee = [
  { note: 'Acidity', score: 7.5 }, { note: 'Body', score: 6 }, { note: 'Sweetness', score: 8 }, { note: 'Bitterness', score: 3.5 }, { note: 'Aroma', score: 8.5 },
];

/** One series, its rim a round number above the largest score. */
export function Single() {
  return <RadarChart rows={coffee} x="note" y="score" label="Tasting notes" title="Tasting notes" description="House blend" size="sm" data-testid="coffee" />;
}

export function Specimen() {
  return <RadarChart rows={skills} x="skill" y={players} label="Scores by skill" domainMax={10} legendPlacement="none" size="sm" />;
}
