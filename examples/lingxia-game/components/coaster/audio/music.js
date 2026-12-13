// "Sunburst Waltz": an original calliope tune for the park, written as notes and played by oscillators.

const BEAT = 60 / 168;
export const BAR = BEAT * 3;

// [midi, beats]; 0 is a rest
const TUNE = [
  [76, 1], [79, 1], [76, 1], [84, 2], [79, 1], [81, 1], [77, 1], [81, 1], [79, 3],
  [77, 1], [74, 1], [77, 1], [76, 1], [79, 1], [84, 1], [83, 1], [81, 0.5], [83, 0.5], [86, 1], [84, 3],
  [81, 1], [84, 1], [81, 1], [77, 2], [81, 1], [79, 1], [83, 1], [79, 1], [76, 3],
  [74, 0.5], [76, 0.5], [77, 1], [81, 1], [79, 1], [76, 1], [72, 1], [74, 1], [79, 1], [83, 1], [84, 2], [0, 1],
];
const C = [48, [64, 67, 72]], F = [53, [65, 69, 72]], G = [43, [62, 65, 71]], Dm = [50, [62, 65, 69]];
const CHORDS = [C, C, F, C, G, C, G, C, F, F, G, C, Dm, C, G, C];

// lay the tune out bar by bar once
const BARS = CHORDS.map(([bass, chord]) => ({ bass, chord, notes: [] }));
{
  let beat = 0;
  for (const [midi, length] of TUNE) {
    if (midi) BARS[Math.floor(beat / 3 + 1e-6)].notes.push([midi, beat % 3, length]);
    beat += length;
  }
}

const hz = (midi) => 440 * 2 ** ((midi - 69) / 12);

export function createMusic(ctx, out, { paramInputs = true } = {}) {
  let next = 0, bar = 0;
  const tone = (type, freq, t, length, peak, { attack = 0.015, release = 0.09, vibrato = 0, to = out } = {}) => {
    const osc = ctx.createOscillator();
    const amp = ctx.createGain();
    osc.type = type;
    osc.frequency.value = freq;
    if (vibrato && paramInputs) {
      const lfo = ctx.createOscillator(), depth = ctx.createGain();
      lfo.frequency.value = 5.6;
      depth.gain.value = freq * vibrato;
      lfo.connect(depth).connect(osc.frequency);
      lfo.start(t);
      lfo.stop(t + length + release);
    }
    amp.gain.setValueAtTime(0, t);
    amp.gain.linearRampToValueAtTime(peak, t + attack);
    amp.gain.setValueAtTime(peak * 0.8, t + Math.max(attack, length - release));
    amp.gain.linearRampToValueAtTime(0, t + length + release * 0.5);
    osc.connect(amp).connect(to);
    osc.start(t);
    osc.stop(t + length + release);
  };

  function playBar(index, t) {
    const { bass, chord, notes } = BARS[index % BARS.length];
    const second = Math.floor(index / BARS.length) % 2 === 1;
    tone('triangle', hz(bass), t, BEAT * 0.8, 0.5);
    for (const beat of [1, 2]) for (const m of chord) tone('square', hz(m - 12), t + beat * BEAT, BEAT * 0.42, 0.045);
    for (const [midi, at, length] of notes) {
      const when = t + at * BEAT, hold = length * BEAT * 0.9;
      tone('square', hz(midi), when, hold, 0.085, { vibrato: 0.004 });
      tone('sine', hz(midi) * 2.003, when, hold, 0.07, { vibrato: 0.004 });
      tone('triangle', hz(midi) * 0.998, when, hold, 0.12);
      if (second) tone('sine', hz(midi + 24), when, 0.04, 0.05, { attack: 0.003, release: 0.5 });   // glockenspiel
    }
  }

  return {
    /** Queue every bar that starts before `until`. */
    schedule(now, until) {
      if (next < now - BAR) next = now + 0.05;
      while (next < until) {
        playBar(bar++, next);
        next += BAR;
      }
    },
  };
}
