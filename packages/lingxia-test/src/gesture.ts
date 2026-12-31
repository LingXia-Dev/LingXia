import type {
  ChromeElement,
  GestureDirection,
  GestureInput,
  GestureOptions,
  GestureResult,
  PageGesture,
  RefreshIndicator,
  RefreshPhase,
} from "@lingxia/logic/automation";
import { ActionDeadline } from "./deadline.js";
import { PageLocator, sleep } from "./locator.js";
import type {
  DragOptions,
  ScrubOptions,
  FlingOptions,
  GestureRecord,
  GestureTarget,
  GestureTrace,
  Locator,
  PinchOptions,
  PullToRefreshOptions,
  PullToRefreshResult,
  SwipeOptions,
  TestFinger,
  TouchOptions,
  WheelOptions,
} from "./types.js";

type Point = [number, number];
type Act = <T>(verb: string, detail: string, op: () => Promise<T>) => Promise<T>;

/** What the gesture helpers need from a fixture. */
export interface GestureScope {
  driver: () => PageGesture;
  act: Act;
  record: (entry: GestureRecord) => void;
  /** `{ page }` of a bound page; empty for the current page. */
  target: { page?: string };
  /** The target page's presented-frame count; null where it has none to read. */
  frames: () => Promise<number | null>;
}

const POINT_TIMEOUT_MS = 5_000;
const SAMPLE_SEGMENTS = 6;
const SETTLE_MS = 1_000;
/** The page ends a wheel or notch gesture 150 ms after its last event; resolve after it heard `end`. */
const WHEEL_END_MS = 200;
/** The smallest visible side, in page points, a gesture aims at without scrolling first. */
const MIN_TARGET = 8;

function trace(result: GestureResult): GestureTrace {
  return { input: result.input, delivered: result.delivered, events: result.events, durationMs: result.durationMs,
    ...(result.reason ? { reason: result.reason } : {}) };
}

function checkPoint(value: unknown, name: string): Point {
  if (!Array.isArray(value) || value.length !== 2 || !value.every((v) => typeof v === "number" && Number.isFinite(v))) {
    throw new TypeError(`${name} must be [x, y] or a locator`);
  }
  return [value[0], value[1]];
}

/** A box is settled once its page presents nothing for this long, or it holds through a new frame. */
const QUIET_MS = 100;

/** A read of a GPU box between two reads of its page's frame count. */
interface Sample { point: Point; before: number | null; after: number | null }

function settled(previous: Sample, next: Sample): boolean {
  const same = Math.abs(previous.point[0] - next.point[0]) <= 0.5 && Math.abs(previous.point[1] - next.point[1]) <= 0.5;
  if (previous.after === null || next.before === null || next.after === null) return same;
  // Nothing presented from after the last read to after this one: the page is quiet.
  if (next.after === previous.after) return true;
  // A frame presented between the two reads left the box where it was: a slow frame cannot pass for stillness.
  return same && next.before > previous.after;
}

interface Box { left: number; top: number; width: number; height: number }

/** The centre of the part of `locator` a finger reaches, or with `corner` the top-left of its box. */
async function centerOf(scope: GestureScope, locator: Locator, name: string, corner = false): Promise<Point> {
  return (await settledBox(scope, locator, name, corner)).point;
}

/** `centerOf`'s point, with the box it was read from and the part a finger reaches. */
async function settledBox(scope: GestureScope, locator: Locator, name: string, corner = false): Promise<{ point: Point; rect: Box; area: Box }> {
  if (!(locator instanceof PageLocator)) throw new TypeError(`${name} must be [x, y] or a locator from this view`);
  const until = Date.now() + POINT_TIMEOUT_MS;
  let reason = "not attached";
  let previous: Sample | null = null;
  let revealed = false;
  for (;;) {
    const before = await scope.frames();
    const match = await locator.resolve(undefined, "gesture");
    if (match.kind === "unique" && match.rect && match.inViewport) {
      // A GPU page names the part a finger reaches; aim at its centre once it is big enough to hit.
      const area = match.visibleRect === undefined ? match.rect : match.visibleRect;
      // A sliver at the screen's edge can sit in a system gesture zone no inset reports: scroll
      // the element in first, as a user would before touching it.
      if (!revealed && match.renderer === "gpu" && area
          && (area.width < match.rect.width - 0.5 || area.height < match.rect.height - 0.5)) {
        revealed = true;
        await locator.reveal(match.index, "gesture", new ActionDeadline(Math.max(1, until - Date.now()))).catch(() => {});
        continue;
      }
      if (area && area.width >= Math.min(MIN_TARGET, match.rect.width) && area.height >= Math.min(MIN_TARGET, match.rect.height)) {
        const point: Point = corner ? [match.rect.left, match.rect.top] : [area.left + area.width / 2, area.top + area.height / 2];
        const gpu = match.renderer === "gpu";
        const sample: Sample = { point, before: gpu ? before : null, after: gpu ? await scope.frames() : null };
        // Aim only at a box that has stopped moving: a finger put where a sliding sheet was
        // lands on whatever is there once the press arrives.
        if (previous && settled(previous, sample)) return { point, rect: match.rect, area };
        previous = sample;
        reason = "element is still moving";
        if (Date.now() >= until) throw new Error(`${name}: ${locator.describe()} ${reason}`);
        await sleep(QUIET_MS);
        continue;
      }
    }
    previous = null;
    reason = match.kind === "unique" ? "element is outside the viewport" : locator.missText(match);
    if (Date.now() >= until) throw new Error(`${name}: ${locator.describe()} ${reason}`);
    // A GPU page reaches only what it shows: scroll the match out from under bars first.
    if (match.kind === "unique" && match.renderer === "gpu") {
      // A refusal keeps the wait going; the deadline reports it.
      await locator.reveal(match.index, "gesture", new ActionDeadline(Math.max(1, until - Date.now()))).catch(() => {});
    }
    await sleep(100);
  }
}

async function pointOf(scope: GestureScope, target: GestureTarget, name: string): Promise<Point> {
  return Array.isArray(target) ? checkPoint(target, name) : centerOf(scope, target as Locator, name);
}

/** A pinch's fingers start this far apart: 40% of the element's smaller side, at least 80 points. */
function pinchSpan(area: Box): number {
  return Math.max(80, 0.4 * Math.min(area.width, area.height));
}

function positive(value: number | undefined, fallback: number, name: string): number {
  const result = value ?? fallback;
  if (!Number.isFinite(result) || result < 0) throw new TypeError(`${name} must be a non-negative number`);
  return result;
}

/** Gestures on a page (`t.app.view`) or, with `window`, on the host window. */
export class Gestures {
  constructor(private readonly scope: GestureScope, private readonly window: boolean) {}

  private where(): Pick<GestureOptions, "page" | "window"> {
    return this.window ? { window: true } : { ...this.scope.target };
  }

  private async perform(api: string, options: Omit<GestureOptions, "page" | "window"> & { button?: "middle" }): Promise<GestureResult> {
    const result = await this.scope.driver().perform({ ...options, ...this.where() });
    this.scope.record({ api, ...trace(result) });
    return result;
  }

  private async viewport(): Promise<{ left: number; top: number; width: number; height: number }> {
    return this.scope.driver().viewport(this.where());
  }

  swipe(options: SwipeOptions): Promise<GestureTrace> {
    return this.scope.act("gesture.swipe", "", async () => {
      const from = await pointOf(this.scope, options.from, "swipe from");
      const to = await pointOf(this.scope, options.to, "swipe to");
      return trace(await this.perform("swipe", {
        shape: {
          kind: "line", from, to,
          durationMs: positive(options.durationMs, 300, "durationMs"),
          ...(options.steps !== undefined ? { steps: options.steps } : {}),
          holdMs: positive(options.hold, 100, "hold"),
        },
        ...(options.input ? { input: options.input } : {}),
      }));
    });
  }

  drag(locator: Locator, options: DragOptions): Promise<GestureTrace> {
    return this.scope.act("gesture.drag", locator instanceof PageLocator ? locator.describe() : "", async () => {
      const from = await centerOf(this.scope, locator, "drag");
      if (options.button === "middle" && options.input !== undefined && options.input !== "mouse")
        throw new TypeError(`only a mouse has a middle button; leave out input: ${JSON.stringify(options.input)}`);
      const to: Point = [from[0] + options.dx, from[1] + options.dy];
      return trace(await this.perform("drag", {
        shape: { kind: "line", from, to, durationMs: positive(options.durationMs, 500, "durationMs"), holdMs: positive(options.hold, 100, "hold") },
        // A drag is a pressed pointer: a finger, or the mouse on a desktop.
        ...(options.button === "middle"
          ? { input: "mouse" as const, button: "middle" as const }
          : { input: options.input ?? (this.scope.driver().inputs().includes("touch") ? "touch" : "mouse") }),
      }));
    });
  }

  scrub(locator: Locator, options: ScrubOptions): Promise<GestureTrace> {
    return this.scope.act("gesture.scrub", locator instanceof PageLocator ? locator.describe() : "", async () => {
      const from = checkPoint(options.from, "scrub from");
      const to = checkPoint(options.to, "scrub to");
      const [left, top] = await centerOf(this.scope, locator, "scrub", true);
      return trace(await this.perform("scrub", {
        shape: {
          kind: "line", from: [left + from[0], top + from[1]], to: [left + to[0], top + to[1]],
          durationMs: positive(options.durationMs, 500, "durationMs"), holdMs: positive(options.hold, 100, "hold"),
        },
        input: options.input ?? (this.scope.driver().inputs().includes("touch") ? "touch" : "mouse"),
      }));
    });
  }

  fling(direction: GestureDirection, velocity = 3000, options: FlingOptions = {}): Promise<GestureTrace> {
    return this.scope.act("gesture.fling", `${direction} ${velocity}px/s`, async () => {
      if (!["up", "down", "left", "right"].includes(direction)) throw new TypeError("fling direction must be up, down, left or right");
      let from: Point;
      if (options.at !== undefined) from = await pointOf(this.scope, options.at, "fling at");
      else {
        const v = await this.viewport();
        const fraction = { up: [0.5, 0.75], down: [0.5, 0.25], left: [0.75, 0.5], right: [0.25, 0.5] }[direction];
        from = [v.left + v.width * fraction[0], v.top + v.height * fraction[1]];
      }
      return trace(await this.perform("fling", {
        shape: { kind: "fling", from, direction, velocity },
        ...(options.input ? { input: options.input } : {}),
      }));
    });
  }

  pinch(locator: Locator, options: PinchOptions): Promise<GestureTrace> {
    return this.scope.act("gesture.pinch", `${locator instanceof PageLocator ? locator.describe() : ""} x${options?.scale}`, async () => {
      const scale = options?.scale;
      if (typeof scale !== "number" || !Number.isFinite(scale) || scale <= 0) throw new TypeError("pinch scale must be a positive number");
      const { rect, area } = await settledBox(this.scope, locator, "pinch");
      const centre: Point = options.at !== undefined
        ? (([x, y]) => [rect.left + x, rect.top + y] as Point)(checkPoint(options.at, "pinch at"))
        : [area.left + area.width / 2, area.top + area.height / 2];
      const fromSpan = pinchSpan(area);
      const pan: Point = [options.panX ?? 0, options.panY ?? 0];
      if (!pan.every((v) => typeof v === "number" && Number.isFinite(v))) throw new TypeError("pinch panX and panY must be finite numbers");
      const input = options.input ?? this.pinchInput();
      const result = await this.perform("pinch", {
        shape: {
          kind: "pinch", centre, fromSpan, toSpan: fromSpan * scale,
          pan,
          durationMs: positive(options.durationMs, 300, "durationMs"),
        },
        input,
      });
      // Fingers end the pinch as they lift; a wheel or magnify ends on the page's timer.
      if (input !== "touch") await sleep(WHEEL_END_MS);
      return trace(result);
    });
  }

  wheel(locator: Locator, options: WheelOptions = {}): Promise<GestureTrace> {
    return this.scope.act("gesture.wheel", locator instanceof PageLocator ? locator.describe() : "", async () => {
      const delta: Point = [options.deltaX ?? 0, options.deltaY ?? 0];
      if (!delta.every((v) => typeof v === "number" && Number.isFinite(v))) throw new TypeError("wheel deltaX and deltaY must be finite numbers");
      if (delta[0] === 0 && delta[1] === 0) throw new TypeError("wheel needs a non-zero deltaX or deltaY");
      const { rect, point } = await settledBox(this.scope, locator, "wheel");
      const at: Point = options.at !== undefined
        ? (([x, y]) => [rect.left + x, rect.top + y] as Point)(checkPoint(options.at, "wheel at"))
        : point;
      // A wheel is a mouse's unless the spec asks for a trackpad's phased scroll.
      const input = options.input ?? "mouse";
      if (input !== "mouse" && input !== "trackpad") throw new TypeError("wheel input must be mouse or trackpad");
      const result = await this.perform("wheel", {
        shape: { kind: "wheel", at, delta, ctrl: options.ctrlKey ?? false, phased: input === "trackpad" },
        input,
      });
      await sleep(WHEEL_END_MS);
      return trace(result);
    });
  }

  /** Fingers on a phone; a desktop's trackpad, else its mouse. */
  private pinchInput(): GestureInput {
    const inputs = this.scope.driver().inputs();
    if (inputs.includes("touch")) return "touch";
    return inputs.includes("trackpad") ? "trackpad" : "mouse";
  }

  touch(at: GestureTarget, options: TouchOptions = {}): Promise<TestFinger> {
    return this.scope.act("gesture.touch", "", async () => {
      const start = await pointOf(this.scope, at, "touch at");
      const input = options.input
        ?? (options.press ? (this.scope.driver().inputs().includes("touch") ? "touch" : "mouse") : undefined);
      const down = await this.perform("touch", {
        shape: { kind: "hold", at: start, durationMs: 0 },
        end: "hold",
        ...(input ? { input } : {}),
      });
      return this.finger(down, start);
    });
  }

  private finger(down: GestureResult, start: Point): TestFinger {
    let id = down.finger;
    let at = start;
    const self = this;
    const next = async (api: string, shape: GestureOptions["shape"], end: "hold" | "up" | "cancel") => {
      if (id === undefined) throw new Error("this finger is already lifted");
      const result = await self.perform(api, { shape, end, finger: id });
      id = result.finger;
      return trace(result);
    };
    return {
      get at() { return [at[0], at[1]] as [number, number]; },
      moveTo: (target, options = {}) => self.scope.act("finger.moveTo", "", async () => {
        const to = await pointOf(this.scope, target, "moveTo");
        const result = await next("finger.moveTo", {
          kind: "line", from: at, to,
          durationMs: positive(options.durationMs, 200, "durationMs"),
          ...(options.steps !== undefined ? { steps: options.steps } : {}),
        }, "hold");
        at = to;
        return result;
      }),
      hold: (ms) => self.scope.act("finger.hold", `${ms}ms`, () =>
        next("finger.hold", { kind: "hold", at, durationMs: positive(ms, 0, "hold") }, "hold")),
      up: () => self.scope.act("finger.up", "", () => next("finger.up", { kind: "hold", at, durationMs: 0 }, "up")),
      cancel: () => self.scope.act("finger.cancel", "", () => next("finger.cancel", { kind: "hold", at, durationMs: 0 }, "cancel")),
    };
  }

  pageViewport(): Promise<{ left: number; top: number; width: number; height: number }> {
    return this.scope.act("view.viewport", "", () => this.viewport());
  }

  /** The host window's size, in the frame chrome bounds and window gestures use. */
  windowViewport(): Promise<{ left: number; top: number; width: number; height: number }> {
    return this.scope.act("chrome.viewport", "", () => this.scope.driver().viewport({ window: true }));
  }

  refreshIndicator(): Promise<RefreshIndicator> {
    return this.scope.act("gesture.refreshIndicator", "", () => this.scope.driver().refreshIndicator(this.scope.target));
  }

  pullToRefresh(options: PullToRefreshOptions = {}): Promise<PullToRefreshResult> {
    return this.scope.act("gesture.pullToRefresh", "", async () => {
      const distance = positive(options.distance, 160, "distance");
      const hold = positive(options.hold, 300, "hold");
      const read = () => this.scope.driver().refreshIndicator(this.scope.target);
      // A page without an indicator rejects here, before any input.
      const phases: RefreshPhase[] = [];
      let maxOffset = 0;
      const sample = async () => {
        const state = await read();
        if (phases[phases.length - 1] !== state.phase) phases.push(state.phase);
        maxOffset = Math.max(maxOffset, state.offset);
        return state;
      };
      await sample();
      let start: Point;
      if (options.at !== undefined) start = await pointOf(this.scope, options.at, "pullToRefresh at");
      else {
        const v = await this.viewport();
        start = [v.left + v.width / 2, v.top + Math.min(v.height * 0.25, 120)];
      }
      const finger = await this.touch(start, options.input ? { input: options.input } : {});
      const traces: GestureTrace[] = [];
      const step = distance / SAMPLE_SEGMENTS;
      const segmentMs = Math.max(40, (distance * 2.5) / SAMPLE_SEGMENTS);
      for (let i = 1; i <= SAMPLE_SEGMENTS; i++) {
        traces.push(await finger.moveTo([start[0], start[1] + step * i], { durationMs: segmentMs }));
        await sample();
      }
      if (hold > 0) {
        traces.push(await finger.hold(hold));
        await sample();
      }
      const result: PullToRefreshResult = { refreshed: false, maxOffset, phases, input: traces[0]?.input ?? "touch",
        delivered: traces.every((t) => t.delivered === "window") ? "window" : "view",
        events: traces.reduce((n, t) => n + t.events, 0), durationMs: traces.reduce((n, t) => n + t.durationMs, 0) };
      if (options.release === false) return { ...result, finger };
      const up = await finger.up();
      result.events += up.events;
      result.durationMs += up.durationMs;
      const settleUntil = Date.now() + SETTLE_MS;
      while (Date.now() < settleUntil) {
        const state = await sample();
        if (state.phase === "refreshing") break;
        if (state.phase === "idle" && state.offset === 0) break;
        await sleep(50);
      }
      result.maxOffset = maxOffset;
      result.refreshed = phases.includes("refreshing");
      return result;
    });
  }

  chromeElements(scope?: string): Promise<readonly ChromeElement[]> {
    return this.scope.act("chrome.elements", scope ?? "", () => this.scope.driver().chrome(scope ? { scope } : {}));
  }

  /**
   * Wait for exactly one chrome element with the label in `scopes`, standing still (a sheet or
   * bar sliding in carries its buttons along), then tap its center.
   */
  chromeTap(label: string, scopes: readonly string[] | undefined, timeout = 5_000): Promise<GestureTrace> {
    return this.scope.act("chrome.tap", label, async () => {
      const until = Date.now() + timeout;
      let seen: ChromeElement[] = [];
      let previous: string | undefined;
      for (;;) {
        // Scoped queries, so only a tab query peeks a collapsed sidebar rail.
        const all: ChromeElement[] = [];
        for (const scope of scopes ?? [undefined]) all.push(...(await this.scope.driver().chrome(scope ? { scope } : {})));
        seen = all.filter((e) => e.label === label && (!scopes || scopes.includes(e.scope)));
        const bounds = seen.length === 1 ? JSON.stringify(seen[0]!.bounds) : undefined;
        if (bounds !== undefined && bounds === previous) break;
        previous = bounds;
        if (Date.now() >= until) {
          if (seen.length === 1) throw new Error(`the chrome element labelled ${JSON.stringify(label)} kept moving for ${timeout}ms`);
          const near = all.filter((e) => !scopes || scopes.includes(e.scope)).map((e) => `${e.scope}:${JSON.stringify(e.label)}`);
          throw new Error(`${seen.length} chrome elements are labelled ${JSON.stringify(label)}${scopes ? ` in ${scopes.join("/")}` : ""}; present: ${near.slice(0, 20).join(", ") || "none"}`);
        }
        // A found element is read again a frame or two later; a missing one waits longer.
        await sleep(bounds === undefined ? 150 : 50);
      }
      const [x, y, w, h] = seen[0]!.bounds;
      const at: Point = [x + w / 2, y + h / 2];
      const input = this.scope.driver().inputs().includes("touch") ? "touch" : "mouse";
      const result = await this.scope.driver().perform({
        shape: { kind: "line", from: at, to: at, durationMs: 50, holdMs: 0 }, input, window: true,
      });
      this.scope.record({ api: "chrome.tap", ...trace(result) });
      return trace(result);
    });
  }

  tap(at: GestureTarget, options: { input?: GestureInput } = {}): Promise<GestureTrace> {
    return this.scope.act("gesture.tap", Array.isArray(at) ? `${at[0]},${at[1]}` : "", async () => {
      const point = await pointOf(this.scope, at, "tap at");
      return trace(await this.perform("tap", {
        shape: { kind: "hold", at: point, durationMs: 0 },
        ...(options.input ? { input: options.input } : {}),
      }));
    });
  }

  edgeBack(options: { edge?: "left" | "right" } = {}): Promise<GestureTrace> {
    return this.scope.act("gesture.edgeBack", options.edge ?? "left", async () => {
      const result = await this.scope.driver().edgeBack(options);
      const out = trace(result as GestureResult);
      this.scope.record({ api: "edgeBack", ...out });
      return out;
    });
  }
}

/** Gesture devices of this host; empty when it has none (or no automation). */
export function hostInputs(gesture: () => PageGesture | undefined): readonly GestureInput[] {
  try {
    return gesture()?.inputs() ?? [];
  } catch {
    return [];
  }
}
