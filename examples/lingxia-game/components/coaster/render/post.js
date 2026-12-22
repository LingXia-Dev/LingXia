// One composite pass: a mild action-camera lens (barrel), velocity motion blur that does not smear the static
// foreground (hands, train) into the world, bloom on real light only, then tone mapping and a gentle vignette.
import * as THREE from 'three/webgpu';
import {
  Fn, Loop, int, vec2, vec3, vec4, float, uv, pass, mrt, output, velocity, uniform, renderOutput, length, min,
  max, mix, smoothstep, dot, screenSize, fract, sin,
} from 'three/tsl';
import { bloom } from 'three/addons/tsl/display/BloomNode.js';
import { QUALITY } from '../core/gpu.js';

export function createPost({ renderer, scene, camera }) {
  const pipeline = new THREE.RenderPipeline(renderer);
  const scenePass = pass(scene, camera, { samples: QUALITY.msaa });
  const blur = QUALITY.motionSamples > 0;
  if (blur) scenePass.setMRT(mrt({ output, velocity }));
  const color = scenePass.getTextureNode('output');
  const vel = blur ? scenePass.getTextureNode('velocity') : null;

  const k = {
    lens: uniform(0.0),        // barrel strength
    shutter: uniform(0.55),    // share of the frame's motion smeared
    exposure: uniform(1.0),
    flash: uniform(0.0),       // the burst out of the tunnel
    vignette: uniform(0.16),
  };

  const glow = QUALITY.bloom ? bloom(color, 0.16, 0.5, 1.25) : null;
  const glowTex = glow ? glow.getTextureNode() : null;

  const lensUV = Fn(([p]) => {
    const aspect = screenSize.x.div(screenSize.y);
    const q = p.sub(0.5).mul(vec2(aspect, 1)).toVar();
    const corner = vec2(aspect, 1).mul(0.5);
    const r2 = dot(q, q).div(dot(corner, corner));
    // stretch toward the corners, scaled so the corners still sample inside the frame
    const s = float(1).add(k.lens.mul(r2)).div(float(1).add(k.lens));
    return q.mul(s).div(vec2(aspect, 1)).add(0.5);
  });

  const composite = Fn(() => {
    const p = lensUV(uv()).toVar();
    const centre = color.sample(p).toVar();
    const col = centre.rgb.toVar();
    if (blur) {
      const toUV = vec2(0.5, -0.5);
      const v = vel.sample(p).xy.mul(toUV).mul(k.shutter).toVar();
      const L = length(v).toVar();
      v.mulAssign(min(float(1), float(0.055).div(max(L, 1e-5))));
      L.assign(length(v));
      const N = QUALITY.motionSamples;
      const jitter = fract(sin(dot(uv(), vec2(12.9898, 78.233))).mul(43758.5453)).sub(0.5);
      const sum = col.toVar();
      const weight = float(1).toVar();
      Loop({ start: int(0), end: int(N) }, ({ i }) => {
        const t = float(i).add(0.5).add(jitter).div(N).sub(0.5);
        const s = p.add(v.mul(t));
        const sv = length(vel.sample(s).xy.mul(toUV).mul(k.shutter));
        // a sample that barely moves is foreground: keep it out of a fast background's streak
        const w = smoothstep(0.1, 0.45, sv.div(max(L, 1e-5)));
        sum.addAssign(color.sample(s).rgb.mul(w));
        weight.addAssign(w);
      });
      col.assign(mix(col, sum.div(weight), smoothstep(0.0006, 0.003, L)));
    }
    if (glow) col.addAssign(glowTex.sample(p).rgb);
    col.mulAssign(k.exposure);
    col.assign(mix(col, vec3(1.6, 1.55, 1.42), k.flash));
    return vec4(col, 1);
  })();

  const mapped = renderOutput(composite);
  const final = Fn(() => {
    const c = mapped.rgb.toVar();
    const q = uv().sub(0.5);
    const r = dot(q, q).mul(2);
    c.mulAssign(float(1).sub(smoothstep(0.28, 1.0, r).mul(k.vignette)));
    // grade toward the photographs: a firmer S curve, colour held back a little, reds left alone
    // the curve runs on brightness only, so more contrast does not also mean more colour
    const y = dot(c, vec3(0.2126, 0.7152, 0.0722));
    const curved = mix(y, y.mul(y).mul(float(3).sub(y.mul(2))), 0.46);
    c.mulAssign(curved.div(max(y, 1e-4)).mul(1.025));
    const l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    const red = smoothstep(0.12, 0.34, c.r.sub(max(c.g, c.b)));
    c.assign(mix(vec3(l), c, mix(float(0.84), float(1.02), red)));
    // dither the smooth sky gradient
    const n = fract(sin(dot(uv().mul(screenSize), vec2(12.9898, 78.233))).mul(43758.5453));
    c.addAssign(n.sub(0.5).div(255));
    return vec4(c.clamp(0, 1), 1);
  })();

  pipeline.outputColorTransform = false;
  pipeline.outputNode = final;

  return {
    pipeline,
    uniforms: k,
    scenePass,
    render: () => pipeline.render(),
  };
}
