// One sun with cascaded shadow maps, plus a sky/ground fill. The sun direction is the sky's.
import * as THREE from 'three/webgpu';
import { CSMShadowNode } from 'three/addons/csm/CSMShadowNode.js';
import { QUALITY } from '../core/gpu.js';

export function createLighting({ scene, camera, renderer }) {
  const splits = QUALITY.splits;
  const sun = new THREE.DirectionalLight(0xffffff, 3.7);
  sun.castShadow = true;
  sun.shadow.mapSize.set(QUALITY.shadowSize, QUALITY.shadowSize);
  sun.shadow.camera.near = 1;
  sun.shadow.camera.far = 2000;
  sun.shadow.bias = -0.00006;
  sun.shadow.normalBias = 0.03;
  sun.shadow.radius = 1.6;
  scene.add(sun, sun.target);

  const csm = new CSMShadowNode(sun, {
    cascades: splits.length,
    maxFar: splits[splits.length - 1],
    mode: 'custom',
    lightMargin: 420,
    customSplitsCallback: (count, near, far, target) => {
      for (const split of splits) target.push(Math.min(1, split / far));
    },
  });
  csm.fade = true;
  csm._init({ camera, renderer });
  sun.shadow.shadowNode = csm;
  // far cascades have bigger texels: scale the offset with them
  csm.lights.forEach((light, i) => {
    light.shadow.normalBias = [0.007, 0.05, 0.18, 0.55][i] ?? 0.6;
    light.shadow.autoUpdate = false;
    light.shadow.camera.layers.enable(1);
    if (i < 2) light.shadow.camera.layers.enable(2);      // small things only shadow up close
  });

  const hemi = new THREE.HemisphereLight(0xaed3ff, 0xb2a06a, 0.75);
  scene.add(hemi);

  let frame = 0;
  return {
    sun,
    hemi,
    csm,
    apply(p) {
      sun.position.copy(p.sunDir).multiplyScalar(600);
      sun.target.position.set(0, 0, 0);
      sun.color.copy(p.sunColor);
      sun.intensity = p.sunIntensity;
      hemi.color.copy(p.hemiSky);
      hemi.groundColor.copy(p.hemiGround);
      hemi.intensity = p.hemiIntensity;
      scene.environmentIntensity = p.envIntensity;
    },
    /** Once per frame, so extra renders (the lake mirror) don't redraw the cascades. */
    beforeRender() {
      frame++;
      // near cascades every frame; the last every 4th frame on odd frames, any between on even ones, so the
      // amortised cascades never redraw together
      const last = csm.lights.length - 1;
      csm.lights.forEach((light, i) => {
        light.shadow.needsUpdate = i < 2 || frame < 4 || (i === last ? frame % 4 === 1 : frame % 2 === 0);
      });
    },
    /** After the camera's fov, aspect or near/far change. */
    cameraChanged() {
      csm.updateFrustums();
    },
  };
}
