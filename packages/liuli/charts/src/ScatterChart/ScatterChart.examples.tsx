import { useLocal } from '@lingxia/view';
import { ScatterChart } from './ScatterChart';

// Heights and weights of three groups, fixed so the picture is the same each time.
const people = Array.from({ length: 36 }, (_, index) => {
  const group = ['Rowers', 'Runners', 'Climbers'][index % 3];
  const height = 158 + ((index * 37) % 34) + (group === 'Rowers' ? 8 : 0);
  const weight = Math.round((height - 100) * (group === 'Runners' ? 0.82 : group === 'Rowers' ? 1.02 : 0.92) + ((index * 13) % 9) - 4);
  return { id: `p${index + 1}`, height, weight, group };
});

/** Three groups by color: tap a point to read it; the legend shows and hides a group. */
export function Groups() {
  const point = useLocal<string | null>(null);
  return (
    <ScatterChart
      rows={people}
      x="height"
      y="weight"
      xLabel="Height (cm)"
      yLabel="Weight (kg)"
      groupField="group"
      keyField="id"
      label="Height and weight by sport"
      title="Height and weight"
      description="36 athletes"
      bind={point}
      defaultHiddenSeries={[]}
      data-testid="people"
    />
  );
}

const cities = [
  { city: 'Northport', density: 4200, income: 52000, population: 820000 },
  { city: 'Eastfield', density: 1800, income: 61000, population: 240000 },
  { city: 'Lakeside', density: 2600, income: 47000, population: 410000 },
  { city: 'Riverton', density: 6100, income: 68000, population: 1900000 },
  { city: 'Hillcrest', density: 900, income: 39000, population: 95000 },
  { city: 'Bayview', density: 3500, income: 58000, population: 610000 },
  { city: 'Westgate', density: 5200, income: 72000, population: 1300000 },
];


// Body mass spans seven powers of ten; on a log scale each power takes the same room.
const animals = [
  { name: 'Bat', kg: 0.02, years: 20 }, { name: 'Mouse', kg: 0.03, years: 2 }, { name: 'Rat', kg: 0.3, years: 3 },
  { name: 'Rabbit', kg: 2, years: 9 }, { name: 'Cat', kg: 4, years: 15 }, { name: 'Dog', kg: 20, years: 13 },
  { name: 'Human', kg: 70, years: 80 }, { name: 'Horse', kg: 500, years: 30 }, { name: 'Elephant', kg: 5000, years: 70 },
  { name: 'Whale', kg: 90000, years: 90 },
];

/** A log scale: x by powers of ten, for numbers that span them. */
export function LogScale() {
  const animal = useLocal<string | null>(null);
  return (
    <ScatterChart rows={animals} x="kg" y="years" keyField="name" xScale="log" xLabel="Body mass (kg)" yLabel="Lifespan (years)"
      label="Lifespan by body mass" title="Lifespan by body mass" bind={animal} data-testid="animals" />
  );
}

// A reading every two hours over three days, from midnight UTC on 1 March 2026.
const start = 1_772_323_200_000;
const readings = Array.from({ length: 37 }, (_, index) => ({
  at: start + index * 7_200_000,
  celsius: Math.round((12 + 6 * Math.sin(((index % 12) - 3) * Math.PI / 6) + index / 12) * 10) / 10,
}));

/** A time scale: x as instants, marked on round days in the page's time zone. */
export function TimeScale() {
  return (
    <ScatterChart rows={readings} x="at" y="celsius" xScale="time" yLabel="°C" label="Temperature over three days" title="Temperature"
      size="sm" data-testid="readings" />
  );
}

/** Bubbles: each city's size is its population. */
export function Bubbles() {
  return (
    <ScatterChart
      rows={cities}
      x="density"
      y="income"
      sizeField="population"
      keyField="city"
      xLabel="People per km²"
      yLabel="Median income"
      label="Density, income and population by city"
      title="Cities"
      description="Bubble size is population"
      data-testid="cities"
    />
  );
}

export function Specimen() {
  return <ScatterChart rows={people} x="height" y="weight" groupField="group" label="Height and weight" legendPlacement="none" size="xs" className="w-28 self-center" />;
}
