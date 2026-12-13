import { Quaternion, Vector3 } from 'three/webgpu';

export const capacity = 64;
export const rainRadius = 0.47;
export type Tree = { normal: Vector3; growth: number; kind: number };
export type Cue = 'plant' | 'water' | 'ocean' | 'crowded' | 'rabbit' | 'full' | 'grow';
type Drag = { x: number; y: number; moved: boolean; cloud: boolean; rotation: Quaternion };
const axis = new Vector3();
const clamp = (x: number, limit: number) => Math.max(-limit, Math.min(x, limit));

// A continuous field on the sphere keeps coastlines seamless across both poles.
export function elevation({ x, y, z }: Vector3) {
  return 0.52 * Math.cos(5*x + 1.6*y - z) + 0.36 * Math.sin(5*y + 3*z)
    + 0.28 * Math.cos(6*z - 2*x + 3*y) + 0.15 * Math.sin(11*x + 9*y + 5*z)
    + 0.09 * Math.cos(17*y - 8*x + z) + 0.13;
}

export function ground(p: Vector3) {
  return 1 + Math.max(0, Math.min(0.066, elevation(p) * 0.083));
}

export const mill = new Vector3(-0.32, 0.90, 0.30).normalize();

export const cottage = new Vector3(-0.80,0.04,0.60).normalize();
export const peaks = [
  new Vector3(0.96,0.28,0.15), new Vector3(0.26,-0.96,0.10), new Vector3(-0.53,0.18,-0.83),
].map(p => p.normalize());

export class Planet {
  rotation = new Quaternion();
  trees: Tree[] = [];
  time = 0;
  night = false;
  cloud = { x: 0.58, y: 1.22 };
  rain = 0;
  drag?: Drag;
  cue: (name: Cue) => void = () => {};
  save: (forest: string) => void = () => {};
  private speed = 0;
  private rainTarget = new Vector3();
  private local = new Vector3();

  constructor(saved = '') {
    if (saved) {
      try {
        const rows = JSON.parse(saved);
        if (!Array.isArray(rows)) return;
        for (const row of rows.slice(0, capacity)) {
          if (!Array.isArray(row) || row.length !== 5 || !row.every(Number.isFinite)) continue;
          const [x,y,z,growth,kind] = row;
          if (growth < 0 || growth > 1 || ![0,1,2].includes(kind)) continue;
          const normal = new Vector3(x,y,z).normalize();
          if (this.available(normal)) this.trees.push({ normal, growth, kind });
        }
      } catch { /* A damaged save leaves a playable empty planet. */ }
    }
  }

  get grown() { return this.trees.filter(tree => tree.growth === 1).length; }
  get animals() { return Math.min(6, Math.floor(this.grown / 3)); }

  snapshot() {
    return JSON.stringify(this.trees.map(t => [...t.normal.toArray(), t.growth, t.kind]));
  }

  private available(p: Vector3) {
    return p.lengthSq() > 0.99 && elevation(p) > 0.095 && p.distanceTo(mill) > 0.225 && p.distanceTo(cottage) > 0.18 &&
      peaks.every(m => p.distanceToSquared(m) > 0.045) && this.trees.every(t => t.normal.distanceToSquared(p) > 0.0256);
  }

  private surface(x: number, y: number) {
    const z = Math.sqrt(Math.max(0, 1-x*x-y*y));
    return new Vector3(x,y,z).normalize().applyQuaternion(this.rotation.clone().invert());
  }

  plant(x: number, y: number) {
    if (this.trees.length >= capacity) { this.cue('full'); return; }
    const p = this.surface(x,y);
    if (x*x + y*y > 1 || elevation(p) <= 0.095) { this.cue('ocean'); return; }
    if (!this.available(p)) { this.cue('crowded'); return; }
    this.trees.push({ normal: p, kind: this.trees.length % 3, growth: 0 });
    this.cue('plant');
    this.save(this.snapshot());
  }

  // Find an open patch on the visible hemisphere for the single-tap control.
  sow() {
    for (let i=0; i<100; i++) {
      const r = 0.092 * Math.sqrt(i);
      const x = r * Math.cos(i * 2.4), y = r * Math.sin(i * 2.4);
      if (this.available(this.surface(x,y))) { this.plant(x,y); return; }
    }
    this.cue(this.trees.length === capacity ? 'full' : 'crowded');
  }

  water() {
    const tree = this.trees.find(t => t.growth < 1);
    if (tree) {
      const p = tree.normal.clone().applyQuaternion(this.rotation);
      if (p.z < 0.5) {
        this.rotation.premultiply(new Quaternion().setFromUnitVectors(p, new Vector3(0,0,1)));
        this.speed = 0;
        p.set(0,0,1);
      }
      this.cloud.x = p.x;
      this.cloud.y = p.y + 0.37;
    }
    this.rain = 1.65;
    this.cue('water');
  }

  press(x: number, y: number) {
    this.speed = 0;
    const cloud = Math.abs(x-this.cloud.x) < 0.36 && Math.abs(y-this.cloud.y) < 0.21;
    this.drag = { x, y, cloud, moved: false, rotation: this.rotation.clone() };
    if (cloud) this.rain = 1.65;
  }

  move(x: number, y: number) {
    const d = this.drag;
    if (!d) return;
    const dx = x-d.x, dy = y-d.y, distance = Math.hypot(dx,dy);
    if (distance < 0.035 && !d.moved) return;
    d.moved = true;
    if (d.cloud) {
      this.cloud.x = clamp(x, 1.05);
      this.cloud.y = Math.max(-0.68, Math.min(1.24,y));
      this.rain = 1.65;
    } else {
      axis.set(-dy,dx,0).normalize();
      this.rotation.setFromAxisAngle(axis,distance*1.35).multiply(d.rotation).normalize();
    }
  }

  release(x: number, y: number) {
    const d = this.drag;
    if (!d) return;
    this.move(x,y);
    this.drag = undefined;
    if (d.cloud) {
      if (!d.moved) this.water();
      else this.cue('water');
    } else if (!d.moved) this.plant(x,y);
    else this.speed = clamp((x-d.x)*0.55,0.55);
  }

  cancel() {
    this.drag = undefined;
    this.speed = 0;
  }

  tick(dt: number) {
    this.time += dt;
    if (!this.drag && Math.abs(this.speed) > 0.001) {
      this.rotation.premultiply(new Quaternion().setFromAxisAngle(axis.set(0,1,0),this.speed*dt));
      this.speed *= Math.exp(-3*dt);
    }
    this.rain = Math.max(0,this.rain-dt);
    if (!this.drag?.cloud && !this.rain) {
      const k = 1-Math.exp(-4*dt);
      this.cloud.x += (0.58 + 0.1*Math.sin(this.time*0.6) - this.cloud.x)*k;
      this.cloud.y += (1.22 + 0.025*Math.cos(this.time*1.5) - this.cloud.y)*k;
    }
    this.rainTarget.set(this.cloud.x,this.cloud.y-0.37,0);
    let changed = false;
    const before = this.animals;
    for (const tree of this.trees) {
      if (tree.growth >= 1) continue;
      const p = this.local.copy(tree.normal).applyQuaternion(this.rotation);
      const wet = this.rain && p.z > 0 && Math.hypot(p.x-this.rainTarget.x,p.y-this.rainTarget.y) < rainRadius;
      tree.growth = Math.min(1,tree.growth + dt * (wet ? 1.35 : 1/24));
      if (tree.growth === 1) changed = true;
    }
    if (changed) {
      this.cue(this.animals > before ? 'rabbit' : 'grow');
      this.save(this.snapshot());
    }
  }
}
