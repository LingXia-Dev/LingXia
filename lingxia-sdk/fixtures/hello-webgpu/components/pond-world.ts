// Pond simulation state, kept in a page ref so it outlives any single WebGPU context.
export const KOI = 7;

export interface Fish {
  x: number;
  y: number;
  heading: number;
  speed: number;
  wander: number;
  dash: number;
  size: number;
}
export interface Ripple { x: number; y: number; age: number }
export interface Food { x: number; y: number }

export class World {
  fish: Fish[] = [];
  ripples: Ripple[] = [];
  food: Food[] = [];
  width = 0;
  height = 0;
  eaten = 0;
  taps = 0;
  startled = 0;

  constructor(private onChange: () => void) {}

  /** Sets the pond size in px; places the koi deterministically on the first layout. */
  resize(width: number, height: number) {
    const first = this.width === 0;
    this.width = width;
    this.height = height;
    if (!first) return;
    // Spread koi across the pond with one near the centre so initial frames and tests are steady.
    const spots: [number, number, number, number][] = [
      [0.50, 0.55, 0.2, 0.52],
      [0.28, 0.38, 1.1, 0.45],
      [0.72, 0.42, 2.4, 0.48],
      [0.36, 0.68, -0.7, 0.42],
      [0.66, 0.72, -2.1, 0.50],
      [0.22, 0.62, 0.5, 0.40],
      [0.78, 0.60, 2.9, 0.44],
    ];
    for (let k = 0; k < KOI; k++) {
      const [fx, fy, heading, size] = spots[k];
      this.fish.push({
        x: fx * width,
        y: fy * height,
        heading,
        speed: 18 + (k % 3) * 4,
        wander: k * 1.3,
        dash: 0,
        size,
      });
    }
  }

  /** Drops food on the water at `(x, y)`. */
  drop(x: number, y: number) {
    this.taps += 1;
    this.ripples.push({ x, y, age: 0 });
    this.food.push({ x, y });
    this.onChange();
  }

  /** A koi tapped at `(x, y)` darts away from the tap. */
  startle(fish: Fish, x: number, y: number) {
    this.taps += 1;
    this.startled += 1;
    fish.heading = Math.atan2(fish.y - y, fish.x - x);
    fish.dash = 0.7;
    this.ripples.push({ x: fish.x, y: fish.y, age: 0 });
    this.onChange();
  }

  /** Advances the pond by `dt` seconds. */
  step(dt: number) {
    for (const ripple of this.ripples) ripple.age += dt;
    this.ripples = this.ripples.filter(ripple => ripple.age <= 2);
    for (const fish of this.fish) {
      fish.dash = Math.max(0, fish.dash - dt);
      const target = fish.dash > 0 ? null : this.nearestFood(fish.x, fish.y);
      let turn = 0;
      if (target) {
        const want = Math.atan2(target.y - fish.y, target.x - fish.x);
        turn = Math.atan2(Math.sin(want - fish.heading), Math.cos(want - fish.heading)) * 2.6;
      } else if (fish.dash === 0) {
        fish.wander += dt;
        turn = Math.sin(fish.wander * 0.7) * 0.6;
        const margin = 24;
        if (fish.x < margin || fish.x > this.width - margin || fish.y < margin || fish.y > this.height - margin) {
          const home = Math.atan2(this.height / 2 - fish.y, this.width / 2 - fish.x);
          turn = Math.atan2(Math.sin(home - fish.heading), Math.cos(home - fish.heading)) * 1.5;
        }
      }
      fish.heading += turn * dt;
      const speed = fish.speed * (fish.dash > 0 ? 5 : target ? 2.2 : 1);
      fish.x += Math.cos(fish.heading) * speed * dt;
      fish.y += Math.sin(fish.heading) * speed * dt;
      if (target && Math.hypot(target.x - fish.x, target.y - fish.y) < 12) {
        this.food = this.food.filter(each => each !== target);
        this.eaten += 1;
        this.onChange();
      }
    }
  }

  private nearestFood(x: number, y: number): Food | null {
    let best: Food | null = null;
    for (const food of this.food) {
      if (!best || Math.hypot(food.x - x, food.y - y) < Math.hypot(best.x - x, best.y - y)) best = food;
    }
    return best;
  }
}
