// Every sound of the ride, synthesised. LingXia port: the live AudioContext only (the original also rendered
// recordings offline; that part is left out).
import { createMusic } from './music.js';
import { Rng, clamp, saturate, smoothstep, lerp } from '../core/math.js';
import { RIDE } from '../track/layout.js';

function noiseBuffer(ctx, seconds, colour, seed) {
  const n = Math.floor(ctx.sampleRate * seconds);
  const buffer = ctx.createBuffer(1, n, ctx.sampleRate);
  const data = buffer.getChannelData(0);
  const rng = new Rng(seed);
  let b0 = 0, b1 = 0, b2 = 0, last = 0;
  for (let i = 0; i < n; i++) {
    const white = rng.next() * 2 - 1;
    if (colour === 'pink') {
      b0 = 0.99765 * b0 + white * 0.099046;
      b1 = 0.963 * b1 + white * 0.2965164;
      b2 = 0.57 * b2 + white * 1.0526913;
      data[i] = (b0 + b1 + b2 + white * 0.1848) * 0.19;
    } else if (colour === 'brown') {
      last = (last + 0.02 * white) / 1.02;
      data[i] = last * 3.4;
    } else data[i] = white;
  }
  // crossfade the seam so the loop never ticks
  const fade = Math.floor(ctx.sampleRate * 0.05);
  for (let i = 0; i < fade; i++) data[n - fade + i] = lerp(data[n - fade + i], data[i], i / fade);
  return buffer;
}

function impulse(ctx, seconds, seed) {
  const n = Math.floor(ctx.sampleRate * seconds);
  const buffer = ctx.createBuffer(2, n, ctx.sampleRate);
  for (let ch = 0; ch < 2; ch++) {
    const data = buffer.getChannelData(ch);
    const rng = new Rng(seed + ch);
    for (let i = 0; i < n; i++) data[i] = (rng.next() * 2 - 1) * (1 - i / n) ** 2.6;
  }
  return buffer;
}

const VOWELS = {
  ah: [850, 1250, 2800], ee: [360, 2300, 3100], oh: [520, 900, 2600], oo: [360, 820, 2500], eh: [600, 1850, 2650],
};

/**
 * LingXia port: what this context's Web Audio offers beyond the core nodes. Optional members are read by
 * string key: the View build refuses a dotted reference to a node it lacks anywhere in the source, comments
 * and guarded tests included.
 */
export function audioFeatures(ctx) {
  let paramInputs = true;
  const a = ctx.createGain(), b = ctx.createGain();
  try { a.connect(b.gain); a.disconnect(); } catch { paramInputs = false; }
  return {
    compressor: typeof ctx['createDynamicsCompressor'] === 'function',
    convolver: typeof ctx['createConvolver'] === 'function',
    /** connect(AudioParam): LFOs on gains and frequencies. */
    paramInputs,
  };
}

export function createEngine(ctx, destination = ctx.destination) {
  const rng = new Rng(2024);
  const has = audioFeatures(ctx);

  const master = ctx.createGain();
  master.gain.value = 0.9;
  if (has.compressor) {
    const squash = ctx['createDynamicsCompressor']();
    squash.threshold.value = -13;
    squash.knee.value = 10;
    squash.ratio.value = 4.5;
    squash.attack.value = 0.004;
    squash.release.value = 0.22;
    master.connect(squash).connect(destination);
  } else {
    // No compressor: a fixed trim keeps the scream choruses from clipping instead.
    const trim = ctx.createGain();
    trim.gain.value = 0.55;
    master.connect(trim).connect(destination);
  }

  const gain = (value, to) => { const g = ctx.createGain(); g.gain.value = value; if (to) g.connect(to); return g; };
  /** An LFO `source` into `param` through a depth gain; nothing when the mixer takes no param inputs. */
  const modulate = (source, depth, param) => {
    if (!has.paramInputs) return false;
    source.connect(gain(depth, param));
    return true;
  };
  const filter = (type, freq, q, to) => {
    const f = ctx.createBiquadFilter();
    f.type = type;
    f.frequency.value = freq;
    f.Q.value = q;
    f.connect(to);
    return f;
  };
  const panner = (pan, to) => {
    if (!ctx.createStereoPanner) return gain(1, to);
    const p = ctx.createStereoPanner();
    p.pan.value = pan;
    p.connect(to);
    return p;
  };

  // buses
  const rideBus = gain(1, master);            // wheels, chain, wind
  const voiceBus = gain(1, master);           // screams
  const parkBus = gain(1, master);            // crowd, birds
  const musicBus = gain(0.16, master);
  // the reverb, where the mixer has a convolver: the tunnel's boom and a little outdoor air
  const verb = has.convolver ? ctx['createConvolver']() : null;
  if (verb) {
    verb.buffer = impulse(ctx, 1.7, 5);
    verb.connect(gain(1.1, master));
  }
  const send = gain(0, verb);                 // opens up inside the tunnel
  if (verb) {
    rideBus.connect(send);
    voiceBus.connect(send);
    const outdoor = gain(0.1, verb);          // a little air round the voices and the tune
    voiceBus.connect(outdoor);
    musicBus.connect(outdoor);
  }

  const buffers = {
    white: noiseBuffer(ctx, 3.1, 'white', 11),
    pink: noiseBuffer(ctx, 4.3, 'pink', 12),
    brown: noiseBuffer(ctx, 5.2, 'brown', 13),
    pink2: noiseBuffer(ctx, 3.7, 'pink', 14),
  };
  const loop = (name, to, rate = 1) => {
    const src = ctx.createBufferSource();
    src.buffer = buffers[name];
    src.loop = true;
    src.playbackRate.value = rate;
    src.connect(to);
    src.start(0, rng.next() * 2);
    return src;
  };

  // ---- continuous layers
  const wind = [-0.55, 0.55].map((pan, i) => {
    const level = gain(0, panner(pan, rideBus));
    const high = filter('highpass', 140, 0.4, level);
    const band = filter('bandpass', 500, 0.55, high);
    loop(i ? 'pink2' : 'pink', band);
    const hiss = gain(0, panner(pan, rideBus));
    loop('white', filter('highpass', 3200, 0.5, hiss), i ? 1.07 : 0.93);
    return { level, band, hiss };
  });
  const rumbleGain = gain(0, rideBus);
  const rumbleLow = filter('lowpass', 140, 0.7, rumbleGain);
  loop('brown', rumbleLow);
  const roarGain = gain(0, rideBus);
  const roarBand = filter('bandpass', 520, 2.2, roarGain);
  loop('pink', roarBand, 0.8);
  const singGain = gain(0, rideBus);          // the steel singing under the wheels
  const singBand = filter('bandpass', 1150, 11, singGain);
  loop('pink2', singBand, 1.1);
  const chainGain = gain(0, rideBus);
  const chainBand = filter('bandpass', 780, 3.5, chainGain);
  const chainChop = gain(0.5, chainBand);
  loop('white', chainChop, 0.6);
  const chainLfo = ctx.createOscillator();
  chainLfo.type = 'square';
  chainLfo.frequency.value = 17;
  if (modulate(chainLfo, 0.5, chainChop.gain)) chainLfo.start();
  const motorGain = gain(0, rideBus);
  const motor = ctx.createOscillator();
  motor.type = 'sawtooth';
  motor.frequency.value = 58;
  motor.connect(filter('lowpass', 210, 0.8, motorGain));
  motor.start();
  const brakeGain = gain(0, rideBus);
  loop('white', filter('bandpass', 4300, 6, brakeGain), 1.2);

  const crowdGain = gain(0, parkBus);
  for (const [freq, q, pan, rate] of [[430, 0.9, -0.4, 0.23], [900, 1.4, 0.35, 0.37], [1600, 2.0, 0.1, 0.53]]) {
    const level = gain(0.5, panner(pan, crowdGain));
    loop('pink', filter('bandpass', freq, q, level), 0.7 + rate);
    const lfo = ctx.createOscillator();
    lfo.frequency.value = rate;
    if (modulate(lfo, 0.28, level.gain)) lfo.start();
  }

  const music = createMusic(ctx, musicBus, has);

  // ---- one-shots
  const burst = (t, { buffer = 'white', type = 'bandpass', freq = 2000, q = 1, peak = 0.3, attack = 0.002, decay = 0.08, to = rideBus, sweep = null }) => {
    const src = ctx.createBufferSource();
    src.buffer = buffers[buffer];
    const f = ctx.createBiquadFilter();
    f.type = type;
    f.frequency.setValueAtTime(freq, t);
    if (sweep) f.frequency.exponentialRampToValueAtTime(sweep, t + attack + decay);
    f.Q.value = q;
    const amp = ctx.createGain();
    amp.gain.setValueAtTime(0, t);
    amp.gain.linearRampToValueAtTime(peak, t + attack);
    amp.gain.exponentialRampToValueAtTime(0.0008, t + attack + decay);
    src.connect(f).connect(amp).connect(to);
    src.start(t, rng.next() * 2);
    src.stop(t + attack + decay + 0.05);
  };
  const ping = (t, freq, peak, decay, { type = 'sine', to = rideBus, drop = 1 } = {}) => {
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, t);
    if (drop !== 1) osc.frequency.exponentialRampToValueAtTime(freq * drop, t + decay);
    const amp = ctx.createGain();
    amp.gain.setValueAtTime(0, t);
    amp.gain.linearRampToValueAtTime(peak, t + 0.002);
    amp.gain.exponentialRampToValueAtTime(0.0008, t + decay);
    osc.connect(amp).connect(to);
    osc.start(t);
    osc.stop(t + decay + 0.02);
  };

  let near = 1;                              // how close the listener is to the train

  /** The anti-rollback dog dropping over a tooth: a hard bright knock with a little ring. */
  function click(t) {
    const k = near;
    const v = 0.85 + rng.next() * 0.3;
    burst(t, { freq: 2400 * v, q: 4, peak: 0.55 * k, decay: 0.035 });
    burst(t + 0.017, { freq: 1300 * v, q: 6, peak: 0.34 * k, decay: 0.05 });
    ping(t, 190 * v, 0.28 * k, 0.07, { drop: 0.6 });
    ping(t + 0.004, 1480 * v, 0.07 * k, 0.12, { type: 'triangle' });
  }

  /** Four wheel bogies crossing a rail joint, one after another. */
  function joint(t, speed) {
    const k = near * saturate((speed - 5) / 22);
    if (k < 0.03) return;
    const gap = RIDE.carSpacing / Math.max(speed, 6);
    for (let car = 0; car < RIDE.cars; car++) {
      const when = t + car * gap;
      const fall = 1 - car * 0.17;
      burst(when, { buffer: 'brown', type: 'lowpass', freq: 380, peak: 0.55 * k * fall, decay: 0.07 });
      burst(when, { freq: 1700, q: 3, peak: 0.13 * k * fall, decay: 0.025 });
      burst(when + 0.045, { buffer: 'brown', type: 'lowpass', freq: 300, peak: 0.32 * k * fall, decay: 0.06 });
    }
  }

  /** One rider letting go: a sawtooth throat through three vowel formants. */
  function scream(t, { pitch = 700, length = 1.6, peak = 0.12, pan = 0, from = 'ah', to = 'eh' } = {}) {
    const osc = ctx.createOscillator();
    osc.type = 'sawtooth';
    const f = osc.frequency;
    f.setValueAtTime(pitch * 0.72, t);
    f.linearRampToValueAtTime(pitch * 1.12, t + length * 0.18);
    f.linearRampToValueAtTime(pitch * (0.98 + rng.next() * 0.14), t + length * 0.55);
    f.exponentialRampToValueAtTime(pitch * 0.74, t + length);
    const wobble = [];
    const lfoRate = 5.5 + rng.next() * 3.5, raspRate = rng.range(23, 41), raspDepth = pitch * rng.range(0.012, 0.032);
    if (has.paramInputs) {
      const lfo = ctx.createOscillator();
      lfo.frequency.value = lfoRate;
      const depth = ctx.createGain();
      depth.gain.setValueAtTime(0, t);
      depth.gain.linearRampToValueAtTime(pitch * 0.035, t + length * 0.4);
      lfo.connect(depth).connect(f);
      // a throat is never steady: a faster, rougher wobble on top
      const rasp = ctx.createOscillator();
      rasp.type = 'triangle';
      rasp.frequency.value = raspRate;
      const grit = ctx.createGain();
      grit.gain.value = raspDepth;
      rasp.connect(grit).connect(f);
      wobble.push(lfo, rasp);
    }

    const amp = ctx.createGain();
    amp.gain.setValueAtTime(0, t);
    amp.gain.linearRampToValueAtTime(peak, t + 0.09);
    amp.gain.setValueAtTime(peak, t + length * 0.6);
    amp.gain.linearRampToValueAtTime(0, t + length);
    amp.connect(panner(pan, voiceBus));

    const breath = ctx.createBufferSource();
    breath.buffer = buffers.pink;
    const breathGain = ctx.createGain();
    breathGain.gain.value = 0.7;
    breath.connect(breathGain);

    VOWELS[from].forEach((formant, i) => {
      const band = ctx.createBiquadFilter();
      band.type = 'bandpass';
      band.frequency.setValueAtTime(formant * (pitch > 500 ? 1.12 : 1), t);
      band.frequency.linearRampToValueAtTime(VOWELS[to][i] * (pitch > 500 ? 1.12 : 1), t + length);
      band.Q.value = 7 + i * 2;
      const weight = ctx.createGain();
      weight.gain.value = [3.2, 2.2, 1.1][i];
      osc.connect(band);
      breathGain.connect(band);
      band.connect(weight).connect(amp);
    });
    osc.start(t);
    for (const node of wobble) node.start(t);
    breath.start(t, rng.next() * 2);
    for (const node of [osc, ...wobble, breath]) node.stop(t + length + 0.05);
  }

  function chorus(t, count, { spread = 0.5, length = 1.7, peak = 0.1, from = 'ah', to = 'eh', level = 1 } = {}) {
    for (let i = 0; i < count; i++) {
      const high = rng.chance(0.62);
      scream(t + rng.next() * spread, {
        pitch: high ? rng.range(640, 1020) : rng.range(300, 470),
        length: length * rng.range(0.65, 1.25),
        peak: peak * rng.range(0.6, 1.2) * level,
        pan: rng.range(-0.75, 0.75),
        from: rng.chance(0.7) ? from : rng.pick(['ah', 'ee', 'oh']),
        to,
      });
    }
  }

  /** Snatches of talk and laughter drifting up from the midway. */
  function chatter(t, level) {
    const pitch = rng.range(150, 380);
    const laugh = rng.chance(0.25);
    const syllables = laugh ? rng.int(3, 5) : rng.int(2, 4);
    const pan = rng.range(-0.9, 0.9);
    for (let i = 0; i < syllables; i++) {
      const vowel = laugh ? 'ah' : rng.pick(['ah', 'eh', 'oh', 'ee', 'oo']);
      scream(t + i * (laugh ? 0.15 : 0.19), {
        pitch: pitch * (laugh ? 1.5 - i * 0.07 : rng.range(0.85, 1.2)), length: laugh ? 0.12 : 0.16,
        peak: 0.014 * level, pan, from: vowel, to: vowel,
      });
    }
  }

  function chirp(t, level) {
    const base = rng.range(2600, 4300), pan = rng.range(-0.9, 0.9);
    for (let i = 0; i < rng.int(2, 4); i++) {
      ping(t + i * 0.12, base * rng.range(0.9, 1.15), 0.025 * level, 0.09, { to: panner(pan, parkBus), drop: rng.range(0.7, 1.4) });
    }
  }

  function bell(t) {
    for (const when of [t, t + 0.28]) {
      ping(when, 1318, 0.2 * near, 0.9);
      ping(when, 1318 * 2.76, 0.07 * near, 0.4);
    }
  }
  const hiss = (t, peak, length) => burst(t, { type: 'highpass', freq: 2500, q: 0.5, peak: peak * near, attack: 0.03, decay: length });

  let lastChatter = 0, lastChirp = 0, pass = -9;

  return {
    ctx,
    master,
    features: has,
    setVolume(v, t = ctx.currentTime) { master.gain.setTargetAtTime(v * 0.9, t, 0.05); },

    /** Continuous layers follow the ride. `s` is a snapshot; `t` is when it applies. */
    update(t, s) {
      const set = (param, value, tau = 0.08) => param.setTargetAtTime(value, t, tau);
      near = s.pov ? 1 : clamp(11 / (s.distance + 3), 0, 1.25);
      const speed = s.speed / 34;
      const moving = saturate(s.speed / 4);

      // wind rushes past the ears only in the seat; outside cameras hear the train go by
      const gust = 1 + Math.sin(t * 2.3) * 0.09 + Math.sin(t * 5.7 + 1) * 0.06;
      const blow = (s.pov ? speed ** 2.1 : speed ** 2 * near * 0.55) * gust;
      const breeze = s.pov ? 0.018 + saturate(s.height / 70) * 0.06 : 0.012;
      wind.forEach((w, i) => {
        set(w.level.gain, breeze + blow * 1.15);
        set(w.band.frequency, 260 + speed * 900 + (i ? 80 : 0));
        set(w.hiss.gain, blow * blow * 0.11);
      });
      set(rumbleGain.gain, moving * (0.12 + speed * 0.75) * near);
      set(rumbleLow.frequency, 80 + speed * 260 + s.tunnel * 120);
      set(roarGain.gain, speed ** 1.5 * 0.55 * near * (1 + s.tunnel * 0.7));
      set(roarBand.frequency, 260 + speed * 560);
      set(singGain.gain, smoothstep(0.35, 1, speed) * 0.5 * near);
      set(singBand.frequency, 760 + speed * 900);
      const lifting = s.lifting ? 1 : 0;
      set(chainGain.gain, lifting * 0.16 * near, 0.15);
      set(motorGain.gain, lifting * 0.12 * near, 0.3);
      set(chainLfo.frequency, 8 + s.speed * 2);
      set(brakeGain.gain, s.braking * 0.16 * near);
      set(send.gain, s.tunnel * 1.1, 0.1);

      const up = saturate((s.height - 3) / 60);
      const crowd = (1 - up * 0.8) * (1 - speed * 0.75) * (1 - s.tunnel);
      set(crowdGain.gain, 0.025 + crowd * 0.11, 0.3);
      set(musicBus.gain, (0.035 + (1 - up) * (1 - speed * 0.8) * 0.15 * s.musicNear) * (1 - s.tunnel * 0.85), 0.35);
      music.schedule(t, t + 1.4);

      if (t - lastChatter > 0.5) {
        lastChatter = t + rng.next() * 0.5;
        if (crowd > 0.12) chatter(t + rng.next() * 0.3, crowd);
      }
      if (t - lastChirp > 2.5) {
        lastChirp = t + rng.next() * 3;
        if (speed < 0.3 && s.tunnel < 0.2) chirp(t + rng.next(), 1 - speed * 2);
      }
      // an outside camera gets a rush of air as the train screams past
      if (!s.pov && s.distance < 16 && s.speed > 14 && t - pass > 2.5) {
        pass = t;
        burst(t, { buffer: 'pink', freq: 1400, sweep: 280, q: 0.8, peak: 0.55 * near, attack: 0.18, decay: 0.8 });
        chorus(t + 0.05, 3, { length: 1.0, peak: 0.06, level: near });
      }
    },

    event(type, data, t) {
      if (type === 'click') click(t);
      else if (type === 'joint') joint(t, data.speed);
      else if (type === 'dispatch') {
        bell(t);
        hiss(t + 0.55, 0.22, 0.7);
      } else if (type === 'pause') {
        // the held breath: someone cannot bear it
        scream(t + 0.9, { pitch: 540, length: 0.55, peak: 0.035 * near, pan: 0.4, from: 'oh', to: 'oo' });
        chatter(t + 0.35, 1.2 * near);
      } else if (type === 'release') {
        hiss(t, 0.12, 0.25);
        const k = lerp(0.45, 1, near);
        chorus(t + 0.4, 8, { spread: 0.6, length: 2.2, peak: 0.12, level: k });
        chorus(t + 1.5, 6, { spread: 1.0, length: 1.7, peak: 0.09, from: 'oh', to: 'ah', level: k });
      } else if (type === 'arrive') {
        hiss(t, 0.3, 1.0);
        burst(t, { buffer: 'brown', type: 'lowpass', freq: 260, peak: 0.5 * near, decay: 0.2 });
        chorus(t + 0.6, 6, { spread: 0.9, length: 0.8, peak: 0.05, from: 'ee', to: 'oo', level: near });
      } else if (type === 'section') {
        const k = lerp(0.35, 1, near);
        if (data.to === 'loop') chorus(t + 0.5, 7, { length: 1.8, peak: 0.08, from: 'oh', to: 'oo', level: k });
        else if (data.to === 'corkscrew') chorus(t + 0.1, 6, { length: 1.4, peak: 0.08, from: 'ee', to: 'ah', level: k });
        else if (data.to === 'hills') {
          chorus(t + 0.5, 4, { length: 0.8, peak: 0.07, from: 'oo', to: 'ee', level: k });
          chorus(t + 2.9, 4, { length: 0.8, peak: 0.07, from: 'oo', to: 'ee', level: k });
        } else if (data.to === 'skim') chorus(t + 0.2, 5, { length: 1.1, peak: 0.07, level: k });
        else if (data.to === 'tunnel') {
          burst(t, { buffer: 'pink', freq: 900, sweep: 220, q: 0.7, peak: 0.6 * near, attack: 0.06, decay: 0.5 });
          chorus(t + 0.9, 4, { length: 1.3, peak: 0.075, from: 'oo', to: 'oo', level: k });
        } else if (data.to === 'return') {
          burst(t, { buffer: 'white', type: 'highpass', freq: 900, sweep: 3200, q: 0.5, peak: 0.18 * near, attack: 0.1, decay: 0.7 });
          chorus(t + 0.15, 7, { spread: 0.4, length: 1.2, peak: 0.08, from: 'eh', to: 'ah', level: k });
        } else if (data.to === 'brake') hiss(t, 0.35, 1.3);
      }
    },
  };
}
