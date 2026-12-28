import type { InputReceiver, PageGesture, PageHit } from "@lingxia/logic/automation";
import { errorCode, isPreDispatchPageError } from "./deadline.js";
import type { QueryMatch } from "./locator.js";

/** How a locator action reached the app: a real injected press, or a semantic dispatch. */
export type PressOutcome =
  | { kind: "pressed"; reason?: "receiver_unsupported" }
  | { kind: "dispatched"; reason: "receiver_unsupported" | "explicit" };

/** What a real press needs from the fixture. */
export interface PressScope {
  /** The page (or feedback layer) the locator reads. */
  query(options: { css: string; index: number; page?: string }): Promise<QueryMatch>;
  hit(options: { css: string; index: number; page?: string; x: number; y: number }): Promise<PageHit>;
  /** The GPU page's (or layer's) count of accepted pointer inputs. */
  inputSeq(options: { page?: string }): Promise<number>;
  /** Waits for the press past `after` to end and its effects to commit. */
  settle(options: { page?: string; after: number }): Promise<void>;
  /** The app page's gestures: they reach the window the page or layer is in. */
  gesture(): PageGesture;
  /** The app the locator belongs to; unknown skips the app check. */
  appId(): string | undefined;
  /** The bound page instance; the current page when absent. */
  bound?: string;
  /** The current page's instance, for an unbound locator; unknown skips the instance check. */
  current?: () => Promise<string | undefined>;
  /** The locator reads the window feedback layer: a target of its own, placed in the window by the host. */
  feedback: boolean;
}

type Box = { left: number; top: number; width: number; height: number };

function refusal(message: string): Error {
  return Object.assign(new Error(`Element not interactable: ${message}`), { code: "E_ELEMENT_NOT_INTERACTABLE" });
}

function intersect(a: Box, b: Box | null | undefined): Box {
  if (!b) return a;
  const left = Math.max(a.left, b.left);
  const top = Math.max(a.top, b.top);
  const right = Math.min(a.left + a.width, b.left + b.width);
  const bottom = Math.min(a.top + a.height, b.top + b.height);
  return right > left && bottom > top ? { left, top, width: right - left, height: bottom - top } : a;
}

/** Where a finger presses the match: the centre of the part of its target box on screen. */
function pressPoint(match: QueryMatch, css: string): [number, number] {
  const box = match.targetRect ?? match.rect;
  if (!box) throw refusal(`not_visible: ${css} has no box`);
  if (match.visibleRect === null) throw refusal(`not_visible: ${css} is outside the viewport`);
  const on = intersect(box, match.visibleRect);
  return [on.left + on.width / 2, on.top + on.height / 2];
}

function nodeName(node: PageHit["node"] | InputReceiver["node"]): string {
  if (!node) return "nothing that takes a press";
  return node.testId ? `[data-testid="${node.testId}"]` : `<${node.tag}>`;
}

/** Whether the host injects input into the page this locator reads. */
export function canInject(scope: PressScope): boolean {
  // Empty where the host injects nothing, or reaches GPU pages only and the app has WebView pages.
  return scope.gesture().inputs().length > 0;
}

/**
 * Press match `index` of `css` as a user's finger would: the in-page hit check, then the
 * host's receiver check, then a tap through the window. `force` skips both checks but still
 * presses for real. `taps` is 2 for a double click.
 */
export async function realPress(
  scope: PressScope,
  css: string,
  index: number,
  options: { force: boolean; taps: 1 | 2 },
): Promise<PressOutcome> {
  const target = scope.bound === undefined ? {} : { page: scope.bound };
  const match = await scope.query({ css, index, ...target });
  const [x, y] = pressPoint(match, css);
  let hitNode: PageHit["node"] | undefined;
  if (!options.force && match.renderer === "gpu") {
    const hit = await scope.hit({ css, index, x, y, ...target });
    if (!hit.inside) throw refusal(`covered: ${css} is covered by ${nodeName(hit.node)}`);
    hitNode = hit.node;
  }
  const gesture = scope.gesture();
  // The layer is a target of its own: the host places its points in the window.
  const where = scope.feedback ? { feedback: true as const } : target;
  let receiver: InputReceiver | undefined;
  try {
    receiver = await gesture.receiver({ ...where, x, y });
  } catch (error) {
    if (errorCode(error) !== "E_NOT_SUPPORTED") throw error;
  }
  // The press reaches the page (or layer) the locator reads: it waits for the page to take it.
  let reaches = false;
  if (receiver) {
    const { kind, appId, pageInstanceId, label } = receiver.receiver;
    const wanted = scope.feedback ? "feedback" : "page";
    const sameNode = !hitNode || !receiver.node || receiver.node.identity === hitNode.identity;
    const page = scope.feedback ? undefined : scope.bound ?? await scope.current?.();
    const samePage = page === undefined || pageInstanceId === page;
    const app = scope.appId();
    // A host that cannot name the layer's app (iOS) answers for the one window it shows.
    const sameApp = app === undefined || appId === app || (scope.feedback && appId === undefined);
    reaches = kind === wanted && sameApp && samePage;
    if (!options.force && (!reaches || !sameNode)) {
      const owner = appId && appId !== app ? ` of ${appId}` : !samePage && pageInstanceId ? ` #${pageInstanceId}` : "";
      const over = kind === wanted && sameApp && samePage && receiver.node ? nodeName(receiver.node) : `${kind} "${label}"${owner}`;
      throw refusal(`covered: ${css} is under ${over}`);
    }
  }
  const input = gesture.inputs().includes("touch") ? "touch" : "mouse";
  // With a window point the tap goes through the window's dispatch; without one, the page's
  // own target, which a host routes as it can.
  const at: [number, number] = receiver ? [receiver.windowPoint[0], receiver.windowPoint[1]] : [x, y];
  const on = receiver ? { window: true as const } : scope.feedback ? { feedback: true as const } : target;
  // A semantic act returns once the page applied it; a real press waits for the same.
  const settles = reaches && match.renderer === "gpu";
  // Navigation on down can replace the current page before the tap returns.
  const page = scope.feedback ? undefined : receiver?.receiver.pageInstanceId;
  const pressed = page === undefined ? target : { page };
  const after = settles ? await scope.inputSeq(pressed) : 0;
  // One gesture, so the system counts a double click's presses as a user's.
  await gesture.perform({ shape: { kind: "tap", at, count: options.taps }, input, ...on });
  if (settles) {
    try {
      await scope.settle({ ...pressed, after });
    } catch (error) {
      // A removed page has no GPU backend left to answer settle.
      const unavailable = isPreDispatchPageError(error) || errorCode(error) === "E_NOT_SUPPORTED";
      if (!unavailable || page === undefined || !scope.current || await scope.current() === page) throw error;
    }
  }
  // A host whose dispatch answered the receiver pressed where a finger would, even where it
  // then hands the touch to the view it found (iOS).
  return receiver ? { kind: "pressed" } : { kind: "pressed", reason: "receiver_unsupported" };
}
