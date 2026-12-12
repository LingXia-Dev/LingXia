export type Point = { x: number; y: number };
export type Phase = 'ready' | 'flying' | 'settling' | 'over';
export const step = 1 / 180;
export const gravity = 730;
export const rails = [[18, 362, 87, 427], [342, 362, 273, 427]];
const clamp = (n: number, limit: number) => Math.max(-limit, Math.min(limit, n));

export class World {
  phase: Phase = 'ready';
  score = 0;
  shots = 3;
  time = 0;
  age = 0;
  x = 180;
  y = 449;
  vx = 0;
  vy = 0;
  readonly radius = 11;
  bumpers: (Point & { r: number; pulse: number; lit: boolean })[];
  particles: (Point & { vx: number; vy: number; life: number; color: number })[] = [];
  left = 0;
  right = 0;
  drag?: Point;
  finale = 0;
  note: (pitch: number) => void = () => {};

  constructor() {
    this.bumpers = [[85, 146, 30], [275, 146, 30], [180, 222, 33], [65, 314, 23], [295, 314, 23]].map(([x,y,r]) => ({ x, y, r, pulse: 0, lit: false }));
  }

  launching = false;
  flipper(side: number) {
    const x = side === 1 ? 87 : 273;
    const timer = side === 1 ? this.left : this.right;
    const angle = 0.39 - Math.min(1, timer * 12, (0.21 - timer) * 25) * 0.94;
    return [x, 427, x + side * 76 * Math.cos(angle), 427 + 76 * Math.sin(angle)];
  }

  press(x: number, y: number) {
    if (this.phase === 'ready') {
      this.drag = { x, y };
      this.aim(x, y);
    }
    else if (this.phase === 'flying') {
      if (x < 180) this.left = 0.21;
      else this.right = 0.21;
      this.note(220);
    }
  }

  aim(x: number, y: number) {
    if (!this.drag) return;
    const dx = this.drag.x - x, dy = y - this.drag.y;
    const tap = Math.hypot(dx,dy) < 6;
    this.vx = tap ? clamp((x - 180) * 1.7, 280) : clamp(dx * 5, 510);
    // A dead-centre shot would bounce straight back through the gap between both bats.
    if (Math.abs(this.vx) < 32) this.vx = this.shots % 2 ? 96 : -96;
    this.vy = tap ? -920 : -760 - Math.max(0, clamp(dy * 3, 290));
    this.x = tap ? 180 : 180 - this.vx / 11;
    this.y = tap ? 449 : 449 + Math.max(0, clamp(dy * 0.38, 43));
  }

  release(x: number, y: number) {
    if (!this.drag) return;
    this.aim(x, y);
    this.drag = undefined;
    this.phase = 'flying';
    this.shots--;
    this.launching = true;
    this.note(392);
  }

  cancel() {
    this.drag = undefined;
    if (this.phase === 'ready') {
      this.x = 180; this.y = 449;
      this.vx = this.vy = 0;
    }
  }

  private burst(x: number, y: number, color: number) {
    for (let i = 0; i < 12; i++) {
      const a = i * Math.PI / 6;
      const v = i % 2 ? 85 : 150;
      this.particles.push({ x, y, vx: v * Math.cos(a), vy: v * Math.sin(a), life: 0.55, color });
    }
  }

  private bounce(x: number, y: number, r: number, kick = 0) {
    const d = Math.hypot(this.x - x, this.y - y);
    const overlap = r + this.radius - d;
    if (overlap <= 0 || !d) return false;
    const nx = (this.x - x) / d, ny = (this.y - y) / d;
    this.x += nx * overlap;
    this.y += ny * overlap;
    const speed = nx * this.vx + ny * this.vy;
    if (speed >= 0 && !kick) return false;
    const impulse = Math.max(kick, -speed * 0.87) - speed;
    this.vx += nx * impulse;
    this.vy += ny * impulse;
    return true;
  }

  private segment([x,y,u,v]: number[], flip = false) {
    const dx = u - x, dy = v - y;
    const t = Math.min(1, Math.max(0, ((this.x-x)*dx + (this.y-y)*dy) / (dx*dx + dy*dy)));
    const contactY = y + dy*t;
    const kick = flip && this.y < contactY;
    if (this.bounce(x + dx*t, contactY, 8, kick ? 850 : 0) && kick) this.note(523);
  }

  tick() {
    this.time += step;
    this.finale = Math.max(0, this.finale - step);
    for (const b of this.bumpers) b.pulse *= 0.94;
    for (let i = this.particles.length - 1; i >= 0; i--) {
      const p = this.particles[i];
      p.life -= step;
      if (p.life <= 0) { this.particles.splice(i, 1); continue; }
      p.x += p.vx * step; p.y += p.vy * step; p.vy += 260 * step;
    }
    if (this.phase === 'settling') {
      if ((this.age -= step) > 0) return;
      this.phase = this.shots ? 'ready' : 'over';
      this.cancel();
      return;
    }
    if (this.phase !== 'flying') return;
    this.vy += gravity * step;
    this.x += this.vx * step;
    this.y += this.vy * step;
    const edge = this.radius + 15;
    if (this.x < edge || this.x > 360 - edge) {
      this.x = 180 + clamp(this.x - 180, 180 - edge);
      this.vx *= -0.91;
    }
    if (this.y < edge) { this.y = edge; this.vy = Math.abs(this.vy) * 0.86; }
    if (this.y < 378) this.launching = false;
    if (!this.launching) {
      for (const rail of rails) this.segment(rail);
      for (const side of [1,-1]) {
        const timer = side === 1 ? this.left : this.right;
        this.segment(this.flipper(side), timer > 0.15 && this.vy > 0);
      }
    }
    this.left = Math.max(0, this.left - step);
    this.right = Math.max(0, this.right - step);
    for (const [i,b] of this.bumpers.entries()) {
      if (!this.bounce(b.x, b.y, b.r, 385) || b.pulse > 0.35) continue;
      b.pulse = 1;
      this.note([523, 659, 784, 880, 1047][i]);
      this.burst(b.x, b.y, 0xfff0a0);
      this.score += b.lit ? 10 : 50;
      b.lit = true;
      if (this.bumpers.every(p => p.lit)) {
        this.score += 500; this.finale = 1.6;
        for (const p of this.bumpers) p.lit = false;
      }
    }
    if (this.y > 550) {
      this.phase = 'settling';
      this.age = 0.55;
      this.left = this.right = 0;
    }
  }
}
