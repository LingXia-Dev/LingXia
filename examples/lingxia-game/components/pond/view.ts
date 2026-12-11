// Pond's view: PixiJS 8 on WebGPU, drawing the page's `World`. The stage is in px, drawn at the
// device scale through Pixi's `resolution`; the page owns input, the round's HUD and its sound.
import {
  Assets, Container, DOMAdapter, EventBoundary, extensions, FederatedContainer, Graphics, Sprite, Text, Texture, WebGPURenderer,
  type Adapter,
} from 'pixi.js';
// View code has no `eval`: Pixi's shader and uniform code generation without it.
import 'pixi.js/unsafe-eval';
import type { CanvasContextEvent, CanvasResizeEvent } from '@lingxia/view';
import { SINK, type Fish, type Food, type World } from './world';

// Only what a WebGPU renderer, Text and Assets read. Pixi's own adapters and `Application` would pull
// in xmldom and the WebGL and Canvas renderers.
const adapter: Pick<Adapter, 'createCanvas' | 'getCanvasRenderingContext2D' | 'getNavigator' | 'getFontFaceSet' | 'fetch' | 'getBaseUrl'> = {
  createCanvas: (width, height) => new OffscreenCanvas(width ?? 0, height ?? 0) as never,
  // Text measuring reads its prototype for letter-spacing support.
  getCanvasRenderingContext2D: () => OffscreenCanvasRenderingContext2D as never,
  getNavigator: () => navigator,
  getFontFaceSet: () => null,
  fetch: (url, options) => fetch(url, options),
  getBaseUrl: () => globalThis.location?.href ?? '',
};
DOMAdapter.set(adapter as Adapter);
Assets.setPreferences({ preferWorkers: false });
// Pixi's worker setup leaves out the event mixin that EventBoundary hit-testing reads.
extensions.mixin(Container, FederatedContainer);

const WATER = { day: 0x2f8ea3, night: 0x0e3a4a };
const PAD = { day: [0x5fae74, 0x4a9160], night: [0x4f9d69, 0x3f8458] } as const;
const SHADOW = 0x05202a;
/** Floating "+n" labels kept for reuse. */
const POPS = 6;

interface Pop { text: Text; age: number }
/** The page's appearance, read each frame. */
export interface Look { readonly current: { night: boolean } }

export class PondView {
  private fish = new Map<Fish, Sprite>();
  private food = new Map<Food, Graphics>();
  private rings = new Graphics();
  private pads = new Graphics();
  private dots = new Container();
  private below = new Container();
  private stage = new Container();
  private raf = 0;
  private perf = { frames: 0, js: 0, worst: 0, since: performance.now() };
  private score: Text;
  private pops: Pop[] = [];
  private boundary: EventBoundary;
  private night: boolean;

  /** The koi texture first, then Pixi on the context: nothing waits on a half-made renderer. */
  static async open({ canvas, width, height, scale }: CanvasContextEvent, world: World, look: Look) {
    // Assets keeps the texture for the next context.
    const koi = await Assets.load<Texture>('public/images/koi.png');
    const renderer = new WebGPURenderer();
    await renderer.init({
      canvas: canvas as never, width, height, resolution: scale, background: look.current.night ? WATER.night : WATER.day,
    });
    return new PondView(renderer, koi, world, look);
  }

  private constructor(private renderer: WebGPURenderer, private koi: Texture, private world: World, private look: Look) {
    // The appearance may have changed while Pixi started.
    this.night = look.current.night;
    renderer.background.color = this.night ? WATER.night : WATER.day;
    this.boundary = new EventBoundary(this.stage);
    this.score = new Text({
      text: '0',
      style: {
        fontFamily: ['Fredoka', 'sans-serif'], fontWeight: '600', fontSize: 64, fill: 0xffffff, padding: 8,
        dropShadow: { color: SHADOW, alpha: 0.55, blur: 6, distance: 3, angle: Math.PI / 2 },
      },
    });
    this.score.anchor.set(0.5, 0);
    this.score.eventMode = 'none';
    for (let k = 0; k < POPS; k++) {
      const text = new Text({
        text: '+1',
        style: { fontFamily: ['Fredoka', 'sans-serif'], fontWeight: '600', fontSize: 30, fill: 0xffe08a, padding: 4,
          stroke: { color: SHADOW, width: 4, join: 'round' },
          dropShadow: { color: SHADOW, alpha: 0.6, blur: 3, distance: 1, angle: Math.PI / 2 } },
      });
      text.anchor.set(0.5);
      text.visible = false;
      text.eventMode = 'none';
      this.pops.push({ text, age: Infinity });
    }
    this.stage.addChild(this.rings, this.dots, this.below, this.pads, ...this.pops.map(pop => pop.text), this.score);
    this.resize({ width: renderer.screen.width, height: renderer.screen.height, scale: renderer.resolution });
    this.frame(0);
    this.tick(performance.now());
  }

  /** One frame per requestAnimationFrame, which waits while the page is hidden. */
  private tick(last: number) {
    this.raf = requestAnimationFrame(now => {
      const start = performance.now();
      this.frame(Math.min(now - last, 100) / 1000);
      this.renderer.render(this.stage);
      this.measure(performance.now() - start);
      this.tick(now);
    });
  }

  /** Logs fps and frame JS (the game step and Pixi's render) every 5 s: `lxdev logs --grep perf`. */
  private measure(js: number) {
    const perf = this.perf, now = performance.now();
    perf.frames += 1;
    perf.js += js;
    perf.worst = Math.max(perf.worst, js);
    if (now - perf.since < 5000) return;
    const fps = perf.frames / ((now - perf.since) / 1000);
    console.log(`[perf] pond ${fps.toFixed(1)} fps, frame js ${(perf.js / perf.frames).toFixed(2)} ms (worst ${perf.worst.toFixed(1)})`);
    Object.assign(perf, { frames: 0, js: 0, worst: 0, since: now });
  }

  /** The canvas's box in px and its device scale. */
  resize({ width, height, scale }: Pick<CanvasResizeEvent, 'width' | 'height' | 'scale'>) {
    this.renderer.resize(width, height, scale);
    this.world.resize(width, height);
    this.drawPads();
    this.score.x = width / 2;
  }

  /** The score's top in px: below the host's capsule. */
  placeScore(top: number) {
    this.score.y = top;
  }

  /** The koi at `x`, `y` in px, if one is there. */
  fishAt(x: number, y: number): Fish | null {
    const hit = this.boundary.hitTest(x, y);
    for (const [fish, sprite] of this.fish) if (sprite === hit) return fish;
    return null;
  }

  /** A "+n" rising from where a pellet was eaten. */
  pop(x: number, y: number, points: number) {
    const pop = this.pops.reduce((oldest, each) => (each.age > oldest.age ? each : oldest));
    pop.age = 0;
    // The same string draws nothing new; a new one redraws its canvas once.
    const label = `+${points}`;
    if (pop.text.text !== label) pop.text.text = label;
    // Above the koi that ate, rising from there.
    pop.text.position.set(x, y - 22);
    pop.text.visible = true;
  }

  dispose() {
    // Texts first, with their canvas textures: the stage's teardown would destroy them again.
    this.score.destroy(true);
    for (const pop of this.pops) pop.text.destroy(true);
    // The koi texture belongs to Assets, which keeps it for the next context.
    cancelAnimationFrame(this.raf);
    this.stage.destroy({ children: true, texture: false, textureSource: false });
    this.renderer.destroy(false);
  }

  private frame(dt: number) {
    const world = this.world;
    if (dt > 0) world.step(dt);
    if (this.look.current.night !== this.night) {
      this.night = this.look.current.night;
      this.renderer.background.color = this.night ? WATER.night : WATER.day;
      this.drawPads();
    }
    const score = String(world.score);
    if (this.score.text !== score) this.score.text = score;
    this.score.alpha = world.phase === 'playing' ? 1 : 0;
    for (const fish of world.fish) {
      let sprite = this.fish.get(fish);
      if (!sprite) {
        sprite = new Sprite(this.koi);
        sprite.anchor.set(0.55, 0.5);
        sprite.scale.set(fish.size);
        sprite.alpha = 0.95;
        // Only interactive containers are hit.
        sprite.eventMode = 'static';
        this.below.addChild(sprite);
        this.fish.set(fish, sprite);
      }
      sprite.position.set(fish.x, fish.y);
      sprite.rotation = fish.heading;
    }
    this.syncFood();
    for (const pop of this.pops) {
      if (!pop.text.visible) continue;
      pop.age += dt;
      pop.text.y -= dt * 40;
      // Opaque while it rises, so a fish under it never shows through; fades out at the end.
      pop.text.alpha = Math.max(0, Math.min(1, (0.9 - pop.age) / 0.25));
      if (pop.age >= 0.9) pop.text.visible = false;
    }
    const rings = this.rings.clear();
    for (const ripple of world.ripples) {
      const t = ripple.age / 1.6;
      for (const lag of [0, 0.22]) {
        const k = t - lag;
        if (k > 0 && k < 1) rings.circle(ripple.x, ripple.y, 5 + k * 50).stroke({ color: 0xd8f3ff, width: 1.5, alpha: (1 - k) * 0.7 });
      }
    }
  }

  private syncFood() {
    const food = new Set(this.world.food);
    for (const [each, dot] of this.food) {
      if (food.has(each)) continue;
      dot.destroy();
      this.food.delete(each);
    }
    for (const each of this.world.food) {
      let dot = this.food.get(each);
      if (!dot) {
        dot = new Graphics().circle(0, 0, 4).fill({ color: 0xf2d57e }).circle(-1.2, -1.2, 1.4).fill({ color: 0xfff4c8 });
        this.dots.addChild(dot);
        this.food.set(each, dot);
      }
      // The last 1.5 s it sinks: smaller and fainter.
      const sinking = Math.max(0, (each.age - (SINK - 1.5)) / 1.5);
      dot.position.set(each.x, each.y);
      dot.alpha = 1 - sinking * 0.85;
      dot.scale.set(1 - sinking * 0.5);
    }
  }

  private drawPads() {
    const { width, height } = this.world;
    const [leaf, vein] = this.night ? PAD.night : PAD.day;
    const pads = this.pads.clear();
    const unit = Math.min(width, height);
    const spots: [number, number, number][] = [[0.16, 0.26, 0.10], [0.84, 0.32, 0.09], [0.24, 0.80, 0.12], [0.78, 0.86, 0.08]];
    for (const [fx, fy, fr] of spots) {
      const [x, y, r] = [fx * width, fy * height, fr * unit];
      // A pad with a notch, its veins a shade darker.
      pads.moveTo(x, y).arc(x, y, r, 0.22, Math.PI * 2 - 0.04).closePath().fill({ color: leaf });
      for (let k = 0; k < 6; k++) {
        const a = 0.6 + k * 0.95;
        pads.moveTo(x, y).lineTo(x + Math.cos(a) * r * 0.85, y + Math.sin(a) * r * 0.85);
      }
      pads.stroke({ color: vein, width: Math.max(1, r * 0.04) });
    }
    pads.circle(0.25 * width, 0.76 * height, unit * 0.03).fill({ color: 0xf4a6c0 });
  }
}
