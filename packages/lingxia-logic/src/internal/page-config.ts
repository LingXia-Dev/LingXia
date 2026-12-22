// What a page's View exports as `config`. `@lingxia/view` and `@lingxia/webview` export it: the
// View declares it, Logic never reads it.
import type { PlainMessageKey } from '../generated/logic.js';

/**
 * What the host draws before Logic runs, exported from the page's View:
 * `export const config = { navigationBar: 'none' } satisfies PageConfig`. The build reads it as a
 * literal, so every value is written out; an HTML page sets the same fields with
 * `<meta name="lingxia:navigation-bar" content="none">` and the like.
 */
export interface PageConfig {
  /**
   * `'none'`: the page draws its own header and the host shows no bar.
   * @default 'native'
   */
  navigationBar?: 'native' | 'none';
  /** `'hidden'`: no Home button on the bar, from the first frame. @default 'auto' */
  homeButton?: 'auto' | 'hidden';
  /** The first frame's title: literal text, or a catalogue key. A GPU page's `<page title>` takes over once it renders. */
  title?: string | {
    /** The catalogue key whose text is the title. */
    message: PlainMessageKey;
  };
  /** Overridden by `page.orientation.lock`; `'auto'` follows the device. Absent takes the app's. */
  orientation?: 'portrait' | 'landscape' | 'auto';
  /** Pins the page light or dark whatever the host's appearance. */
  appearance?: 'light' | 'dark';
  /** Lowers the lxapp's `maxTextScale` for this page, 1.0–3.0. */
  maxTextScale?: number;
  /** A pull, or `page.refresh()`, runs `onRefresh`; the page's `setup` must return one, and only then may this be set. */
  pullToRefresh?: boolean;
}
