// What the ears need to know each frame, taken from the ride and the camera.
import * as THREE from 'three/webgpu';
import { saturate } from '../core/math.js';
import { RIDES } from '../park/map.js';

const frame = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };

export function snapshot({ ride, camera, tunnel, pov }) {
  const s = ride.state;
  ride.track.frame(s.s - 3, frame);
  const distance = pov ? 0 : camera.position.distanceTo(frame.pos);
  const eye = camera.position;
  const toRide = Math.min(
    Math.hypot(eye.x - RIDES.carousel.x, eye.z - RIDES.carousel.z),
    Math.hypot(eye.x - 18, eye.z - 140),
    Math.hypot(eye.x - RIDES.ferris.x, eye.z - RIDES.ferris.z),
  );
  const section = s.section;
  return {
    pov,
    speed: s.v,
    distance,
    height: eye.y,
    tunnel: tunnel.depth(camera.position),
    lifting: section === 'lift' || section === 'top',
    braking: section === 'brake' && s.v > 6 ? saturate((s.v - 6) / 8) : 0,
    musicNear: saturate(1.25 - toRide / 120),
  };
}
