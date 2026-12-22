// Named views: the title shot, seats at the key moments and a few outside cameras. Used by the menu, the checks
// and the screenshots.
import * as THREE from 'three/webgpu';

export function createViews({ ride, pov, camera, train, director }) {
  const track = ride.track;
  const sec = track.sections;
  let current = { type: 'free' };
  let t = 0;

  const seat = (s, opts = {}) => ({ type: 'seat', s, ...opts });
  const free = (pos, target, opts = {}) => ({ type: 'free', pos: new THREE.Vector3(...pos), target: new THREE.Vector3(...target), fov: 55, ...opts });

  const list = {
    title: free([-92, 34, 38], [-6, 22, -66], { fov: 50, drift: [3.2, 0.6, -1.4], tall: [-18, 27, -38] }),
    station: seat(1),
    lift: seat(sec.lift[0] + 62),
    top: seat(ride.pauseAt - 0.05, { hold: true }),
    drop: seat(sec.drop[0] + 26),
    bottom: seat(sec.drop[0] + 66),
    loop: seat(sec.loop[0] + 24),
    corkscrew: seat(sec.corkscrew[0] + 14),
    hills: seat(sec.hills[0] + 22),
    dive: seat(sec.dive[0] + 62),
    skim: seat(sec.skim[0] + 26),
    tunnel: seat(sec.tunnel[0] + 30),
    burst: seat(sec.tunnel[1] - 3),
    brake: seat(sec.brake[0] + 8),
    friend: free([-12.2, 5.6, 103], [-15.2, 4.9, 107.5], { fov: 50, trainAt: 49 }),
    wide: free([120, 92, 150], [-10, 6, -50], { fov: 52 }),
    overhead: free([20, 330, 40], [20, 0, -40], { fov: 55 }),
    ground: free([-33, 1.7, -62], [-15, 26, -30], { fov: 68 }),
    lake: free([100.5, 3.6, -7], [48, 6, -48], { fov: 55 }),
    funfair: free([-18, 15, -18], [-68, 7, -92], { fov: 62 }),
    midway: free([-41, 2.3, -2], [-56, 2.6, -40], { fov: 64 }),
    wheel: free([-22, 6, -108], [-72, 20, -188], { fov: 62 }),
    promenade: free([-46, 2.2, 66], [-43, 9, -10], { fov: 62 }),
    gate: free([-40, 8, 214], [-66, 9, 160], { fov: 58 }),
    platform: free([42, 7.5, 158], [16, 5.5, 136], { fov: 55, trainAt: 0 }),
    mine: free([6.5, 7.5, -50], [17, 6, -22], { fov: 58 }),
    mineexit: free([38, 5.5, 60], [24, 5, 34], { fov: 60 }),
  };

  const target = new THREE.Vector3();

  return {
    list,
    get current() { return current; },
    get pov() { return current.type === 'seat' || (current.type === 'director' && director.isSeat); },
    set(name, settle = 0) {
      // live modes keep the ride where it is: 'ride' is the front seat, 'cinema' hands the camera to the director
      if (name === 'ride' || name === 'cinema') {
        current = { type: name === 'ride' ? 'seat' : 'director', live: name };
        director.reset();
        train.setPOV(name === 'ride');
        pov.reset();
        return;
      }
      // "shot:crest@184" frames one of the director's cameras with the train at that point; "seat@184" is the front
      // seat there; "...@pause:1.5" holds at the top for that long first
      const cue = /^(shot:(\w+)|seat)@(pause:)?([\d.]+)$/.exec(name);
      if (cue) {
        const [, , id, pause, value] = cue;
        current = { type: id ? 'director' : 'seat' };
        director.reset();
        if (id) director.force(id);
        else {
          train.setPOV(true);
          pov.reset();
          pov.look.yaw = pov.look.targetYaw = 0;
          pov.look.pitch = pov.look.targetPitch = 0;
        }
        if (pause) ride.holdAtTop(+value);
        else {
          const speed = track.speed[Math.floor(track.wrap(+value) / track.step) % track.n];
          ride.seek(+value - speed * settle, speed);
        }
        return;
      }
      director.reset();
      let v = list[name];
      // "s:123" jumps to any point of the track
      if (!v && /^s:/.test(name)) v = seat(+name.slice(2));
      if (!v) v = list.title;
      current = v;
      t = 0;
      train.setPOV(v.type === 'seat');
      pov.reset();
      pov.look.yaw = pov.look.targetYaw = 0;
      pov.look.pitch = pov.look.targetPitch = 0;
      if (v.type === 'seat') {
        if (v.hold) ride.holdAtTop(1e9);
        else {
          const speed = track.speed[Math.floor(track.wrap(v.s) / track.step) % track.n];
          // arrive at the mark after the settling frames, so motion blur and forces are real
          ride.seek(v.s - speed * settle, speed);
        }
      } else {
        ride.seek(v.trainAt ?? sec.lift[0] + 40);
      }
    },
    update(dt, time, setFov) {
      t += dt;
      if (current.type === 'seat') {
        ride.update(dt);
        train.update(dt, time);
        setFov(pov.update(camera, dt, time));
      } else if (current.type === 'director') {
        ride.update(dt);
        train.update(dt, time);
        setFov(director.update(dt, time));
      } else {
        if (current.live !== false) ride.update(dt);
        train.update(dt, time);
        camera.position.copy(current.pos);
        if (current.drift) camera.position.addScaledVector(target.set(...current.drift), Math.sin(t * 0.12) * 2.2);
        // on a tall screen swing toward the lift so the coaster stays in the picture
        camera.lookAt(current.tall && camera.aspect < 1 ? target.set(...current.tall) : current.target);
        setFov(current.fov);
      }
    },
    beforeRender(post) {
      post.uniforms.lens.value = this.pov ? 0.085 : 0.0;
    },
  };
}
