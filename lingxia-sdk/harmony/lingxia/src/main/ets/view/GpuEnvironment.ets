import { display, window } from '@kit.ArkUI';
import { i18n } from '@kit.LocalizationKit';
import { common, Configuration } from '@kit.AbilityKit';
import { accessibility } from '@kit.AccessibilityKit';
import { GpuCanvasOrigin, GpuCanvasSize, HingeRect, readLocalHinge } from './GpuFoldAdapter';

/**
 * The OS facts a GPU page's `env` is derived from, in device pixels, with the keys
 * `gpuPageMeasured` reads. Insets and keyboard are relative to the page's own rect.
 */
export class GpuFacts {
  width: number = 0;
  height: number = 0;
  scale: number = 1;
  dark: boolean = false;
  /** Status bar, cutout and navigation indicator over the page: top, right, bottom, left. */
  system_insets: number[] = [0, 0, 0, 0];
  /** Host navigation and tab bars over the page, same order. */
  chrome_insets: number[] = [0, 0, 0, 0];
  keyboard: number = 0;
  locale: string = '';
  fine_pointer: boolean = false;
  animation_scale: number = 1;
  reduce_motion: boolean = false;
  /** Always false: HarmonyOS gives apps no getter for the system high-contrast setting, only text that follows it. */
  high_contrast: boolean = false;
  text_scale: number[][] | null = null;
  hour_cycle: string = 'h23';
  time_zone: string = 'UTC';
  first_weekday: number = 1;
  hinge: HingeRect | null = null;
  /** Bottom tab bar shape `[x, y, width, height, radius]` in device pixels, or null. */
  tab_bar: number[] | null = null;
}

/** A page rect on screen, device pixels. */
export class GpuRect {
  x: number = 0;
  y: number = 0;
  width: number = 0;
  height: number = 0;
}

function overlap(area: window.AvoidArea, page: GpuRect): number[] {
  const top = Math.max(0, area.topRect.top + area.topRect.height - page.y);
  const bottom = Math.max(0, page.y + page.height - area.bottomRect.top);
  const left = Math.max(0, area.leftRect.left + area.leftRect.width - page.x);
  const right = Math.max(0, page.x + page.width - area.rightRect.left);
  return [
    area.topRect.height > 0 ? top : 0,
    area.rightRect.width > 0 ? right : 0,
    area.bottomRect.height > 0 ? bottom : 0,
    area.leftRect.width > 0 ? left : 0,
  ];
}

function larger(a: number[], b: number[]): number[] {
  return [Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])];
}

/** Samples the facts for a page at `rect` in `win`, with the host bars covering `chrome`. */
export function sampleFacts(context: common.UIAbilityContext, win: window.Window, rect: GpuRect,
  chrome: number[], locale: string, latest: Configuration | null = null, panelTop: number | null = null,
  pill: number[] = []): GpuFacts {
  const facts = new GpuFacts();
  const screen = display.getDefaultDisplaySync();
  facts.width = Math.round(rect.width);
  facts.height = Math.round(rect.height);
  facts.scale = screen.densityPixels;
  // A configuration update's own copy is newer than the ability's until the ability catches up.
  const config: Configuration = latest ?? context.config;
  facts.dark = config.colorMode === 0;
  facts.locale = locale;
  const system = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM);
  const cutout = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_CUTOUT);
  const indicator = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_NAVIGATION_INDICATOR);
  facts.system_insets = larger(larger(overlap(system, rect), overlap(cutout, rect)), overlap(indicator, rect));
  facts.chrome_insets = chrome;
  const barTop = Math.max(0, facts.height - chrome[2]);
  if (chrome[2] <= 0) {
    facts.tab_bar = null;
  } else if (pill.length === 3 || pill.length === 7) {
    // A centred capsule below its top margin, rounded to its own height.
    facts.tab_bar = [(facts.width - pill[0]) / 2, barTop + pill[2], pill[0], pill[1], pill[1] / 2].concat(pill.slice(3));
  } else {
    facts.tab_bar = [0, barTop, facts.width, chrome[2], 0];
  }
  // The avoid area leaves out the row an input method draws above its keys; the keyboard
  // panel's own rect does not, so the page clears whichever reaches higher. The panel only adds
  // to a keyboard the avoid area has: a page subscribed after the hide may still get a late show.
  const avoided = overlap(win.getWindowAvoidArea(window.AvoidAreaType.TYPE_KEYBOARD), rect)[2];
  const panel = panelTop === null || avoided <= 0 ? 0 : Math.max(0, rect.y + rect.height - panelTop);
  facts.keyboard = Math.max(avoided, panel);
  // HarmonyOS scales text linearly up to its configured maximum.
  const scale = config.fontSizeScale ?? 1;
  facts.text_scale = scale === 1 ? null : [[0, 0], [16384, 16384 * scale]];
  try {
    facts.reduce_motion = accessibility.isAnimationReduceEnabledSync();
  } catch (_) {
    // Before API 23 the setting is not readable; motion stays on.
  }
  facts.hour_cycle = i18n.System.is24HourClock() ? 'h23' : 'h12';
  try {
    facts.time_zone = i18n.getTimeZone().getID();
  } catch (_) {
    facts.time_zone = 'UTC';
  }
  facts.first_weekday = i18n.getCalendar(locale).getFirstDayOfWeek();
  const origin: GpuCanvasOrigin = { x: rect.x, y: rect.y };
  const size: GpuCanvasSize = { width: rect.width, height: rect.height };
  facts.hinge = readLocalHinge(origin, size, facts.scale);
  return facts;
}
