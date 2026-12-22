// One sun, plus a sky/ground fill. The sun direction is the sky's. Its shadow is two parts: the scenery's,
// baked over the whole park once per time of day, and cascades that follow the camera with what moves.
import * as THREE from 'three/webgpu';
import { CSMShadowNode } from 'three/addons/csm/CSMShadowNode.js';
import { MOVING, MOVING_SMALL, QUALITY } from '../core/gpu.js';
import { MAP } from '../park/map.js';

const PARK = new THREE.Box3(
  new THREE.Vector3(MAP.x0 - 40, -6, MAP.z0 - 40),
  new THREE.Vector3(MAP.x0 + MAP.size + 40, 90, MAP.z0 + MAP.size + 40),
);

/** The cascades' shadow times the baked one: their casters never overlap, so neither darkens twice. */
// three gives every shadow map a colour target nobody samples: make it one byte a texel, and the depth 16-bit,
// which over a shadow camera's range still resolves to millimetres.
function slim(target) {
  target.shadowMap.texture.format = THREE.RedFormat;
  target.shadowMap.texture.type = THREE.UnsignedByteType;
  target.depthTexture.type = THREE.UnsignedShortType;
  return target;
}

class SunShadowNode extends CSMShadowNode {
  constructor(light, data, baked) {
    super(light, data);
    this.baked = baked;
  }

  setup(builder) {
    return super.setup(builder).mul(this.baked);
  }

  _init(builder) {
    super._init(builder);
    for (const node of this._shadowNodes) {
      const setupRenderTarget = node.setupRenderTarget.bind(node);
      node.setupRenderTarget = (shadow, b) => slim(setupRenderTarget(shadow, b));
    }
  }
}

/** A shadow drawn only when asked, with `hooks.before`/`after` around the drawing. */
class BakedShadowNode extends THREE.ShadowNode {
  hooks = null;

  setupRenderTarget(shadow, builder) {
    return slim(super.setupRenderTarget(shadow, builder));
  }

  updateShadow(frame) {
    this.hooks?.before();
    super.updateShadow(frame);
    this.hooks?.after();
  }
}

/** A light outside the scene whose shadow map holds the scenery, fitted to the park as the sun sees it. */
function createBake() {
  const light = new THREE.DirectionalLight();
  light.castShadow = true;
  light.shadow.mapSize.set(QUALITY.bakeSize, QUALITY.bakeSize);
  light.shadow.autoUpdate = false;
  light.shadow.bias = -0.00006;
  light.shadow.normalBias = 0.2;
  light.shadow.radius = 1;
  const cam = light.shadow.camera;
  cam.layers.enable(1);
  cam.layers.enable(2);
  const centre = PARK.getCenter(new THREE.Vector3());
  const corner = new THREE.Vector3(), box = new THREE.Box3();
  return {
    light,
    node: new BakedShadowNode(light, light.shadow),
    /** Fits the map to the park for a sun along `sunDir` and asks for one redraw. */
    aim(sunDir) {
      light.position.copy(sunDir).multiplyScalar(600).add(centre);
      light.target.position.copy(centre);
      light.updateMatrixWorld();
      light.target.updateMatrixWorld();
      cam.position.copy(light.position);
      cam.lookAt(centre);
      cam.updateMatrixWorld();
      box.makeEmpty();
      for (let i = 0; i < 8; i++) {
        corner.set(i & 1 ? PARK.max.x : PARK.min.x, i & 2 ? PARK.max.y : PARK.min.y, i & 4 ? PARK.max.z : PARK.min.z);
        box.expandByPoint(corner.applyMatrix4(cam.matrixWorldInverse));
      }
      cam.left = box.min.x;
      cam.right = box.max.x;
      cam.bottom = box.min.y;
      cam.top = box.max.y;
      cam.near = Math.max(1, -box.max.z - 20);
      cam.far = -box.min.z + 20;
      cam.updateProjectionMatrix();
      light.shadow.needsUpdate = true;
    },
  };
}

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

  const bake = createBake();
  const csm = new SunShadowNode(sun, {
    cascades: splits.length,
    maxFar: splits[splits.length - 1],
    mode: 'custom',
    lightMargin: 420,
    customSplitsCallback: (count, near, far, target) => {
      for (const split of splits) target.push(Math.min(1, split / far));
    },
  }, bake.node);
  csm.fade = true;
  csm._init({ camera, renderer });
  sun.shadow.shadowNode = csm;
  // far cascades have bigger texels: scale the offset with them
  csm.lights.forEach((light, i) => {
    light.shadow.normalBias = [0.007, 0.05, 0.18, 0.55][i] ?? 0.6;
    light.shadow.autoUpdate = false;
    light.shadow.camera.layers.set(MOVING);
    if (i < 2) light.shadow.camera.layers.enable(MOVING_SMALL);
  });

  const hemi = new THREE.HemisphereLight(0xaed3ff, 0xb2a06a, 0.75);
  scene.add(hemi);

  let frame = 0, farEvery = 4;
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
      bake.aim(p.sunDir);
    },
    /** Once per frame, so extra renders (the lake mirror) don't redraw the cascades. */
    beforeRender() {
      frame++;
      // near cascades every frame; the last every 4th (lean: 8th) frame on odd frames, any between on even ones,
      // so the amortised cascades never redraw together
      const last = csm.lights.length - 1;
      csm.lights.forEach((light, i) => {
        light.shadow.needsUpdate = i < 2 || frame < 4 || (i === last ? frame % farEvery === 1 : frame % 2 === 0);
      });
    },
    /** After the camera's fov, aspect or near/far change. */
    cameraChanged() {
      csm.updateFrustums();
    },
    /** Lean pace: the far cascade at half the rate; small movers shadow only up close. A map is not resized here:
     *  that leaves receivers bound to the destroyed one. */
    lean() {
      farEvery = 8;
      for (let i = 1; i < csm.lights.length; i++) csm.lights[i].shadow.camera.layers.disable(MOVING_SMALL);
    },
    /** What the scene does around a bake: `{ before(), after() }`. */
    set bakeHooks(hooks) {
      bake.node.hooks = hooks;
    },
  };
}
