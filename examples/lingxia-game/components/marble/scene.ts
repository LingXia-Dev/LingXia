/// <reference lib="webworker" />
import * as T from 'three/webgpu';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import type { CanvasContextEvent, CanvasResizeEvent } from '@lingxia/view';
import { gravity, rails, step, type World } from './world.ts';

const cream = 0xfff5d9, pink = 0xff507e, mint = 0x27dbbf, gold = 0xffb622;
const colors = [pink, mint, gold, 0x9073ff, 0x38c5fe];

// One draw per shape.
function batch(scene: T.Scene, geometry: T.BufferGeometry, count: number, gloss: boolean) {
  const material = gloss
    ? new T.MeshPhongMaterial({ shininess: 58, specular: 0x777777 })
    : new T.MeshBasicMaterial();
  const mesh = new T.InstancedMesh(geometry, material, count);
  mesh.frustumCulled = false;
  scene.add(mesh);
  const pose = new T.Object3D(), tint = new T.Color();
  mesh.count = 0;
  return {
    mesh,
    add(x: number, y: number, z: number, w: number, h: number, depth: number, color: number, angle = 0, tilt = 0) {
      pose.position.set(x, 540 - y, z);
      pose.rotation.set(0, tilt, -angle);
      pose.scale.set(w, h, depth);
      pose.updateMatrix();
      mesh.setMatrixAt(mesh.count, pose.matrix);
      mesh.setColorAt(mesh.count++, tint.setHex(color));
    },
    finish() {
      mesh.instanceMatrix.needsUpdate = true;
      if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    },
    dispose() { mesh.dispose(); geometry.dispose(); material.dispose(); },
  };
}

function starShape() {
  const shape = new T.Shape();
  for (let i = 0; i < 10; i++) {
    const a = i * Math.PI / 5, r = i % 2 ? 0.48 : 1;
    const x = Math.sin(a) * r, y = Math.cos(a) * r;
    if (!i) shape.moveTo(x, y);
    else shape.lineTo(x, y);
  }
  shape.closePath();
  return new T.ExtrudeGeometry(shape, { depth: 0.18, bevelSize: 0.09, bevelThickness: 0.1, bevelSegments: 2 });
}

export async function openBoard(event: CanvasContextEvent, world: World, changed: () => void) {
  const scene = new T.Scene();
  scene.background = new T.Color(0x182549);
  const renderer = new T.WebGPURenderer({ canvas: event.canvas as unknown as OffscreenCanvas, antialias: true });
  const camera = new T.OrthographicCamera(0, 360, 540, 0, 1, 1300);
  camera.position.z = 700;
  const light = new T.DirectionalLight(0xfff8ef, 2.05);
  light.position.set(-260, 490, 650);
  scene.add(light, new T.HemisphereLight(0xffffff, 0xe3d6ff, 1.7));
  const spheres = batch(scene, new T.SphereGeometry(1, 22, 16), 100, true);
  const boxes = batch(scene, new RoundedBoxGeometry(1, 1, 1, 2, 0.2), 64, true);
  const rings = batch(scene, new T.TorusGeometry(1, 0.085, 8, 48), 18, true);
  const stars = batch(scene, starShape(), 12, true);
  const dots = batch(scene, new T.CircleGeometry(1, 20), 196, false);
  const batches = [spheres, boxes, rings, stars, dots];
  const orb = spheres.add, box = boxes.add, ring = rings.add, dot = dots.add;
  const shade = 0x192644;
  const disk = (x: number, y: number, z: number, r: number, c: number) => dot(x,y,z,r,r,1,c);
  function bar([x,y,u,v]: number[], color: number) {
    box((x+u)/2, (y+v)/2, 10, Math.hypot(u-x,v-y)+9, 16, 12, color, Math.atan2(v-y,u-x));
    orb(x,y,18,6,6,3,cream);
  }
  function draw() {
    for (const b of batches) b.mesh.count = 0;
    const { time, x, y } = world;
    box(180,270,-18,360,540,18,0x35acc5);
    box(180,270,-8,342,522,14,0x29446b);
    for (let i=0; i<9; i++) for (let j=0; j<13; j++)
      disk(36+i*36, 48+j*37, 0, 1.6, 0x47618c);
    for (const side of [10,350]) {
      box(side,270,4,11,470,9,mint);
      for (const y of [50,490]) orb(side,y,10,5,5,3,gold);
    }
    for (let i=0; i<13; i++) {
      const k = Math.max(0, Math.min(1, (1.6-world.finale)*12-i));
      const tilt = world.finale > 0.12 ? k*1.32 : 0;
      box(54+i*21+Math.sin(tilt)*8,56,13,13,37,22,colors[i%5],0,tilt);
    }
    for (const [i,b] of world.bumpers.entries()) {
      const r = b.r*(1+0.14*b.pulse);
      disk(b.x+2,b.y+6,1,r+5,shade);
      ring(b.x,b.y,8,r,r,22,b.lit ? 0xffea64 : cream);
      orb(b.x,b.y,12,r*0.88,r*0.88,11,colors[i]);
      stars.add(b.x,b.y,25,11,11,5,b.lit ? gold : cream,0.15*Math.sin(time+i));
      if (b.pulse>0.05) ring(b.x,b.y,5,r+9,r+9,10,0xffe560);
    }
    for (const rail of rails) bar(rail,gold);
    for (const side of [1,-1]) bar(world.flipper(side),side === 1 ? pink : mint);
    if (world.phase === 'ready') {
      for (let i=0;i<6;i++) box(180,y+14+i*(516-y-14)/6,5,22,3,4,cream,i%2 ? 0.17 : -0.17);
      box(180,516,8,46,12,9,pink);
    }
    if (world.drag) for (let i=1;i<=13;i++) {
      const t = i*0.023, px = x+world.vx*t, py = y+world.vy*t+gravity*t*t/2;
      if (px<15 || px>345 || py<15) break;
      disk(px,py,46,3.7-i*0.14,cream);
    }
    if (world.phase !== 'settling' && world.phase !== 'over') {
      orb(x,y,53,11,11,11,0xb6ecff);
      ring(x,y,53,10,10,8,cream);
      disk(x-4,y-4,65,3,0xffffff);
    }
    for (const p of world.particles.slice(-60)) disk(p.x,p.y,92,5*p.life,p.color);
    for (const b of batches) b.finish();
  }

  let ratio = 1, dx = 0, dy = 0;
  function resize({ width, height, scale }: Pick<CanvasResizeEvent,'width'|'height'|'scale'>) {
    if (!width || !height) return;
    renderer.setDrawingBufferSize(width,height,scale);
    ratio = Math.min(width/360,height/540);
    dx = (width/ratio-360)/2; dy = (height/ratio-540)/2;
    Object.assign(camera, { left: -dx, right: 360+dx, top: 540+dy, bottom: -dy });
    camera.updateProjectionMatrix();
  }
  let frame = 0, last = 0, debt = 0;
  function animate(now: number) {
    if (event.signal.aborted) return;
    debt += last ? Math.min((now-last)/1000, 0.075) : 0;
    last = now;
    while (debt >= step) { world.tick(); debt -= step; }
    changed();
    draw();
    renderer.render(scene,camera);
    frame = requestAnimationFrame(animate);
  }
  function dispose() {
    cancelAnimationFrame(frame);
    for (const b of batches) b.dispose();
    renderer.dispose();
  }
  try {
    // Match the canvas and depth buffer before an asynchronous device request can span a relayout.
    resize(event);
    await renderer.init();
    draw();
    await renderer.compileAsync(scene,camera);
    if (!event.signal.aborted) frame = requestAnimationFrame(animate);
  } catch (error) {
    dispose();
    throw error;
  }
  return { resize, dispose, point: (x: number, y: number) => ({ x: x/ratio-dx, y: y/ratio-dy }) };
}
