// The summer sky: a deep blue gradient, flat-bottomed cumulus raymarched once on the GPU into a panorama (so
// they cost nothing per frame and can be re-lit for golden hour), the same sky as environment light, and the
// aerial perspective that fades the far land into the horizon's blue.
import * as THREE from 'three/webgpu';
import {
  Fn, Loop, If, vec2, vec3, vec4, float, uv, texture, normalize, dot, max, min, mix, pow, exp, sqrt, sin, cos,
  atan, asin, smoothstep, clamp, length, step, positionLocal, positionWorld, positionWorldDirection, texture3D,
  cameraPosition, output, mx_noise_float, fract, Break,
} from 'three/tsl';
import { shared, G, QUALITY } from '../core/gpu.js';
import { cloudNoise3D } from '../core/textures.js';

const PI = Math.PI;

export function createSky({ renderer, scene }) {
  const u = {
    zenith: shared(new THREE.Color()), mid: shared(new THREE.Color()), horizon: shared(new THREE.Color()),
    haze: shared(new THREE.Color()), glow: shared(new THREE.Color()), hazeDensity: shared(0.0003),
    cloudLit: shared(new THREE.Color()), cloudShade: shared(new THREE.Color()),
    cloudTurn: shared(0), ground: shared(new THREE.Color(0x7a8a4c)),
  };

  // ------------------------------------------------------------ cloud panorama
  const [W, H, STEPS] = QUALITY.cloud;
  const cloudRT = new THREE.RenderTarget(W, H, { type: THREE.HalfFloatType, depthBuffer: false });
  cloudRT.texture.wrapS = THREE.RepeatWrapping;
  cloudRT.texture.wrapT = THREE.ClampToEdgeWrapping;
  cloudRT.texture.minFilter = THREE.LinearFilter;
  cloudRT.texture.magFilter = THREE.LinearFilter;
  cloudRT.texture.generateMipmaps = false;

  const bakeSun = shared(new THREE.Vector3(0, 1, 0));
  const R = 60000, BASE = 1150, TOP = 1900;

  const volume = cloudNoise3D();

  /** Cloud density at world point p with normalised height hn in the layer: separate cumulus on a flat base. */
  const density = (at, hn, detail) => {
    // warp the sample point, so outlines come out ragged instead of round
    const warp = texture3D(volume, at.div(610)).level(0);
    const p = at.add(vec3(warp.g.sub(0.5), warp.b.sub(0.5).mul(0.35), warp.r.sub(0.5)).mul(260));
    // weather map: where clouds are at all. Most of the sky stays clear.
    const w = mx_noise_float(vec3(p.x.div(1050), 0.37, p.z.div(1050)))
      .add(mx_noise_float(vec3(p.x.div(430), 4.1, p.z.div(430))).mul(0.5))
      .add(mx_noise_float(vec3(p.x.div(170), 7.7, p.z.div(170))).mul(0.2));
    const cover = smoothstep(0.22, 0.72, w).toVar();
    // a hard flat bottom, and a top that towers higher where the cloud is stronger
    const top = cover.mul(0.74).add(0.2);
    const profile = smoothstep(0.0, 0.035, hn).mul(smoothstep(top, top.mul(0.42), hn));
    const base = cover.mul(profile);
    const big = texture3D(volume, p.div(1150)).level(0).r;
    let d = base.sub(float(1).sub(big).mul(0.5));
    if (detail) {
      // cauliflower: small cells carve the edges, strongest near the top
      const fine = texture3D(volume, p.div(390)).level(0);
      const wisp = texture3D(volume, p.div(137)).level(0).g;
      const grain = texture3D(volume, p.div(49)).level(0).b;
      const erode = float(1).sub(fine.r.mul(0.5).add(fine.g.mul(0.22)).add(wisp.mul(0.18)).add(grain.mul(0.1)));
      d = d.sub(erode.mul(hn.mul(0.4).add(0.56)));
    } else {
      d = d.sub(0.16);
    }
    return clamp(d.mul(2.3), 0, 1).mul(smoothstep(0.0, 0.02, hn)).mul(step(0.001, cover));
  };

  const bakeNode = Fn(() => {
    const az = uv().x.sub(0.5).mul(PI * 2);
    const vv = uv().y;
    const el = vv.mul(vv).mul(PI / 2).add(0.004);
    const d = vec3(sin(az).mul(cos(el)), sin(el), cos(az).mul(cos(el)));

    const shell = (h) => {
      const b = d.y.mul(R);
      return sqrt(b.mul(b).add(float(2 * R * h + h * h))).sub(b);
    };
    const t0 = shell(BASE);
    const t1 = min(shell(TOP), t0.add(5200));
    const dt = t1.sub(t0).div(STEPS);
    // per-texel jitter hides step banding
    const jitter = fract(sin(dot(uv(), vec2(12.9898, 78.233))).mul(43758.5453));
    const t = t0.add(dt.mul(jitter)).toVar();
    const trans = float(1).toVar();
    const sunLight = float(0).toVar();
    const ambLight = float(0).toVar();
    const mu = dot(d, bakeSun);
    const silver = pow(max(mu, 0), 6).mul(0.55).add(0.75);

    Loop({ start: 0, end: STEPS }, () => {
      const p = d.mul(t).toVar();
      const alt = length(p.add(vec3(0, R, 0))).sub(R);
      const hn = alt.sub(BASE).div(TOP - BASE).toVar();
      const rho = density(p, hn, true).toVar();
      If(rho.greaterThan(0.004), () => {
        // light march toward the sun
        const shade = float(0).toVar();
        for (let i = 1; i <= 5; i++) {
          const lp = p.add(bakeSun.mul(i * i * 20 + 14));
          const la = length(lp.add(vec3(0, R, 0))).sub(R).sub(BASE).div(TOP - BASE);
          shade.addAssign(density(lp, la, false).mul(i * 1.15));
        }
        const sunT = exp(shade.mul(-0.9)).mul(0.86).add(exp(shade.mul(-0.16)).mul(0.14));
        const ext = rho.mul(0.026);
        const step_ = exp(ext.mul(dt).negate());
        const absorbed = trans.mul(float(1).sub(step_));
        sunLight.addAssign(absorbed.mul(sunT).mul(silver));
        ambLight.addAssign(absorbed.mul(smoothstep(0.02, 0.55, hn)));
        trans.mulAssign(step_);
      });
      If(trans.lessThan(0.015), () => { Break(); });
      t.addAssign(dt);
    });
    return vec4(sunLight, ambLight, 0, float(1).sub(trans));
  })();

  const bakeMaterial = new THREE.NodeMaterial();
  bakeMaterial.fragmentNode = bakeNode;
  const bakeQuad = new THREE.QuadMesh(bakeMaterial);

  const bakedSun = new THREE.Vector3(9, 9, 9);
  function bakeClouds(sunDir, force = false) {
    if (!force && bakedSun.angleTo(sunDir) < 0.12) return false;
    bakedSun.copy(sunDir);
    bakeSun.value.copy(sunDir);
    const prev = renderer.getRenderTarget();
    renderer.setRenderTarget(cloudRT);
    bakeQuad.render(renderer);
    renderer.setRenderTarget(prev);
    return true;
  }

  // ------------------------------------------------------------ sky radiance
  const cloudTex = texture(cloudRT.texture);

  const hazeColor = Fn(([rd]) => {
    const mu = max(dot(rd, G.sunDir), 0);
    return u.haze.add(u.glow.mul(pow(mu, 6).mul(0.14)));
  });

  const makeSky = ({ disc, ground }) => Fn(([dirIn]) => {
    const rd = normalize(dirIn).toVar();
    const up = max(rd.y, 0).toVar();
    const col = mix(u.horizon, u.mid, smoothstep(0.0, 0.2, up)).toVar();
    col.assign(mix(col, u.zenith, smoothstep(0.1, 0.72, up)));
    const mu = max(dot(rd, G.sunDir), 0).toVar();
    col.addAssign(u.glow.mul(pow(mu, 8).mul(0.07).add(pow(mu, 80).mul(0.22))));

    // cumulus
    const cu = atan(rd.x, rd.z).div(PI * 2).add(0.5).add(u.cloudTurn);
    const cv = sqrt(asin(up.clamp(0, 1)).div(PI / 2));
    const c = cloudTex.sample(vec2(cu, cv)).level(0).toVar();
    const fade = smoothstep(0.008, 0.11, up);
    // sky light fills the undersides, so the flat bases read blue-grey under bright tops
    const lit = u.cloudLit.mul(c.r.mul(1.18)).add(u.cloudShade.mul(c.a.mul(0.56).add(c.g.mul(0.5))));
    // distant cloud takes the colour of the air in front of it
    const far = smoothstep(0.28, 0.02, up);
    const tinted = mix(lit, u.horizon.mul(c.a), far.mul(0.55));
    col.assign(col.mul(float(1).sub(c.a.mul(fade))).add(tinted.mul(fade)));

    // meet the haze exactly at the horizon
    col.assign(mix(hazeColor(rd), col, smoothstep(-0.005, 0.075, rd.y)));
    if (ground) col.assign(mix(col, u.ground, smoothstep(0.0, 0.18, rd.y.negate())));
    if (disc) {
      const ang = length(rd.sub(G.sunDir)).toVar();
      const core = smoothstep(0.012, 0.008, ang).mul(30);
      const halo = exp(ang.mul(-38)).mul(1.2).add(exp(ang.mul(-9)).mul(0.14));
      col.addAssign(G.sunColor.mul(core.add(halo)).mul(float(1).sub(c.a.mul(0.92))).mul(step(0, rd.y)));
    }
    return col;
  });

  const skyVisible = makeSky({ disc: true, ground: false });
  const skyPlain = makeSky({ disc: false, ground: false });
  const skyEnv = makeSky({ disc: false, ground: true });

  // ------------------------------------------------------------ dome
  // centred on the camera every frame, so its motion vectors are those of an infinitely far sky
  const domeMaterial = new THREE.MeshBasicNodeMaterial({ side: THREE.BackSide, depthWrite: false, fog: false });
  domeMaterial.colorNode = skyVisible(positionLocal);
  const dome = new THREE.Mesh(new THREE.SphereGeometry(6000, 48, 24), domeMaterial);
  dome.frustumCulled = false;
  dome.renderOrder = 100;
  dome.name = 'sky';
  scene.add(dome);

  // ------------------------------------------------------------ aerial perspective
  scene.fogNode = Fn(() => {
    const v = positionWorld.sub(cameraPosition).toVar();
    const dist = length(v).toVar();
    const rd = v.div(max(dist, 1e-3)).toVar();
    // haze thins with height, so the view from the top stays clear
    const mid = max(positionWorld.y.add(cameraPosition.y).mul(0.5), 0);
    const depth = max(dist.sub(110), 0).mul(u.hazeDensity).mul(exp(mid.mul(-1 / 190)));
    const T = exp(vec3(0.82, 1.0, 1.28).mul(depth).negate()).toVar();
    return vec4(output.rgb.mul(T).add(hazeColor(rd).mul(T.oneMinus())), output.a);
  })();

  // ------------------------------------------------------------ environment light
  const envScene = new THREE.Scene();
  envScene.backgroundNode = skyEnv(positionWorldDirection);
  const pmrem = new THREE.PMREMGenerator(renderer);
  let envTarget = null;
  function refreshEnvironment() {
    if (!envTarget) {
      envTarget = pmrem.fromScene(envScene, 0, 0.1, 10, { size: 128 });
      scene.environment = envTarget.texture;
    } else {
      pmrem.fromScene(envScene, 0, 0.1, 10, { size: 128, renderTarget: envTarget });
    }
  }

  let envH = -1;
  return {
    uniforms: u,
    dome,
    skyColor: skyPlain,
    hazeColor,
    apply(p) {
      u.zenith.value.copy(p.zenith);
      u.mid.value.copy(p.mid);
      u.horizon.value.copy(p.horizon);
      u.haze.value.copy(p.haze);
      u.glow.value.copy(p.glow);
      u.hazeDensity.value = p.hazeDensity;
      u.cloudLit.value.copy(p.cloudLit);
      u.cloudShade.value.copy(p.cloudShade);
      const rebaked = bakeClouds(p.sunDir);
      if (rebaked || Math.abs(p.h - envH) > 0.04) {
        envH = p.h;
        refreshEnvironment();
      }
    },
    update(time, camera) {
      u.cloudTurn.value = (time * 0.00035) % 1;
      dome.position.copy(camera.position);
    },
  };
}
