// The front-left seat as a head-mounted action camera: it rides the track's own roll, leans with the g-forces,
// shakes with speed, and lets you look around.
import * as THREE from 'three/webgpu';
import { damp, clamp, valueNoise2, deg } from '../core/math.js';

// eye position in the front car's own coordinates (x right, y above the rail, z back)
export const SEAT = { x: -0.37, y: 1.355, z: -0.2 };

export function createPOV({ ride, train }) {
  const eye = new THREE.Vector3(), scale = new THREE.Vector3(), position = new THREE.Vector3();
  const car = new THREE.Quaternion(), lookQ = new THREE.Quaternion();
  const e = new THREE.Euler(0, 0, 0, 'YXZ');
  const look = { yaw: 0, pitch: 0, targetYaw: 0, targetPitch: 0, idle: 0 };
  const head = { dip: 0, sway: 0, push: 0 };

  return {
    look,
    reset() { head.dip = head.sway = head.push = 0; },
    addLook(dx, dy) {
      look.targetYaw = clamp(look.targetYaw - dx, -deg(165), deg(165));
      look.targetPitch = clamp(look.targetPitch - dy, -deg(65), deg(80));
      look.idle = 0;
    },
    recentre() { look.targetYaw = 0; look.targetPitch = 0; },
    /** Writes position and orientation into `camera`; returns the field of view it wants (landscape, degrees). */
    update(camera, dt, time, { shake = 1 } = {}) {
      const s = ride.state;
      const matrix = train.cars[0].matrix;
      matrix.decompose(position, car, scale);

      // the head gives a little under force
      head.dip = damp(head.dip, clamp((s.gNormal - 1) * -0.018, -0.055, 0.035), 7, dt);
      head.sway = damp(head.sway, clamp(-s.gLateral * 0.025, -0.045, 0.045), 6, dt);
      head.push = damp(head.push, clamp(s.gLong * 0.045, -0.04, 0.04), 5, dt);

      // vibration: wheels on steel, stronger with speed; the chain gives a regular nudge on the lift
      const k = clamp(s.v / 32, 0, 1.1);
      const rough = shake * (0.12 + k * k) * (s.v > 0.3 ? 1 : 0);
      const nx = valueNoise2(time * 23, 1.3) - 0.5, ny = valueNoise2(time * 27, 7.7) - 0.5, nz = valueNoise2(time * 9, 3.1) - 0.5;
      const chain = s.section === 'lift' || s.section === 'top' ? Math.max(0, Math.sin((s.s / 0.92) * Math.PI * 2)) ** 8 * 0.003 : 0;

      eye.set(
        SEAT.x + head.sway + nx * 0.008 * rough,
        SEAT.y + head.dip + ny * 0.01 * rough - chain * shake,
        SEAT.z + head.push,
      ).applyMatrix4(matrix);

      look.idle += dt;
      // drift back to centre a while after the last input once the ride gets wild
      if (look.idle > 3.5 && s.v > 16) {
        look.targetYaw = damp(look.targetYaw, 0, 1.2, dt);
        look.targetPitch = damp(look.targetPitch, 0, 1.2, dt);
      }
      look.yaw = damp(look.yaw, look.targetYaw, 14, dt);
      look.pitch = damp(look.pitch, look.targetPitch, 14, dt);

      // resting gaze: slightly down so hands and lap bar sit in frame; over the edge, peer down the drop
      const peer = s.section === 'drop' && s.v < 9 && look.idle > 1 ? 1 : 0;
      head.peer = damp(head.peer ?? 0, peer, 1.4, dt);
      const restPitch = deg(-11 - head.peer * 7);
      e.set(look.pitch + restPitch + nz * 0.005 * rough + ny * 0.004 * rough, look.yaw + nx * 0.004 * rough, nx * 0.005 * rough);
      lookQ.setFromEuler(e);

      camera.position.copy(eye);
      camera.quaternion.copy(car).multiply(lookQ);
      return 76 + k * k * 9;
    },
  };
}
