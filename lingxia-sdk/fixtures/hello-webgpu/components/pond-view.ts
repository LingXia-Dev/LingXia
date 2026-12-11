// Pond view on PixiJS 8.23 WebGPU: renders koi sprites, lily pads, ripples, food pellets, and a
// Pixi Text label (drawn through 2D OffscreenCanvas) onto a WebGPU canvas.
import {
  Application, Assets, Container, DOMAdapter, EventBoundary, extensions, FederatedContainer,
  Graphics, Sprite, Text, Texture, WebWorkerAdapter,
} from 'pixi.js';
import 'pixi.js/unsafe-eval';
import type { CanvasContextEvent, CanvasResizeEvent } from '@lingxia/view';
import type { Fish, Food, World } from './pond-world';

DOMAdapter.set(WebWorkerAdapter);
Assets.setPreferences({ preferWorkers: false });
// Pixi's worker setup leaves out the event mixin that EventBoundary hit-testing reads.
extensions.mixin(Container, FederatedContainer);

const WATER = 0x0e3a4a;

export class PondView {
  private fish = new Map<Fish, Sprite>();
  private food = new Map<Food, Graphics>();
  private rings = new Graphics();
  private pads = new Graphics();
  private below = new Container();
  private label: Text;
  private boundary: EventBoundary;

  static async open({ canvas, width, height, scale }: CanvasContextEvent, world: World) {
    const koi = await Assets.load<Texture>('public/images/koi.png');
    const app = new Application();
    await app.init({
      canvas,
      preference: 'webgpu',
      width,
      height,
      resolution: scale,
      background: WATER,
    });
    return new PondView(app, koi, world);
  }

  private constructor(private app: Application, private koi: Texture, private world: World) {
    this.boundary = new EventBoundary(app.stage);
    this.label = new Text({
      text: 'POND 0',
      style: {
        fontFamily: 'sans-serif',
        fontWeight: 'bold',
        fontSize: 22,
        fill: 0xffffff,
        padding: 4,
        dropShadow: { color: 0x05202a, alpha: 0.7, blur: 4, distance: 2, angle: Math.PI / 2 },
      },
    });
    this.label.anchor.set(0.5, 0);
    this.label.eventMode = 'none';
    app.stage.addChild(this.rings, this.below, this.pads, this.label);
    this.resize({ width: app.screen.width, height: app.screen.height, scale: app.renderer.resolution });
    this.sync(0);
    app.ticker.add(ticker => this.sync(Math.min(ticker.deltaMS, 100) / 1000));
  }

  resize({ width, height, scale }: Pick<CanvasResizeEvent, 'width' | 'height' | 'scale'>) {
    this.app.renderer.resize(width, height, scale);
    this.world.resize(width, height);
    this.drawPads();
    this.label.x = width / 2;
    this.label.y = 12;
  }

  /** A tap at `(x, y)` in px: hit-tests via Pixi EventBoundary; a koi darts away, water gets food. */
  tap(x: number, y: number) {
    const hit = this.boundary.hitTest(x, y);
    const fish = [...this.fish].find(([, sprite]) => sprite === hit)?.[0];
    if (fish) this.world.startle(fish, x, y);
    else this.world.drop(x, y);
  }

  dispose() {
    this.label.destroy(true);
    this.app.destroy(false, { children: true, texture: false, textureSource: false });
  }

  private sync(dt: number) {
    const world = this.world;
    if (dt > 0) world.step(dt);
    const text = `POND ${world.eaten}`;
    if (this.label.text !== text) this.label.text = text;
    for (const fish of world.fish) {
      let sprite = this.fish.get(fish);
      if (!sprite) {
        sprite = new Sprite(this.koi);
        sprite.anchor.set(0.55, 0.5);
        sprite.scale.set(fish.size);
        sprite.alpha = 0.95;
        sprite.eventMode = 'static';
        this.below.addChild(sprite);
        this.fish.set(fish, sprite);
      }
      sprite.position.set(fish.x, fish.y);
      sprite.rotation = fish.heading;
    }
    const food = new Set(world.food);
    for (const [each, dot] of this.food) {
      if (!food.has(each)) {
        dot.destroy();
        this.food.delete(each);
      }
    }
    for (const each of world.food) {
      if (this.food.has(each)) continue;
      const dot = new Graphics().circle(0, 0, 3.5).fill({ color: 0xf2d57e });
      dot.position.set(each.x, each.y);
      this.app.stage.addChildAt(dot, 1);
      this.food.set(each, dot);
    }
    const rings = this.rings.clear();
    for (const ripple of world.ripples) {
      const t = ripple.age / 1.6;
      for (const lag of [0, 0.22]) {
        const k = t - lag;
        if (k > 0 && k < 1) {
          rings.circle(ripple.x, ripple.y, 5 + k * 50).stroke({ color: 0xd8f3ff, width: 1.5, alpha: (1 - k) * 0.7 });
        }
      }
    }
  }

  private drawPads() {
    const { width, height } = this.world;
    const pads = this.pads.clear();
    const unit = Math.min(width, height);
    const spots: [number, number, number][] = [
      [0.16, 0.24, 0.10],
      [0.84, 0.30, 0.09],
      [0.24, 0.80, 0.12],
      [0.78, 0.84, 0.08],
    ];
    for (const [fx, fy, fr] of spots) {
      const [x, y, r] = [fx * width, fy * height, fr * unit];
      pads.moveTo(x, y).arc(x, y, r, 0.35, Math.PI * 2 - 0.05).closePath().fill({ color: 0x4f9d69 });
      for (let k = 0; k < 6; k++) {
        const a = 0.6 + k * 0.95;
        pads.moveTo(x, y).lineTo(x + Math.cos(a) * r * 0.85, y + Math.sin(a) * r * 0.85);
      }
      pads.stroke({ color: 0x3f8458, width: Math.max(1, r * 0.04) });
    }
    pads.circle(0.25 * width, 0.76 * height, unit * 0.03).fill({ color: 0xf4a6c0 });
  }
}
