/// <reference lib="webworker" />
import * as T from 'three/webgpu';
import type { CanvasContextEvent, CanvasResizeEvent } from '@lingxia/view';
import { capacity, elevation, ground, mill, peaks, cottage, type Planet } from './world.ts';

const up = new T.Vector3(0,1,0);
const snow = 0xfff9dd, bark = 0x9c5139, rose = 0xff7488, yellow = 0xffc43f;
const palettes = [[0x007e68,0x36bd77],[0xe64769,0xff8e97],[0x6fa726,0xb7dc42]];

function globe() {
  const geometry = new T.IcosahedronGeometry(1, 27);
  const pos = geometry.getAttribute('position');
  // Interpolate height before looking up colour so the beaches stay narrow and continuous.
  const uv = geometry.getAttribute('uv');
  const p = new T.Vector3();
  for (let i=0; i<pos.count; i++) {
    p.fromBufferAttribute(pos,i).normalize();
    uv.setXY(i, T.MathUtils.clamp((elevation(p)+1.4)/3,0,1),0.5);
    p.multiplyScalar(ground(p));
    pos.setXYZ(i,p.x,p.y,p.z);
  }
  const stops = [
    [-1.4,0x184da8],[-0.78,0x087acd],[-0.36,0x00bddd],[-0.14,0x26daca],
    [-0.06,0x76f6dc],[-0.04,0xd7fff0],[-0.02,0xffe6ac],[0.068,0xffd484],
    [0.1,0xc7eb77],[0.28,0xa8df54],[0.73,0x71c75d],[1.6,0x1b9481],
  ];
  const data = new Uint8Array(256*4);
  const c = new T.Color(), next = new T.Color();
  let k = 1;
  for (let i=0;i<256;i++) {
    const h = i*3/256-1.4;
    while (h > stops[k][0]) k++;
    const [lo,from] = stops[k-1], [hi,to] = stops[k];
    c.setHex(from).lerp(next.setHex(to),(h-lo)/(hi-lo));
    data.set([255*c.r,255*c.g,255*c.b,255],i*4);
  }
  const map = new T.DataTexture(data,256,1);
  map.magFilter = map.minFilter = T.LinearFilter;
  map.needsUpdate = true;
  geometry.computeVertexNormals();
  return new T.Mesh(geometry,new T.MeshStandardMaterial({map,flatShading:true,roughness:0.82}));
}

function pieces(parent: T.Object3D, geometry: T.BufferGeometry, count: number, glow = false) {
  const material = glow ? new T.MeshBasicMaterial() : new T.MeshStandardMaterial({flatShading:true});
  const mesh = new T.InstancedMesh(geometry,material,count);
  mesh.frustumCulled = false;
  mesh.count = 0;
  parent.add(mesh);
  const part = new T.Object3D(), tint = new T.Color();
  return {
    mesh,
    place(base: T.Object3D | null, color: number, x: number,y: number,z: number,
          w: number,h: number,d: number,angle = 0) {
      part.position.set(x,y,z);
      part.rotation.z = angle;
      part.scale.set(w,h,d);
      part.updateMatrix();
      if (base) part.matrix.premultiply(base.matrix);
      mesh.setMatrixAt(mesh.count,part.matrix);
      mesh.setColorAt(mesh.count++,tint.setHex(color));
    },
    finish() {
      mesh.instanceMatrix.needsUpdate = true;
      if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    },
    dispose() { mesh.dispose(); material.dispose(); geometry.dispose(); },
  };
}

export async function openPlanet(event: CanvasContextEvent, world: Planet) {
  const scene = new T.Scene();
  const renderer = new T.WebGPURenderer({ canvas:event.canvas as unknown as OffscreenCanvas, antialias:true });
  const camera = new T.OrthographicCamera(-1,1,1,-1,0.1,18);
  camera.position.z = 6;
  const globeGroup = new T.Group(), land = globe();
  globeGroup.add(land);
  const sun = new T.DirectionalLight(0xffedbd,2.35);
  sun.position.set(-3,5,4);
  const sky = new T.HemisphereLight(0xfffaff,0x96aeff,1.65);
  const rim = new T.DirectionalLight(0x83eeff,2.6);
  rim.position.set(2,2,-5);
  const backdrop = new T.Color(0x11234c);
  scene.background = backdrop;
  scene.add(globeGroup,sun,sky,rim);

  // Vertex colours form a soft atmospheric rim without a full-screen post pass.
  const haze = new T.RingGeometry(0.95,1.47,96,12);
  const vertices = haze.getAttribute('position');
  const fade = new T.BufferAttribute(new Float32Array(vertices.count*4),4);
  for (let i=0;i<vertices.count;i++) {
    const radius = Math.hypot(vertices.getX(i),vertices.getY(i));
    fade.setXYZW(i,1,1,1,Math.pow(Math.max(0,(1.47-radius)/0.52),4));
  }
  haze.setAttribute('color',fade);
  const halo = new T.Mesh(haze,new T.MeshBasicMaterial({ vertexColors:true, transparent:true, depthWrite:false }));
  halo.position.z = -1.8;
  scene.add(halo);

  const nebula = new T.PlaneGeometry(2,2,32,32);
  const field = nebula.getAttribute('position');
  const light = new T.BufferAttribute(new Float32Array(field.count*4),4);
  for (let i=0; i<field.count; i++) {
    const x = field.getX(i), y = field.getY(i);
    const band = Math.exp(-5*(y-x*0.53)**2);
    const edge = Math.pow((1-x*x)*(1-y*y),1.35);
    light.setXYZW(i,0.06+0.38*(1-y)/2,0.24+0.37*y,1,edge*(0.20+0.52*band));
  }
  nebula.setAttribute('color',light);
  const galaxy = new T.Mesh(nebula,new T.MeshBasicMaterial({vertexColors:true,transparent:true,depthWrite:false}));
  galaxy.position.z = -3;
  scene.add(galaxy);
  const orbit = new T.Mesh(new T.TorusGeometry(1.26,0.0026,5,128),
    new T.MeshBasicMaterial({color:0xf6d898,transparent:true,opacity:0.55,depthWrite:false}));
  orbit.rotation.set(1.18,0,-0.42,'ZXY');
  orbit.position.z = -1.58;
  scene.add(orbit);

  const band = new T.Mesh(new T.TorusGeometry(0.196,0.009,6,72),
    new T.MeshBasicMaterial({color:0xffdf95}));
  band.rotation.set(1.29,0,0.29,'ZXY');
  scene.add(band);
  const ball = () => new T.IcosahedronGeometry(1,1);
  const trees = pieces(globeGroup,ball(),capacity*4+110);
  const cones = pieces(globeGroup,new T.ConeGeometry(1,1,9),capacity*2+8);
  const blocks = pieces(globeGroup,new T.BoxGeometry(),capacity+46);
  const glow = pieces(globeGroup,ball(),capacity+48,true);
  const clouds = pieces(scene,new T.SphereGeometry(1,22,12),15);
  const stars = pieces(scene,new T.OctahedronGeometry(),300,true);
  const drops = pieces(scene,ball(),36,true);
  const decor = pieces(globeGroup,ball(),600);
  const mountains = pieces(globeGroup,new T.ConeGeometry(1,1,7),72);
  const faces = pieces(scene,new T.SphereGeometry(1,14,10),128);
  const soft = new Uint8Array(32*32*4);
  for (let i=0;i<32*32;i++) {
    const d = Math.hypot(i%32-15.5, Math.floor(i/32)-15.5)/16;
    soft.set([255,255,255,255*Math.max(0,1-d)**2],i*4);
  }
  const falloff = new T.DataTexture(soft,32,32);
  falloff.magFilter = T.LinearFilter;
  falloff.needsUpdate = true;
  const sparks = pieces(scene,new T.PlaneGeometry(2,2),capacity+32,true);
  Object.assign(sparks.mesh.material,{ map:falloff,transparent:true,depthWrite:false,blending:T.AdditiveBlending,opacity:0.65 });
  const batches = [trees,cones,blocks,glow,clouds,stars,drops,faces,sparks];
  const anchor = new T.Object3D();
  function stand(p: T.Vector3, scale = 1) {
    anchor.position.copy(p).multiplyScalar(ground(p)-0.006);
    anchor.quaternion.setFromUnitVectors(up,p);
    anchor.scale.setScalar(scale);
    anchor.updateMatrix();
    return anchor;
  }

  // A Fibonacci lattice keeps the little rock and flower clusters evenly spaced.
  const normal = new T.Vector3();
  for (let i=0;i<160;i++) {
    normal.setFromSphericalCoords(1,Math.acos(1-(i+0.5)/80),i*2.4);
    const a = stand(normal), h = elevation(normal);
    if (normal.distanceTo(mill)<0.25 || normal.distanceTo(cottage)<0.18) continue;
    if (h>0.12) {
      decor.place(a,0x529b60,0,0,0,0.046,0.015,0.041);
      decor.place(a,i%2 ? snow : yellow,0,0.023,0,0.022,0.02,0.022);
      if (i%3===0) decor.place(a,rose,0.033,0.019,0,0.016,0.015,0.016);
    } else if (h < -0.3) {
      decor.place(a,0x87f7ec,0,0.004,0,0.041,0.006,0.009);
    }
  }
  for (const peak of peaks) {
    const a = stand(peak);
    for (const [x,h,z] of [[-0.11,0.22,0],[0.02,0.32,0.01],[0.12,0.18,0.08]]) {
      mountains.place(a,0x6083a0,x,h*0.43,z,h*0.52,h,h*0.5);
      mountains.place(a,0xf6ffff,x,h*0.77,z,h*0.205,h*0.365,h*0.205);
    }
  }
  for (const [x,y,z] of [[-1,0.08,0.15],[-0.63,-0.78,0.1],[0.79,0.53,0.06],[0.1,0.2,-1]]) {
    const a = stand(normal.set(x,y,z).normalize());
    for (let i=0; i<4; i++) {
      const dx = i*0.087-0.11, dz = 0.035*(i%2);
      const h = [0.12,0.21,0.16,0.1][i];
      mountains.place(a,0x087864,dx,h*0.36,dz,h*0.39,h*0.88,h*0.39);
      mountains.place(a,0x30be82,dx,h*0.7,dz,h*0.32,h*0.76,h*0.32);
    }
  }
  decor.finish();
  mountains.finish();
  const seeds = Array.from({length:174},(_,i) => ({
    x: Math.sin(79*i+0.06)*2.18, y: Math.cos(123.4*i+2)*2.6, size: 0.004+0.010*(i%7)/7,
  }));
  const bunny = new T.Vector3();
  function draw() {
    const { night, time, cloud } = world;
    for (const b of batches) b.mesh.count = 0;
    globeGroup.quaternion.copy(world.rotation);
    backdrop.setHex(night ? 0x100f32 : 0x142854);
    halo.material.color.setHex(night ? 0x856add : 0x4ac6f5);
    sun.color.setHex(night ? 0x95bcff : 0xffefd4);
    sun.intensity = night ? 1.1 : 2.35;
    sky.color.setHex(night ? 0xabb4ff : 0xfffaff);
    sky.groundColor.setHex(night ? 0xaf7aff : 0xb1c4ff);
    sky.intensity = night ? 0.98 : 1.87;
    rim.color.setHex(night ? 0xaa8dff : 0x83eeff);
    galaxy.material.opacity = night ? 0.68 : 1;
    const moonX = -1.02+Math.cos(time*0.18)*0.05;
    const moonY = 1.08+Math.sin(time*0.18)*0.06;
    band.position.set(moonX,moonY,-0.36);
    clouds.place(null,night ? 0xffcab1 : 0xffaa47,moonX,moonY,-0.36,0.125,0.125,0.125);
    for (const [i,s] of seeds.entries()) {
      const r = s.size*(1.05+0.28*Math.sin(time*1.7+i));
      stars.place(null,i%4 ? 0xbad9ff : 0xffdd99,s.x,s.y,-2,r,r*1.5,r);
      if (i%5===0) stars.place(null,snow,s.x,s.y,-2,r*2.5,r*0.45,r);
    }
    // A miniature working windmill marks north while the player spins the planet.
    const tower = stand(mill);
    blocks.place(tower,snow,0,0.12,0,0.18,0.26,0.17);
    cones.place(tower,0xe34440,0,0.31,0,0.167,0.16,0.167);
    blocks.place(tower,bark,0,0.055,0.087,0.052,0.108,0.011);
    for (const sign of [-1,1]) glow.place(tower,night ? yellow : 0x284468,sign*0.054,0.135,0.087,0.018,0.025,0.008);
    blocks.place(tower,0xc95738,0,0.224,0,0.212,0.024,0.20);
    blocks.place(tower,0xf19146,0,0.025,0,0.20,0.04,0.19);
    for (let i=0;i<4;i++) {
      const a = time*0.92 + i*Math.PI/2;
      blocks.place(tower,bark,-Math.sin(a)*0.095,0.235+Math.cos(a)*0.095,0.145,0.013,0.19,0.018,a);
      blocks.place(tower,snow,-Math.sin(a)*0.137,0.235+Math.cos(a)*0.137,0.155,0.047,0.13,0.014,a);
      blocks.place(tower,0xfc6749,-Math.sin(a)*0.185,0.235+Math.cos(a)*0.185,0.164,0.048,0.014,0.005,a);
    }
    trees.place(tower,rose,0,0.235,0.17,0.034,0.034,0.034);

    const house = stand(cottage);
    blocks.place(house,0xffcd81,0,0.067,0,0.21,0.155,0.17);
    for (const side of [-1,1]) {
      blocks.place(house,0xe04745,side*0.066,0.174,0,0.166,0.04,0.225,-side*0.53);
      glow.place(house,night ? 0xffdb69 : 0x236086,side*0.063,0.07,0.088,0.025,0.031,0.006);
    }
    blocks.place(house,0x754139,0,0.044,0.089,0.05,0.091,0.01);
    blocks.place(house,0x824536,0.07,0.218,-0.04,0.044,0.12,0.042);
    for (let i=0;i<3;i++) {
      const t = (time*0.35+i/3)%1;
      const r = 0.033*(1-t);
      trees.place(house,0xf4ebe6,0.07+0.12*t,0.30+0.22*t,-0.04,r,r,r);
    }
    // A little sloop follows a sheltered arc of the eastern bay.
    normal.set(0.58+0.064*Math.sin(time*0.45),0.47+0.05*Math.cos(time*0.45),0.65).normalize();
    const ship = stand(normal);
    ship.rotateZ(Math.sin(time*2.2)*0.07);
    ship.updateMatrix();
    trees.place(ship,0xe95637,0,0.026,0,0.108,0.044,0.049);
    blocks.place(ship,bark,0,0.118,0,0.012,0.195,0.012);
    cones.place(ship,snow,-0.039,0.122,0.01,0.055,0.141,0.011,-0.31);
    cones.place(ship,0xffac35,0.03,0.105,0.014,0.034,0.097,0.01,0.24);
    blocks.place(ship,rose,0.026,0.215,0,0.054,0.027,0.008);
    if (night) {
      for (const home of [cottage,mill]) {
        const a = stand(home);
        normal.set(0,0.09,0.12).applyMatrix4(a.matrix).applyQuaternion(world.rotation);
        sparks.place(null,0xffad25,normal.x,normal.y,normal.z+0.05,0.23,0.22,1);
      }
      for (let i=0;i<21;i++) {
        const u = time*0.75+i*53;
        normal.setFromSphericalCoords(1.086+0.035*Math.sin(u),0.6+1.95*(i%8)/8,i*2.4+0.045*Math.sin(u));
        const r = 0.007+0.004*Math.cos(u);
        glow.place(null,0xffec85,normal.x,normal.y,normal.z,r,r,r);
        normal.applyQuaternion(world.rotation);
        sparks.place(null,0xffdb5a,normal.x,normal.y,normal.z,r*7,r*7,1);
      }
    }
    let mature = 0;
    for (const [i,tree] of world.trees.entries()) {
      const p = tree.normal, g = tree.growth;
      const a = stand(p,0.37+0.63*Math.sqrt(g));
      const [dark,light] = palettes[tree.kind];
      trees.place(a,0x467e4c,0.016,0,0,0.091,0.018,0.071);
      blocks.place(a,bark,0,0.072,0,0.038,0.16,0.038);
      if (!tree.kind) {
        cones.place(a,dark,0,0.151,0,0.116,0.19,0.116);
        cones.place(a,light,0,0.227,0,0.088,0.18,0.088);
      } else {
        trees.place(a,dark,0,0.166,0,0.115,0.106,0.105);
        trees.place(a,light,-0.028,0.218,0.018,0.088,0.092,0.085);
        trees.place(a,light,0.066,0.176,0.042,0.064,0.067,0.066);
      }
      if (night) {
        const x = 0.09*Math.sin(time+i), y = 0.32+0.04*Math.cos(time*2+i);
        glow.place(a,0xffdb78,x,y,0.075,0.012,0.012,0.012);
        normal.set(x,y,0.075).applyMatrix4(a.matrix).applyQuaternion(world.rotation);
        sparks.place(null,0xffb62c,normal.x,normal.y,normal.z,0.1,0.1,1);
      }
      if (g<1 || ++mature%3 || mature>18) continue;
      // The rabbit stays anchored to its tree, with its face tilted towards the viewer.
      bunny.set(i%2 ? -0.16 : 0.16,0.11,0).applyMatrix4(a.matrix).applyQuaternion(world.rotation);
      const x = bunny.x, y = bunny.y + Math.max(0,Math.sin(time*3+i))*0.066;
      const z = bunny.z + 0.19*Math.max(0,bunny.z);
      const blink = Math.cos(time*2+i)>0.993;
      faces.place(null,snow,x,y,z,0.071,0.072,0.068);
      faces.place(null,0xfffbeb,x,y+0.073,z+0.012,0.097,0.083,0.084);
      for (const sign of [-1,1]) {
        faces.place(null,snow,x+sign*0.046,y+0.171,z,0.03,0.08,0.028,-sign*0.25);
        faces.place(null,0xff949d,x+sign*0.047,y+0.182,z+0.018,0.016,0.054,0.013,-sign*0.25);
        faces.place(null,0x2c1631,x+sign*0.035,y+0.084,z+0.092,0.011,blink ? 0.002 : 0.015,0.009);
        faces.place(null,0xff9298,x+sign*0.058,y+0.056,z+0.078,0.016,0.009,0.007);
        faces.place(null,snow,x+sign*0.037,y-0.034,z+0.03,0.035,0.029,0.037);
      }
      faces.place(null,rose,x,y+0.056,z+0.097,0.01,0.007,0.008);
    }
    for (const [x,y,r] of [[-0.19,-0.02,0.116],[-0.076,0.052,0.153],[0.072,0.024,0.13],[0.185,-0.018,0.097],[0,-0.035,0.149]]) {
      clouds.place(null,world.rain ? 0x9ad5ff : 0xf8fcff,cloud.x+x,cloud.y+y,2,r,r*0.83,r);
    }
    for (const sign of [-1,1]) {
      faces.place(null,0x324265,cloud.x+sign*0.073,cloud.y-0.017,2.17,0.012,0.017,0.009);
      faces.place(null,0xff8a9d,cloud.x+sign*0.115,cloud.y-0.045,2.165,0.021,0.011,0.01);
    }
    faces.place(null,0x46567f,cloud.x,cloud.y-0.044,2.155,0.015,0.009,0.009);
    if (world.rain) for (let i=0;i<35;i++) {
      const t = (i*0.71+time*2.3)%1;
      drops.place(null,0x84ebff,cloud.x+0.23*Math.sin(i*33),cloud.y-0.09-t*0.53,1.75,0.008,0.036,0.008);
    }
    for (const b of batches) b.finish();
  }

  let radius = 1, cx = 0, cy = 0;
  function resize({width,height,scale}: Pick<CanvasResizeEvent,'width'|'height'|'scale'>) {
    if (!width || !height) return;
    renderer.setDrawingBufferSize(width,height,scale);
    radius = Math.min(width/2.85,height/3.04);
    cx = width/2; cy = height/2;
    Object.assign(camera,{left:-cx/radius,right:cx/radius,top:cy/radius,bottom:-cy/radius});
    galaxy.scale.set(cx/radius,cy/radius,1);
    camera.updateProjectionMatrix();
  }
  let frame = 0, last = 0;
  function animate(now: number) {
    if (event.signal.aborted) return;
    world.tick(last ? Math.min(0.06,(now-last)/1000) : 0);
    last = now;
    draw();
    renderer.render(scene,camera);
    frame = requestAnimationFrame(animate);
  }
  function dispose() {
    cancelAnimationFrame(frame);
    for (const b of [...batches,decor]) b.dispose();
    falloff.dispose();
    band.geometry.dispose();
    band.material.dispose();
    mountains.dispose();
    galaxy.material.dispose();
    nebula.dispose();
    orbit.material.dispose();
    orbit.geometry.dispose();
    land.material.map?.dispose();
    haze.dispose();
    halo.material.dispose();
    land.geometry.dispose();
    land.material.dispose();
    renderer.dispose();
  }
  try {
    // Match the canvas and depth buffer before an asynchronous device request can span a relayout.
    resize(event);
    await renderer.init();
    // Three r187 can reuse a stage after releasing its GPU module between compileAsync and the
    // first render pass. The stage still has its WGSL.
    const backend = renderer.backend as unknown as {
      createRenderPipeline: (
        object: { pipeline: { vertexProgram: unknown; fragmentProgram: unknown } },
        promises: unknown,
      ) => unknown;
      get: (program: unknown) => { module?: unknown } | undefined;
      createProgram: (program: unknown) => void;
    };
    const createPipeline = backend.createRenderPipeline;
    backend.createRenderPipeline = function (object, promises) {
      const { vertexProgram, fragmentProgram } = object.pipeline;
      if (!this.get(vertexProgram)?.module) this.createProgram(vertexProgram);
      if (!this.get(fragmentProgram)?.module) this.createProgram(fragmentProgram);
      return createPipeline.call(this, object, promises);
    };
    draw();
    await renderer.compileAsync(scene,camera);
    if (!event.signal.aborted) frame = requestAnimationFrame(animate);
  } catch (error) {
    dispose();
    throw error;
  }
  return { resize, dispose, point:(x:number,y:number) => [(x-cx)/radius,(cy-y)/radius] as const };
}
