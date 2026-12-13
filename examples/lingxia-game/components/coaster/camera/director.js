// The cinematic mode: a film crew placed round the ride. Each shot is a camera rig; the schedule cuts between them
// according to where the train is, so every cut has something about to happen in it.
import * as THREE from 'three/webgpu';
import { damp, clamp, smoothstep, lerp } from '../core/math.js';

const V = (x, y, z) => new THREE.Vector3(x, y, z);

export function createDirector({ ride, train, camera, pov }) {
  const track = ride.track;
  const sec = track.sections;
  const frame = { pos: V(), tan: V(), up: V(), right: V() };
  const eye = V(), aim = V(), want = V(), look = V(), tmp = V(), tmp2 = V();
  const UP = V(0, 1, 0);
  let shot = null, age = 0, fov = 55, forced = null, bolted = false;

  const trainAt = (offset, lift, out) => {
    track.frame(ride.state.s + offset, frame);
    return out.copy(frame.pos).addScaledVector(frame.up, lift);
  };
  /** Point given in the lead car's own space. */
  const onCar = (x, y, z, out) => out.set(x, y, z).applyMatrix4(train.cars[0].matrix);

  /** A tripod that pans to follow the train and zooms to keep it a good size. */
  const tripod = (pos, { back = -3, lift = 1, zoom = null, rate = 9, bias = null, mix = 0, height = null } = {}) => ({
    update(dt, cut) {
      eye.set(...pos);
      trainAt(back, lift, want);
      if (bias) want.lerp(tmp.set(...bias), mix);
      if (cut) aim.copy(want);
      else aim.set(damp(aim.x, want.x, rate, dt), damp(aim.y, want.y, rate, dt), damp(aim.z, want.z, rate, dt));
      let f = 55;
      if (zoom) {
        const [near, far, wide, tight] = zoom;
        f = lerp(wide, tight, smoothstep(near, far, eye.distanceTo(want)));
      }
      fov = cut ? f : damp(fov, f, 3, dt);
      if (height) fov = height;
      look.copy(aim);
    },
  });

  /** Standing among the crowd: pans with the train but never tilts so far that the upturned faces leave the frame. */
  const fromCrowd = (pos, { fov: wide = 74, keep = 4, rate = 6 } = {}) => ({
    update(dt, cut) {
      eye.set(...pos);
      trainAt(-3, 0.8, want);
      if (cut) aim.copy(want);
      else aim.set(damp(aim.x, want.x, rate, dt), damp(aim.y, want.y, rate, dt), damp(aim.z, want.z, rate, dt));
      const flat = Math.hypot(aim.x - eye.x, aim.z - eye.z);
      const pitch = Math.min(Math.atan2(aim.y - eye.y, flat), THREE.MathUtils.degToRad(wide / 2 - keep));
      look.set(aim.x, eye.y + Math.tan(pitch) * flat, aim.z);
      fov = wide;
    },
  });

  const SHOTS = {
    // the platform from above the queue, drifting
    station: {
      update(dt, cut) {
        const k = clamp(age / 14, 0, 1);
        eye.set(lerp(39, 6, k), lerp(8.6, 6.4, k), lerp(154, 149, k));
        trainAt(-4, 1.2, want).lerp(tmp.set(18, 5.5, 135), 0.45);
        if (cut) aim.copy(want); else aim.lerp(want, 1 - Math.exp(-4 * dt));
        look.copy(aim);
        fov = 54;
      },
    },
    // beside the feed curve: it rolls out of the station, swings past and heads for the chain
    depart: tripod([-24.5, 5.8, 99], { back: -3, lift: 1.0, zoom: [10, 42, 62, 24], rate: 8 }),
    // from the crowd at the foot of the lift, craning up
    liftclimb: fromCrowd([-37.5, 1.4, 58.5], { fov: 70, keep: 3, rate: 3 }),
    // a camera bolted ahead of the front car, looking back at the faces with the park falling away behind
    riders: {
      update() {
        onCar(0.15, 2.15, -3.05, eye);
        onCar(0, 1.12, 0.9, look);
        bolted = true;
        fov = 56;
      },
    },
    // the drone at the summit: the held breath, then over she goes
    crest: {
      update(dt, cut) {
        const k = clamp(age / 8, 0, 1);
        eye.set(lerp(-37, -33, k), lerp(70.5, 67, k), lerp(-33, -37, k));
        trainAt(-3, 0.8, want);
        want.y = Math.max(want.y, 38);
        if (cut) aim.copy(want); else aim.lerp(want, 1 - Math.exp(-5 * dt));
        look.copy(aim);
        fov = 40;
      },
    },
    // faces up in the crowd as it comes straight down at them
    dropcrowd: fromCrowd([-26.5, 1.45, -63], { fov: 72, keep: 3, rate: 10 }),
    // beside the loop on a long lens that stays with the train as it climbs and hangs overhead
    loop: tripod([11, 2.6, -75], { back: -5, lift: 0.6, bias: [-12, 17, -74.5], mix: 0.2, height: 50, rate: 7 }),
    // down in the grass beside the fastest straight: it comes at you out of the loop and screams past
    blast: {
      update(dt, cut) {
        eye.set(-13.9, 1.15, -97.5);
        trainAt(-2, 1.0, want);
        // watch it arrive from a steady frame, then whip round after it once it has gone by
        const gone = smoothstep(-90, -104, want.z);
        want.lerp(tmp.set(-10.4, 3.9, -84), 0.52 * (1 - gone));
        if (cut) aim.copy(want); else aim.lerp(want, 1 - Math.exp(-(8 + gone * 6) * dt));
        look.copy(aim);
        fov = 68;
      },
    },
    // alongside and a little ahead of the train, looking back along it: faces, hands up, the park behind
    chase: {
      update() {
        track.frame(ride.state.s + 3, frame);
        tmp.crossVectors(frame.tan, UP).normalize();
        eye.copy(frame.pos).addScaledVector(tmp, 6.5).addScaledVector(UP, 2.7);
        trainAt(-4, 0.8, look);
        fov = 52;
      },
    },
    corkside: tripod([91, 22.8, -148.6], { back: -4, lift: 0.4, bias: [70, 19, -157], mix: 0.35, height: 56, rate: 9 }),
    // low beside the airtime hills: it comes from far off and screams past
    hills: tripod([141.2, 4.4, -40], { back: -2, lift: 0.8, zoom: [8, 55, 68, 34], rate: 12 }),
    // a drone wheeling round the train
    orbit: {
      update(dt, cut) {
        trainAt(-4, 1, want);
        if (cut) aim.copy(want); else aim.lerp(want, 1 - Math.exp(-9 * dt));
        const a = -0.9 + age * 0.34;
        eye.set(aim.x + Math.cos(a) * 17, aim.y + 6.5, aim.z + Math.sin(a) * 17);
        eye.y = Math.max(eye.y, 4);
        look.copy(aim);
        fov = 55;
      },
    },
    // down at the water as it dives past the islet
    skim: tripod([48.6, 2.3, -53], { back: -2, lift: 0.8, zoom: [8, 60, 66, 36], rate: 11 }),
    // waiting at the tunnel mouth
    burst: tripod([22.4, 3.3, 55.5], { back: -1, lift: 0.9, bias: [26.5, 4.6, 39], mix: 0.5, height: 56, rate: 10 }),
    // alongside the front car
    side: {
      update() {
        onCar(2.5, 1.75, -2.3, eye);
        onCar(-0.25, 1.15, 0.2, look);
        bolted = true;
        fov = 62;
      },
    },
    // the whole park, rising, as the train rolls home
    arrive: {
      update(dt, cut) {
        const k = smoothstep(0, 1, clamp(age / 16, 0, 1));
        eye.set(lerp(80, 112, k), lerp(20, 62, k), lerp(168, 200, k));
        want.set(lerp(24, -6, k), lerp(6, 8, k), lerp(112, 10, k));
        if (cut) aim.copy(want); else aim.lerp(want, 1 - Math.exp(-3 * dt));
        look.copy(aim);
        fov = 54;
      },
    },
    // the film's last frame: pulling up and away from the lake until the whole park is in it
    finale: {
      update(dt, cut) {
        const k = smoothstep(0, 1, clamp(age / 10, 0, 1)) * 0.85 + clamp(age / 10, 0, 1) * 0.15;
        eye.set(lerp(112, 168, k), lerp(15, 66, k), lerp(48, 96, k));
        look.set(lerp(28, -20, k), lerp(11, 6, k), lerp(-42, -38, k));
        fov = 55;
      },
    },
    pov: { seat: true, update() {} },
  };

  // where each shot is used: [from s, shot]
  const SCHEDULE = [
    [0, 'station'],
    [sec.feed[0] + 14, 'depart'],
    [sec.lift[0] + 6, 'liftclimb'],
    [sec.lift[0] + 52, 'riders'],
    [sec.lift[1] - 36, 'pov'],
    [ride.pauseAt - 7, 'crest'],
    [sec.drop[0] + 24, 'dropcrowd'],
    [sec.loop[0] + 2, 'loop'],
    [sec.loop[1] - 58, 'blast'],
    [sec.loop[1] + 8, 'pov'],
    [sec.turn1[0] + 46, 'chase'],
    [sec.corkscrew[0] + 8, 'corkside'],
    [sec.turn2[0] + 6, 'pov'],
    [sec.hills[0] + 6, 'hills'],
    [sec.hills[0] + 78, 'orbit'],
    [sec.dive[0] + 36, 'pov'],
    [sec.skim[0] - 20, 'skim'],
    [sec.skim[0] + 52, 'side'],
    [sec.tunnel[0] + 2, 'pov'],
    [sec.tunnel[0] + 44, 'burst'],
    [sec.return[0] + 34, 'chase'],
    [sec.brake[0] + 4, 'arrive'],
  ];

  const scheduled = (s) => {
    if (s >= SCHEDULE[SCHEDULE.length - 1][0]) return 'arrive';
    let id = 'station';
    for (const [from, name] of SCHEDULE) if (s >= from) id = name;
    return id;
  };

  return {
    SHOTS: Object.keys(SHOTS),
    get id() { return shot; },
    get isSeat() { return !!SHOTS[shot]?.seat; },
    reset() { shot = null; forced = null; },
    force(id) { forced = id; shot = null; },
    /** Places the camera. Returns the field of view to use. */
    update(dt, time) {
      const id = forced ?? scheduled(ride.state.s);
      const cut = id !== shot;
      if (cut) {
        shot = id;
        age = 0;
        train.setPOV(!!SHOTS[id].seat);
        if (SHOTS[id].seat) pov.reset();
      } else age += dt;
      if (SHOTS[id].seat) return pov.update(camera, dt, time);
      bolted = false;
      SHOTS[id].update(dt, cut);
      if (bolted) camera.up.setFromMatrixColumn(train.cars[0].matrix, 1).normalize();
      else camera.up.set(0, 1, 0);
      camera.position.copy(eye);
      // a hand on the camera: barely perceptible drift
      tmp2.set(
        Math.sin(time * 1.7) * 0.6 + Math.sin(time * 3.9 + 1) * 0.25,
        Math.sin(time * 2.3 + 2) * 0.5 + Math.sin(time * 5.1) * 0.18,
        Math.sin(time * 1.1 + 4) * 0.4,
      ).multiplyScalar(bolted ? 0.004 : 0.0016 * eye.distanceTo(look));
      camera.lookAt(tmp.copy(look).add(tmp2));
      camera.up.set(0, 1, 0);
      return fov;
    },
  };
}
