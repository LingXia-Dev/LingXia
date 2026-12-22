// Pond's rules, without a renderer: a timed round of feeding koi. It lives in the page's `useRef`,
// so a lost device rebuilds only the Pixi view. Positions are px on the canvas; time is pond time.

export const KOI = 7;
/** Seconds in a round. */
export const ROUND = 60;
/** Seconds a pellet floats before it sinks, uneaten. */
export const SINK = 6;
/** Pellets on the water at once: a tap past this only ripples. */
export const MAX_FOOD = 6;
/** The streak's cap: a pellet scores the streak, at most this. */
export const MAX_STREAK = 5;

export interface Fish {
  x: number;
  y: number;
  heading: number;
  speed: number;
  wander: number;
  /** Seconds left darting away. */
  dash: number;
  /** Seconds left ignoring food after a startle. */
  spooked: number;
  size: number;
}
export interface Ripple { x: number; y: number; age: number }
export interface Food { x: number; y: number; age: number }

export type Phase = 'ready' | 'playing' | 'over';

/** What the view and the page hear: sounds, and the numbers the HUD shows. */
export interface PondEvents {
  drop(food: Food): void;
  /** `food` eaten, scoring `streak` points. */
  eat(food: Food, streak: number): void;
  sink(): void;
  startle(): void;
  /** Score, streak, whole seconds left or phase changed. */
  change(): void;
}

export class World {
  fish: Fish[] = [];
  ripples: Ripple[] = [];
  food: Food[] = [];
  width = 0;
  height = 0;
  phase: Phase = 'ready';
  score = 0;
  eaten = 0;
  streak = 0;
  bestStreak = 0;
  startled = 0;
  /** Pond seconds left in the round. */
  left = ROUND;

  private events: PondEvents;

  constructor(events: PondEvents) {
    this.events = events;
  }

  /** Whole seconds left, as the HUD shows them. */
  get secondsLeft() {
    return Math.ceil(this.left);
  }

  /** The pond's size in px; the koi are placed on the first. */
  resize(width: number, height: number) {
    const first = this.width === 0;
    this.width = width;
    this.height = height;
    if (!first) {
      for (const fish of this.fish) {
        fish.x = Math.min(fish.x, width);
        fish.y = Math.min(fish.y, height);
      }
      return;
    }
    // Fixed spots, one koi near the centre: first frames and tests are steady.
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
        x: fx * width, y: fy * height, heading, speed: 18 + (k % 3) * 4, wander: k * 1.3, dash: 0, spooked: 0, size,
      });
    }
  }

  /** Starts a round: the first tap of a ready pond, or play again. */
  start() {
    this.phase = 'playing';
    this.score = 0;
    this.eaten = 0;
    this.streak = 0;
    this.bestStreak = 0;
    this.startled = 0;
    this.left = ROUND;
    this.food = [];
    this.events.change();
  }

  /** A tap on open water at `x`, `y`: food, while the round runs and the water has room. */
  drop(x: number, y: number) {
    if (this.phase === 'ready') this.start();
    this.ripples.push({ x, y, age: 0 });
    if (this.phase !== 'playing' || this.food.length >= MAX_FOOD) return;
    const food = { x, y, age: 0 };
    this.food.push(food);
    this.events.drop(food);
  }

  /** A koi tapped at `x`, `y` darts away and ignores food for a while. */
  startle(fish: Fish, x: number, y: number) {
    fish.heading = Math.atan2(fish.y - y, fish.x - x);
    fish.dash = 0.7;
    fish.spooked = 1.6;
    this.startled += 1;
    this.ripples.push({ x: fish.x, y: fish.y, age: 0 });
    this.events.startle();
  }

  /** Advances the pond by `dt` seconds. */
  step(dt: number) {
    for (const ripple of this.ripples) ripple.age += dt;
    this.ripples = this.ripples.filter(ripple => ripple.age <= 2);
    if (this.phase === 'playing') this.tick(dt);
    for (const fish of this.fish) this.swim(fish, dt);
  }

  private tick(dt: number) {
    const shown = this.secondsLeft;
    this.left = Math.max(0, this.left - dt);
    let sank = false;
    for (const food of this.food) food.age += dt;
    this.food = this.food.filter(food => {
      if (food.age < SINK) return true;
      sank = true;
      return false;
    });
    if (sank) {
      this.streak = 0;
      this.events.sink();
    }
    if (this.left === 0) {
      this.phase = 'over';
      this.food = [];
    }
    if (sank || this.left === 0 || this.secondsLeft !== shown) this.events.change();
  }

  private swim(fish: Fish, dt: number) {
    fish.dash = Math.max(0, fish.dash - dt);
    fish.spooked = Math.max(0, fish.spooked - dt);
    const target = fish.spooked > 0 ? null : this.nearestFood(fish.x, fish.y);
    let turn = 0;
    if (target) {
      const want = Math.atan2(target.y - fish.y, target.x - fish.x);
      turn = Math.atan2(Math.sin(want - fish.heading), Math.cos(want - fish.heading)) * 2.6;
    } else if (fish.dash === 0) {
      fish.wander += dt;
      turn = Math.sin(fish.wander * 0.7) * 0.6;
      // Near an edge, steer back toward the middle.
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
    if (target && Math.hypot(target.x - fish.x, target.y - fish.y) < 12 * (0.6 + fish.size)) {
      this.food = this.food.filter(each => each !== target);
      this.eaten += 1;
      this.streak = Math.min(MAX_STREAK, this.streak + 1);
      this.bestStreak = Math.max(this.bestStreak, this.streak);
      this.score += this.streak;
      this.events.eat(target, this.streak);
      this.events.change();
    }
  }

  private nearestFood(x: number, y: number): Food | null {
    let best: Food | null = null;
    let bestDistance = Infinity;
    for (const food of this.food) {
      const distance = Math.hypot(food.x - x, food.y - y);
      if (distance < bestDistance) {
        best = food;
        bestDistance = distance;
      }
    }
    return best;
  }
}
