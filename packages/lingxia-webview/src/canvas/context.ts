import type { CanvasContext, CanvasMatrix } from "../generated/canvas.js";

/** What the context wrapper needs from the canvas it draws on. */
export interface ContextHost {
  /** A colour as the browser takes it, or `undefined` for one it refuses. */
  color(value: string): string | undefined;
  /** The loaded image for `src`, or `undefined` while it loads (the canvas repaints after). */
  image(src: string): CanvasImageSource | undefined;
  /** Backing pixels per point. */
  scale(): number;
  /** Clears the canvas and every setting, as the standard `reset()` does. */
  reset(): void;
}

type Raw = CanvasRenderingContext2D & Record<string | symbol, unknown>;
type Matrix = Partial<CanvasMatrix> | undefined;

const COLOR_KEYS = new Set(["fillStyle", "strokeStyle", "shadowColor"]);
const TAU = Math.PI * 2;

class Gradient {
  constructor(
    readonly raw: CanvasGradient,
    private readonly host: ContextHost,
  ) {}
  addColorStop(offset: number, color: string): void {
    // A colour the browser refuses goes through as written, so it throws the web's SyntaxError.
    this.raw.addColorStop(offset, (typeof color === "string" && this.host.color(color)) || color);
  }
}

class Pattern {
  constructor(readonly raw: CanvasPattern | null) {}
  setTransform(matrix?: Matrix): void {
    this.raw?.setTransform(matrix ? toInit(matrix, 1) : undefined);
  }
}

function toInit(m: NonNullable<Matrix>, scale: number): DOMMatrix2DInit {
  return {
    a: (m.a ?? m.m11 ?? 1) * scale,
    b: (m.b ?? m.m12 ?? 0) * scale,
    c: (m.c ?? m.m21 ?? 0) * scale,
    d: (m.d ?? m.m22 ?? 1) * scale,
    e: (m.e ?? m.m41 ?? 0) * scale,
    f: (m.f ?? m.m42 ?? 0) * scale,
  };
}

/**
 * The View's `CanvasContext` over a browser 2D context: points instead of backing pixels, the
 * View's colours, `drawImage(src)`, and `points`/`rects`/`lines`. Everything else is the browser's.
 */
export function wrapContext(raw: CanvasRenderingContext2D, host: ContextHost): { ctx: CanvasContext; begin(): void } {
  const target = raw as Raw;
  let authored: Record<string, unknown> = {};
  const stack: Record<string, unknown>[] = [];
  const bound = new Map<string | symbol, unknown>();

  const setColor = (key: string, value: unknown) => {
    if (value instanceof Gradient || value instanceof Pattern) {
      target[key] = value.raw ?? "rgba(0,0,0,0)";
    } else if (typeof value === "string") {
      const resolved = host.color(value);
      if (resolved === undefined) return;
      target[key] = resolved;
    } else {
      target[key] = value;
    }
    authored[key] = value;
  };

  const point = (args: unknown[], at: number) => {
    const s = host.scale();
    const out = [...args];
    out[at] = (out[at] as number) * s;
    out[at + 1] = (out[at + 1] as number) * s;
    return out;
  };

  // Each callback starts from the default state: an empty path and `currentColor`.
  const begin = () => {
    authored = {};
    stack.length = 0;
    raw.beginPath();
    setColor("fillStyle", "currentColor");
    setColor("strokeStyle", "currentColor");
  };

  const own: Record<string, unknown> = {
    canvas: undefined,
    save() {
      stack.push({ ...authored });
      raw.save();
    },
    restore() {
      if (stack.length) authored = stack.pop()!;
      raw.restore();
    },
    reset() {
      host.reset();
      begin();
    },
    createLinearGradient: (...args: [number, number, number, number]) => new Gradient(raw.createLinearGradient(...args), host),
    createRadialGradient: (...args: [number, number, number, number, number, number]) =>
      new Gradient(raw.createRadialGradient(...args), host),
    createConicGradient: (...args: [number, number, number]) => new Gradient(raw.createConicGradient(...args), host),
    createPattern(src: unknown, repetition: string | null) {
      const image = typeof src === "string" ? host.image(src) : (src as CanvasImageSource);
      return new Pattern(image ? raw.createPattern(image, repetition) : null);
    },
    drawImage(src: unknown, ...rest: number[]) {
      const image = typeof src === "string" ? host.image(src) : (src as CanvasImageSource);
      if (!image) return;
      (raw.drawImage as (...args: unknown[]) => void)(image, ...rest);
    },
    setTransform(...args: unknown[]) {
      const s = host.scale();
      if (typeof args[0] === "number") {
        const [a, b, c, d, e, f] = args as number[];
        raw.setTransform(a * s, b * s, c * s, d * s, e * s, f * s);
      } else {
        raw.setTransform(toInit((args[0] as Matrix) ?? {}, s));
      }
    },
    resetTransform() {
      const s = host.scale();
      raw.setTransform(s, 0, 0, s, 0, 0);
    },
    getTransform(): CanvasMatrix {
      const s = host.scale();
      const t = raw.getTransform();
      const [a, b, c, d, e, f] = [t.a / s, t.b / s, t.c / s, t.d / s, t.e / s, t.f / s];
      return Object.freeze({
        a, b, c, d, e, f,
        m11: a, m12: b, m21: c, m22: d, m41: e, m42: f,
        is2D: true as const,
        isIdentity: a === 1 && b === 0 && c === 0 && d === 1 && e === 0 && f === 0,
      });
    },
    isPointInPath(...args: unknown[]) {
      return (raw.isPointInPath as (...a: unknown[]) => boolean)(...point(args, typeof args[0] === "number" ? 0 : 1));
    },
    isPointInStroke(...args: unknown[]) {
      return (raw.isPointInStroke as (...a: unknown[]) => boolean)(...point(args, typeof args[0] === "number" ? 0 : 1));
    },
    putImageData(data: ImageData, dx: number, dy: number, sx = 0, sy = 0, sw = data.width, sh = data.height) {
      // One pixel a point, as the View writes it; the browser's own call would write backing pixels.
      const scratch = document.createElement("canvas");
      scratch.width = data.width;
      scratch.height = data.height;
      scratch.getContext("2d")!.putImageData(data, 0, 0);
      const s = host.scale();
      raw.save();
      raw.setTransform(s, 0, 0, s, 0, 0);
      raw.globalAlpha = 1;
      raw.globalCompositeOperation = "source-over";
      raw.shadowColor = "rgba(0,0,0,0)";
      raw.filter = "none";
      raw.imageSmoothingEnabled = false;
      raw.clearRect(dx + sx, dy + sy, sw, sh);
      raw.drawImage(scratch, sx, sy, sw, sh, dx + sx, dy + sy, sw, sh);
      raw.restore();
    },
    points(xy: ArrayLike<number>, radius: number) {
      const path = new Path2D();
      for (let i = 0; i + 1 < xy.length; i += 2) {
        path.moveTo(xy[i] + radius, xy[i + 1]);
        path.arc(xy[i], xy[i + 1], radius, 0, TAU);
      }
      raw.fill(path);
    },
    rects(xywh: ArrayLike<number>) {
      const path = new Path2D();
      for (let i = 0; i + 3 < xywh.length; i += 4) path.rect(xywh[i], xywh[i + 1], xywh[i + 2], xywh[i + 3]);
      raw.fill(path);
    },
    lines(xy: ArrayLike<number>) {
      if (xy.length < 4) return;
      const path = new Path2D();
      path.moveTo(xy[0], xy[1]);
      for (let i = 2; i + 1 < xy.length; i += 2) path.lineTo(xy[i], xy[i + 1]);
      raw.stroke(path);
    },
  };

  const ctx = new Proxy(own, {
    get(_, key) {
      if (typeof key === "string" && COLOR_KEYS.has(key)) return key in authored ? authored[key] : target[key];
      if (key in own) return own[key as string];
      const value = target[key];
      if (typeof value !== "function") return value;
      let fn = bound.get(key);
      if (!fn) bound.set(key, (fn = (value as (...args: unknown[]) => unknown).bind(raw)));
      return fn;
    },
    set(_, key, value) {
      if (typeof key === "string" && COLOR_KEYS.has(key)) setColor(key, value);
      else target[key] = value;
      return true;
    },
    has(_, key) {
      return key !== "canvas" && (key in own || key in raw);
    },
  }) as unknown as CanvasContext;
  return { ctx, begin };
}
