/** Where the tabs go and how large their cells are, in vp. */

/** The edge of the main region the tabs stand at. */
export type TabBarEdge = 'bottom' | 'left' | 'right';

/** How far bottom chrome may dip into the gesture zone, whose lower part alone eats taps. */
const GESTURE_ZONE_OVERLAP = 6;

export const CAPSULE_HEIGHT = 64;
export const CAPSULE_PADDING = 4;
/** Clearance kept above a lying capsule, part of the strip it lies in. */
export const CAPSULE_MARGIN = 12;
const CAPSULE_SIDE_MARGIN = 16;
const HANDLE_CLEARANCE = 8;
const HANDLE_HALF_HEIGHT = 2;
const CAPSULE_MIN_CELL = 56;
const CAPSULE_MAX_CELL = 96;

export const STANDING_WIDTH = 72;
/** Clear on each side of a standing capsule, and at its ends. */
export const STANDING_GAP = 8;
const STANDING_MIN_CELL = 52;
const STANDING_MAX_CELL = 64;

/** A screen or window narrower than this is compact. */
export const REGULAR_MIN = 600;
const REGULAR_HYSTERESIS = 24;

/** Whether a window `width` wide is regular; one that was stays so a little below the boundary. */
export function isRegularWidth(width: number, was: boolean): boolean {
  return width >= REGULAR_MIN || (was && width >= REGULAR_MIN - REGULAR_HYSTERESIS);
}

/** What the tabs are fitted to. */
export interface TabBarSpace {
  /** The window. It alone chooses the edge. */
  width: number;
  height: number;
  /** A regular window on a large screen. */
  large: boolean;
  /** The main region's width, beside a docked side panel. */
  mainWidth: number;
  /** What the system and navigation bars take of a standing bar's height. */
  top: number;
  bottom: number;
  items: number;
  /** The runtime's first folded item on a phone, -1 for none. */
  fold: number;
  immersive: boolean;
  textScale: number;
  rtl: boolean;
}

export interface TabBarFit {
  /** One capsule; otherwise the full-width strip. */
  floating: boolean;
  edge: TabBarEdge;
  cell: number;
  /** First item that only "more" reaches, or -1. */
  fold: number;
  /** Cells shown, "more" included. */
  slots: number;
}

/** Cells below the minimum fold into "more", which takes the last one; the rest share the room. */
export function fitTabBar(space: TabBarSpace): TabBarFit {
  if (space.items <= 0 || space.mainWidth <= 0 || (!space.large && !space.immersive)) {
    return { floating: false, edge: 'bottom', cell: 0, fold: space.fold, slots: 0 };
  }
  const standing = space.large && space.width > space.height;
  const minimum = standing ? STANDING_MIN_CELL : CAPSULE_MIN_CELL;
  const maximum = standing ? STANDING_MAX_CELL : CAPSULE_MAX_CELL;
  const span = standing ? space.height - space.top - space.bottom - 2 * STANDING_GAP
    : space.mainWidth - 2 * CAPSULE_SIDE_MARGIN;
  const room = span - 2 * CAPSULE_PADDING;
  const target = standing ? minimum : Math.min(maximum, minimum * Math.max(1, space.textScale));
  const wanted = !space.large && space.fold >= 0 && space.fold < space.items ? space.fold + 1 : space.items;
  const shown = Math.min(wanted, Math.max(standing ? 1 : 2, Math.floor(room / target)));
  return {
    floating: true,
    edge: !standing ? 'bottom' : (space.rtl ? 'right' : 'left'),
    cell: Math.min(maximum, Math.max(minimum, Math.floor(room / shown))),
    fold: shown < space.items ? shown - 1 : -1,
    slots: shown
  };
}

/** A capsule's extent along its cells. */
export function capsuleLength(cell: number, slots: number): number {
  return slots * cell + 2 * CAPSULE_PADDING;
}

/** The top of a standing capsule: centred on the window where that clears both ends, else as near as it fits. */
export function standingTop(height: number, length: number, top: number, bottom: number): number {
  const first = top + STANDING_GAP;
  const last = height - bottom - STANDING_GAP - length;
  return Math.max(first, Math.min((height - length) / 2, last));
}

/** Cell `slot`'s box in the capsule, `[left, top, width, height]`; a fraction lies between two cells. */
export function cellRect(edge: TabBarEdge, cell: number, slots: number, slot: number, rtl: boolean): number[] {
  const inset = CAPSULE_PADDING;
  const start = inset + slot * cell;
  if (edge !== 'bottom') {
    return [inset, start, STANDING_WIDTH - 2 * inset, cell];
  }
  return [rtl ? capsuleLength(cell, slots) - start - cell : start, inset, cell, CAPSULE_HEIGHT - 2 * inset];
}

export interface SystemInsets {
  rawTop: number;
  top: number;
  bottom: number;
  buttons: number;
}

export function systemInsets(status: number, cutout: number, areaTop: number, indicator: number, buttons: number): SystemInsets {
  const rawTop = Math.max(status, cutout);
  return {
    rawTop: rawTop,
    top: Math.max(0, rawTop - areaTop),
    bottom: Math.max(indicator, buttons),
    buttons: buttons
  };
}

export function stripClearance(bottom: number, buttons: number): number {
  return Math.max(buttons, bottom - GESTURE_ZONE_OVERLAP);
}

/** A phone capsule's gap to the screen's bottom edge. */
export function capsuleBottomGap(bottomInset: number, buttons: number): number {
  return Math.max(CAPSULE_MARGIN, stripClearance(bottomInset, buttons), buttons + HANDLE_CLEARANCE);
}

/**
 * A large window's gap: clear of the gesture handle, drawn centred in the system's area, or above
 * the whole area `buttons` takes, which is tapped.
 */
export function largeBottomGap(bottomInset: number, buttons: number): number {
  if (buttons > 0) {
    return buttons + HANDLE_CLEARANCE;
  }
  return bottomInset <= 0 ? CAPSULE_SIDE_MARGIN
    : Math.max(CAPSULE_SIDE_MARGIN, bottomInset / 2 + HANDLE_HALF_HEIGHT + HANDLE_CLEARANCE);
}

/** From a lying capsule's top edge to the screen's bottom edge, `gap` below it. */
export function capsuleOcclusion(gap: number): number {
  return CAPSULE_HEIGHT + gap;
}

/** What the system takes at a standing bar's edge: nothing where a docked panel lies between. */
export function standingInset(edge: TabBarEdge, insetLeft: number, insetRight: number, dockWidth: number): number {
  if (edge === 'left') {
    return insetLeft;
  }
  return dockWidth > 0 ? 0 : insetRight;
}

/** The cell that stands for item `index`: its own, or "more" from the first folded one on. */
export function cellOf(index: number, fold: number): number {
  return fold >= 0 && index >= fold ? fold : index;
}

/** Where the selection lies: a slot set for another layout of the cells no longer counts. */
export function lensPlace(slot: number, setFor: string, layout: string, selected: number): number {
  return slot < 0 || setFor === layout ? slot : selected;
}

export const BAR_TOP = 0;
export const BAR_BOTTOM = 1;

export function snapshotEdges(navigation: boolean, tabs: boolean, hidden: boolean): number[] {
  const edges: number[] = [];
  if (navigation) edges.push(BAR_TOP);
  if (tabs && !hidden) edges.push(BAR_BOTTOM);
  return edges;
}

export function captureEdges(snapshots: Map<number, number>, edges: number[], clear: () => void,
  capture: (edge: number) => number): boolean {
  // The host drops both edges together.
  if (Array.from(snapshots.keys()).some((edge: number) => !edges.includes(edge))) {
    snapshots.clear();
    clear();
  }
  let handed = false;
  for (const edge of edges) {
    const generation = capture(edge);
    if (generation > 0) {
      snapshots.set(edge, generation);
      handed = true;
    }
  }
  return handed;
}

const MENU_SIDE = 12;

/** Visible menu [left, width] between the bars and clear of the divider. */
export function menuFrame(center: number, width: number, page: number, left: number, right: number, large: boolean): number[] {
  const first = left + MENU_SIDE;
  const room = Math.max(0, page - right - MENU_SIDE - first);
  const shown = large ? Math.min(width, room) : width;
  return [Math.max(first, Math.min(center - shown / 2, first + room - shown)), shown];
}

export class TabLayout {
  fit: TabBarFit;
  standing: boolean;
  length: number;
  gap: number;
  inset: number = 0;
  x: number = 0;
  y: number = 0;
  cells: string;
  space: TabBarSpace;

  constructor(space: TabBarSpace, left: number, right: number, buttons: number, dock: number) {
    this.space = space;
    this.fit = fitTabBar(space);
    this.standing = this.fit.edge !== 'bottom';
    this.length = capsuleLength(this.fit.cell, this.fit.slots);
    this.gap = space.large ? largeBottomGap(space.bottom, buttons) : capsuleBottomGap(space.bottom, buttons);
    if (this.standing) {
      this.inset = standingInset(this.fit.edge, left, right, dock);
      const clear = this.inset + STANDING_GAP;
      this.x = this.fit.edge === 'left' ? clear : space.mainWidth - clear - STANDING_WIDTH;
      this.y = standingTop(space.height, this.length, space.top, space.bottom);
    }
    this.cells = space.large ? `${this.fit.edge} ${this.fit.fold}` : '';
  }

  sides(): number[] {
    const strip = this.inset + STANDING_WIDTH + 2 * STANDING_GAP;
    return [this.fit.edge === 'left' ? strip : 0, this.fit.edge === 'right' ? strip : 0];
  }

  webBottom(tabs: boolean, keyboard: boolean, stripHeight: number): number {
    const bar = tabs ? this.coverage(keyboard, stripHeight) : 0;
    if (bar > 0) return this.space.immersive ? 0 : bar;
    return this.space.large ? this.space.bottom : 0;
  }

  coverage(keyboard: boolean, stripHeight: number): number {
    if (!this.fit.floating) return stripHeight;
    return this.standing || keyboard ? 0 : CAPSULE_MARGIN + capsuleOcclusion(this.gap);
  }
}

/** A capsule over a GPU page, in device pixels. */
export class PageCapsule {
  edge: TabBarEdge = 'bottom';
  width: number = 0;
  height: number = 0;
  /** From the strip's edge at the page to the capsule. */
  gap: number = 0;
  /** A standing capsule's top on the page. */
  top: number = 0;
  /** The bar draws an opaque plate, so the page draws no material under it. */
  solid: boolean = false;
  /** The selected cell's box in the capsule, or empty. */
  lens: number[] = [];
}

/** What the host's bars do to a GPU page, in device pixels; one value, so that no part is read without the rest. */
export class PageChrome {
  /** Top, right, bottom, left. */
  insets: number[] = [0, 0, 0, 0];
  /** The floating tab bar; null for a strip or none. */
  capsule: PageCapsule | null = null;
  large: boolean = false;
  width: number = 0;
  height: number = 0;
}

export function pageChrome(layout: TabLayout, scale: number, nav: number, tabs: boolean, keyboard: boolean,
  stripHeight: number, readLens: (() => number) | null): PageChrome {
  const chrome = new PageChrome();
  const px = (vp: number): number => vp * scale;
  const space = layout.space;
  chrome.large = space.large;
  chrome.width = px(space.mainWidth);
  chrome.height = px(space.height);
  if (!tabs) {
    chrome.insets[0] = px(nav);
    return chrome;
  }

  const sides = layout.sides();
  chrome.insets = [px(nav), px(sides[1]), px(layout.coverage(keyboard, stripHeight)), px(sides[0])];
  const fit = layout.fit;
  if (fit.floating && !keyboard) {
    const capsule = new PageCapsule();
    capsule.edge = fit.edge;
    capsule.width = px(layout.standing ? STANDING_WIDTH : layout.length);
    capsule.height = px(layout.standing ? layout.length : CAPSULE_HEIGHT);
    capsule.gap = px(layout.standing ? STANDING_GAP : CAPSULE_MARGIN);
    capsule.top = px(layout.y);
    capsule.solid = !space.immersive;
    if (!capsule.solid && readLens !== null) {
      const lens = readLens();
      if (lens >= 0) {
        capsule.lens = cellRect(fit.edge, fit.cell, fit.slots, lens, space.rtl).map(px);
      }
    }
    chrome.capsule = capsule;
  }
  return chrome;
}

/** A resize has one deadline even if the target keeps moving. */
export class ChromeWait {
  private timer: number = -1;
  private expired: boolean = false;

  reset(): void {
    if (this.timer !== -1) {
      clearTimeout(this.timer);
      this.timer = -1;
    }
    this.expired = false;
  }

  measure(chrome: PageChrome, width: number, height: number, retry: () => void,
    refit: (width: number, height: number) => PageChrome): PageChrome | null {
    if (Math.round(chrome.width) === Math.round(width) && Math.round(chrome.height) === Math.round(height)) {
      this.reset();
      return chrome;
    }
    if (!chrome.large || chrome.width <= 0 || chrome.height <= 0) {
      this.reset();
      return refit(width, height);
    }
    if (this.expired) {
      return refit(width, height);
    }
    if (this.timer === -1) {
      this.timer = setTimeout(() => {
        this.timer = -1;
        this.expired = true;
        retry();
      }, 100);
    }
    return null;
  }
}

/**
 * The bar over a page as the View reads it: `[x, y, width, height, radius, ...lens]`, or null
 * without one. `insets` are the bars' (top, right, bottom, left); a bottom inset with no
 * capsule is the full-width strip.
 */
export function tabBarShape(capsule: PageCapsule | null, insets: number[], width: number, height: number): number[] | null {
  const stripTop = Math.max(0, height - insets[2]);
  if (capsule === null) {
    return insets[2] > 0 ? [0, stripTop, width, insets[2], 0] : null;
  }
  let x = (width - capsule.width) / 2;
  let y = stripTop + capsule.gap;
  if (capsule.edge !== 'bottom') {
    x = capsule.edge === 'left' ? insets[3] - capsule.gap - capsule.width : width - insets[1] + capsule.gap;
    y = capsule.top;
  }
  return [x, y, capsule.width, capsule.height, Math.min(capsule.width, capsule.height) / 2].concat(capsule.lens);
}
