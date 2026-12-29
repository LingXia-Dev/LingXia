/** Plays `play` once for each seed of `SEEDS`, or of `seeds`. A failure names the seed and the steps that led to it. */
export async function byChance(what, seeds, play) {
  for (const seed of (process.env.SEEDS ?? seeds).split(',').map(Number)) {
    let state = seed * 7919 + 11;
    const draw = n => ((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 8) % n;
    const pick = of => of[draw(of.length)];
    const steps = [];
    try {
      await play({ seed, draw, pick, steps });
    } catch (cause) {
      throw new Error(`${what}, seed ${seed}: ${cause.message}\n  after ${steps.slice(-25).join('\n  ')}`, { cause });
    }
  }
}
