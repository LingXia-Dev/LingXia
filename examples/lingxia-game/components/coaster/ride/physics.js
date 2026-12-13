// The ride in time: station dwell, drive tyres, chain lift, the pause at the top, gravity, brakes. It reports
// events (clicks, rail joints, screams, section changes) that the sound and the cameras listen to.
import { RIDE } from '../track/layout.js';
import { damp, clamp } from '../core/math.js';

const G = 9.81;
const DWELL = 6.0;           // seconds in the station
const TOP_PAUSE = 2.1;       // the held breath at the top
const CLICK = 0.92;          // anti-rollback ratchet pitch, metres: a slow, clear click-click-click
const JOINT = 6.2;           // rail joint spacing, metres

export function createRide(track) {
  const listeners = [];
  const emit = (type, data = {}) => { for (const fn of listeners) fn(type, data); };
  const sec = track.sections;
  const pauseAt = sec.drop[0] + 1.4;
  const frame = { pos: {}, tan: {}, up: {}, right: {} };
  const ahead = { pos: {}, tan: {}, up: {}, right: {} };

  const state = {
    s: 0,                  // front car position along the track
    v: 0,
    time: 0,
    dwell: 1.4,
    pause: 0,
    paused: false,
    phase: 'dwell',        // dwell | run | pause
    section: 'station',
    gNormal: 1, gLateral: 0, gLong: 0,
    laps: 0,
    airtime: 0,            // 0..1, riders' arms go up
  };
  let lastClick = 0, lastJoint = 0;

  function sectionAt(s) { return track.tagAt(s); }

  function trainSlope(s) {
    let slope = 0;
    for (let c = 0; c < RIDE.cars; c++) {
      track.frame(s - c * RIDE.carSpacing, frame);
      slope += frame.tan.y;
    }
    return slope / RIDE.cars;
  }

  function step(dt) {
    const name = sectionAt(state.s);
    if (name !== state.section) {
      emit('section', { from: state.section, to: name });
      state.section = name;
    }
    const v0 = state.v;
    if (state.phase === 'dwell') {
      state.v = 0;
      state.dwell -= dt;
      if (state.dwell <= 0) {
        state.phase = 'run';
        emit('dispatch');
      }
      return;
    }
    if (state.phase === 'pause') {
      state.pause -= dt;
      state.v = damp(state.v, 0.12, 3, dt);
      state.s += state.v * dt;
      if (state.pause <= 0) {
        state.phase = 'run';
        emit('release');
      }
      return;
    }

    if (name === 'station') {
      state.v = Math.min(RIDE.stationSpeed, state.v + 1.1 * dt);
    } else if (name === 'feed') {
      state.v = damp(state.v, RIDE.feedSpeed, 2, dt);
    } else if (name === 'lift' || name === 'top') {
      let target = RIDE.liftSpeed;
      if (name === 'top') target = 2.2;
      state.v = damp(state.v, target, 3, dt);
    } else if (name === 'drop' && !state.paused) {
      state.v = damp(state.v, 1.4, 3, dt);
      if (state.s >= pauseAt) {
        state.phase = 'pause';
        state.pause = TOP_PAUSE;
        state.paused = true;
        emit('pause');
      }
    } else if (name === 'brake' && state.s < sec.platform[0]) {
      state.v = state.v > RIDE.brakeSpeed ? Math.max(RIDE.brakeSpeed, state.v - 9.5 * dt) : damp(state.v, RIDE.brakeSpeed, 2, dt);
    } else if (name === 'platform' || (name === 'brake' && state.s >= sec.platform[0])) {
      // roll in and stop on the mark at the front of the platform (s = 0 / length)
      const left = track.length - state.s;
      const cap = Math.sqrt(Math.max(0, 2 * 0.9 * left)) + 0.15;
      state.v = Math.min(damp(state.v, RIDE.stationSpeed, 1.5, dt), cap);
    } else {
      const slope = trainSlope(state.s);
      const a = -G * slope - 0.011 * G - 0.00042 * state.v * state.v;
      state.v += a * dt;
      const floor = name === 'drop' ? 2.6 : RIDE.minSpeed;
      if (state.v < floor) state.v = damp(state.v, floor, 4, dt);
    }

    const prevS = state.s;
    state.s += state.v * dt;
    if (state.s >= track.length - 0.03) {
      state.s = 0;
      state.v = 0;
      state.phase = 'dwell';
      state.dwell = DWELL;
      state.paused = false;
      state.laps++;
      lastClick = 0;
      lastJoint = 0;
      emit('arrive');
      return;
    }

    // ratchet clicks while on the chain
    if (name === 'lift' || name === 'top' || (name === 'drop' && state.s < pauseAt)) {
      if (state.s - lastClick >= CLICK) {
        lastClick = state.s - lastClick > CLICK * 3 ? state.s : lastClick + CLICK;
        emit('click', { speed: state.v });
      }
    }
    // wheels over rail joints: one clack per car
    if (state.v > 5 && Math.floor(prevS / JOINT) !== Math.floor(state.s / JOINT) && state.s - lastJoint > 2) {
      lastJoint = state.s;
      emit('joint', { speed: state.v });
    }
    state.gLong = (state.v - v0) / dt / G;
  }

  function measure() {
    // felt force at the front car, in the rider's frame
    track.frame(state.s, frame);
    track.frame(state.s + 2.0, ahead);
    const k = {
      x: (ahead.tan.x - frame.tan.x) / 2, y: (ahead.tan.y - frame.tan.y) / 2, z: (ahead.tan.z - frame.tan.z) / 2,
    };
    const v2 = state.v * state.v;
    const fx = k.x * v2, fy = k.y * v2 + G, fz = k.z * v2;
    state.gNormal = (fx * frame.up.x + fy * frame.up.y + fz * frame.up.z) / G;
    state.gLateral = (fx * frame.right.x + fy * frame.right.y + fz * frame.right.z) / G;
  }

  return {
    state,
    track,
    pauseAt,
    on(fn) { listeners.push(fn); },
    update(dt) {
      let left = Math.min(dt, 0.1);
      while (left > 1e-6) {
        const h = Math.min(left, 1 / 240);
        step(h);
        left -= h;
        state.time += h;
      }
      measure();
      const name = state.section;
      const inDrop = name === 'drop' && state.paused && state.phase === 'run';
      const floaty = inDrop || name === 'hills' || (state.gNormal < 0.35 && state.v > 12) || (name === 'turn2' && state.v > 15);
      state.airtime = damp(state.airtime, floaty ? 1 : 0, floaty ? 5 : 1.6, dt);
    },
    /** Jump anywhere (cameras, checks, recording). The state is made consistent with riding there. */
    seek(s, v = null) {
      state.s = track.wrap(s);
      const i = Math.floor(state.s / track.step) % track.n;
      state.v = v ?? track.speed[i];
      state.section = sectionAt(state.s);
      state.phase = 'run';
      state.paused = state.s >= pauseAt;
      state.pause = 0;
      lastClick = state.s;
      lastJoint = state.s;
      state.airtime = ['hills'].includes(state.section) || (state.section === 'drop' && state.paused) ? 1 : 0;
      measure();
    },
    /** Back to the platform, doors closing in `wait` seconds. */
    reset(wait = 1.4) {
      Object.assign(state, { s: 0, v: 0, phase: 'dwell', dwell: wait, pause: 0, paused: false, section: 'station', airtime: 0 });
      lastClick = 0;
      lastJoint = 0;
      measure();
    },
    /** Hold at the top with the nose over the edge. */
    holdAtTop(seconds) {
      this.seek(pauseAt - 0.05, 0.2);
      state.paused = true;
      state.phase = 'pause';
      state.pause = seconds;
    },
    clampSpeed(v) { state.v = clamp(v, 0, 40); },
  };
}
