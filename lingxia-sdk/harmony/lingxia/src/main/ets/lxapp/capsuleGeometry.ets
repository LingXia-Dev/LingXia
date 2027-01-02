let current: CapsuleGeometry | null = null;
let listener: (() => void) | null = null;

function roundVp(value: number): number {
  return Math.round(value * 2) / 2;
}

function notify(): void {
  try {
    listener?.();
  } catch {
    // An uncaught area callback kills the ability.
  }
}

/** Each container keeps its own window coordinates, even under a sheet. */
export class CapsuleGeometry {
  private frame: number[] = [];
  private page: number[] = [];
  private rect: string = 'null';

  active(): boolean {
    return current === this;
  }

  take(onChange: () => void): void {
    const before = measuredCapsuleRectJson();
    current = this;
    listener = onChange;
    if (before !== this.rect) {
      notify();
    }
  }

  release(): void {
    if (this.active()) {
      current = null;
      listener = null;
    }
  }

  noteFrame(frame: number[]): void {
    this.frame = frame.map(roundVp);
    this.update();
  }

  notePage(x: number, y: number, width: number, height: number): void {
    this.page = [x, y, width, height].map(roundVp);
    this.update();
  }

  private update(): void {
    const next = intersection(this.frame, this.page);
    if (next !== this.rect) {
      this.rect = next;
      if (this.active()) {
        notify();
      }
    }
  }

  json(): string {
    return this.rect;
  }
}

function intersection(frame: number[], page: number[]): string {
  if (frame.length !== 4 || page.length !== 4) {
    return 'null';
  }
  const x = frame[0] - page[0];
  const y = frame[1] - page[1];
  const left = Math.max(0, x);
  const top = Math.max(0, y);
  const right = Math.min(page[2], x + frame[2]);
  const bottom = Math.min(page[3], y + frame[3]);
  if (!(right > left && bottom > top)) {
    return 'null';
  }
  return JSON.stringify({ width: right - left, height: bottom - top, top: top, left: left, right: right, bottom: bottom });
}

export function measuredCapsuleRectJson(): string {
  return current?.json() ?? 'null';
}

let tabBarAppId: string | null = null;
let tabBarHeightVp = 0;
// Last value pushed to the page; a remount re-measuring it must not resync, or the resync remounts again.
let notifiedAppId: string | null = null;
let notifiedHeightVp = -1;

/** What the tab bar covers from the window's bottom edge; 0 is a known nothing, not unmeasured. */
export function noteTabBarHeight(appId: string, heightVp: number): void {
  const h = Math.max(0, roundVp(heightVp));
  tabBarAppId = appId;
  tabBarHeightVp = h;
  if (notifiedAppId !== appId || notifiedHeightVp !== h) {
    notifiedAppId = appId;
    notifiedHeightVp = h;
    notify();
  }
}

/**
 * A bar leaving is unmeasured, not 0: only a page that shows the bar reads this, and it waits for
 * the replacement's measure, which stays silent when the height is the one already pushed.
 */
export function dropTabBarHeight(appId: string): void {
  if (tabBarAppId === appId) {
    tabBarAppId = null;
    tabBarHeightVp = 0;
  }
}

export function measuredTabBarInset(appId: string): string {
  if (tabBarAppId !== appId) {
    return 'null';
  }
  return tabBarHeightVp.toFixed(2);
}
