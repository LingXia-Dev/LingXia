// Metres along the front car's path. A wider window on fast sections keeps the
// gold band reachable for roughly a second even on the first descent.
export const stops = [
  { name: 'drop', centre: 224, radius: 35 },
  { name: 'loop', centre: 341, radius: 44 },
  { name: 'roll', centre: 525, radius: 50 },
  { name: 'hills', centre: 704, radius: 52 },
  { name: 'lake', centre: 919, radius: 52 },
  { name: 'exit', centre: 1062, radius: 46 },
] as const;

export type PhotoRun = { index: number; marks: readonly number[]; offset: number };

export function startRun(): PhotoRun {
  return { index: 0, marks: [], offset: -2 };
}

export function advance(run: PhotoRun, metres: number): PhotoRun {
  let { index, marks } = run;
  while (index < stops.length) {
    const { centre, radius } = stops[index];
    const offset = (metres - centre) / radius;
    if (offset <= 1) {
      // Hold the marker where the shutter fired until the next landmark.
      if (marks.length > index) return run;
      return { index, marks, offset };
    }
    if (marks.length === index) marks = [...marks, 0];
    index++;
  }
  return { index, marks, offset: 1 };
}

// Score the marker the player actually saw, including at a low frame rate.
export function snap(run: PhotoRun): PhotoRun {
  if (run.index >= stops.length || run.marks.length > run.index || Math.abs(run.offset) > 1) return run;
  const points = Math.abs(run.offset) <= 0.25 ? 2 : 1;
  return { ...run, marks: [...run.marks, points] };
}
