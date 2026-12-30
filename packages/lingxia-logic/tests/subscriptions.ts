import type { AppearancePreference, ContrastPreference, ThemePreference, ThemeColorPlace, ThemeFile, ThemeRepair, Live, Lx, NetworkInfo, ResolvedAppearance } from "../src/index.js";

import { definePage } from "../src/page.js";

declare const lx: Lx;

const unsubscribeNetwork: () => void = lx.network.status.watch(() => {});
const unsubscribeWifi: () => void = lx.network.wifi.onChange(() => {});

// The update manager is a listener set; each subscribe call returns its own
// unsubscribe handle, same idiom as the rest of the surface.
const updates = lx.app.update;
const unsubscribeUpdatePending: () => void = updates.pending.watch(() => {});
const unsubscribeUpdateError: () => void = updates.onError(() => {});
const secondError: () => void = updates.onError(() => {});
void secondError;

// No lx member can remove a listener it did not register.
// @ts-expect-error offNetworkChange no longer exists
lx.offNetworkChange;
// @ts-expect-error offWifiConnected no longer exists
lx.offWifiConnected;
// @ts-expect-error offDeviceOrientationChange no longer exists
lx.offDeviceOrientationChange;

export type SubscriptionGate = [
  typeof unsubscribeNetwork,
  typeof unsubscribeWifi,
  typeof unsubscribeUpdatePending,
  typeof unsubscribeUpdateError,
];

// Every subscription takes `{ signal }`.
const lifetime = new AbortController();
lx.network.status.watch(() => {}, { signal: lifetime.signal });
lx.control.preferences.appearance.watch(() => {}, { signal: lifetime.signal });
// @ts-expect-error options carry only a signal
lx.network.status.watch(() => {}, { once: true });

// Every value that changes is one `Live<T>`: `get()` and `watch()` agree on the value type.
const appearance: Live<ResolvedAppearance> = lx.app.appearance;
const appearancePreference: Live<AppearancePreference> = lx.control.preferences.appearance;
const contrastPreference: Live<ContrastPreference> = lx.control.preferences.contrast;
// @ts-expect-error contrast is 'auto' or 'more'
void lx.control.preferences.contrast.set('high');
const theme: Live<ThemePreference> = lx.control.preferences.theme;
const changes: ThemeFile = {
  accent: '#0f766e', glass: 'solid', radius: { lg: 12 }, 'text-size': { sm: '14/20' },
  colors: { '*': 'auto', chart: ['red'], shell: { dark: '#101010' }, route: { light: '#123', use: 'graphic', on: ['surface'] } },
};
const sample: `#${string}` = lx.control.preferences.theme.check(changes).colors.dark['accent-solid'];
const own: `#${string}` | undefined = lx.control.preferences.theme.check(changes).colors.light.route;
void [sample, own];
void lx.control.preferences.theme.set(changes);
const preview = lx.control.preferences.theme.check({
  accent: { light: '#0f766e', dark: 'auto' },
  colors: { shell: 'auto', chart: 'auto', hue: { light: ['auto', '#123'], dark: 'auto' } },
});
const api = lx.control.preferences.theme;
api.check({ colors: {
  coral: { light: '#ff7a59', use: 'fill' }, 'on-coral': 'auto', shell: 'auto', chart: ['red'],
} });
const savedChoice: ThemePreference = api.get();
const saved = api.check(savedChoice);
const corner: number = preview.settings.radius.lg;
const textSize: string = saved.settings['text-size'].base;
const reason: 'alike' | undefined = preview.warnings[0]?.reason;
const place: ThemeColorPlace = { color: 'chart-3', look: 'dark' };
const draft = api.withColor(changes, place, '#2563eb');
const reset = api.withColor(draft, { color: 'coral' }, null);
const held: ThemeRepair | undefined = api.repair(draft, { keep: place });
void api.set(held?.theme ?? api.repair(draft)?.theme ?? reset);
// @ts-expect-error Only the theme inside a repair can be saved.
if (held) void api.set(held);
for (const move of held?.moved ?? []) {
  if (move.color !== undefined) {
    const changed: ThemeColorPlace = move;
    void changed;
  } else {
    const path: string = move.setting;
    void path;
  }
}
for (const problem of preview.problems) {
  if (problem.color !== undefined) {
    const swatch: `#${string}` | undefined = preview.colors[problem.look][problem.color];
    if (problem.suggested) api.withColor(draft, problem, problem.suggested);
    const suggestion: `#${string}` | undefined = problem.suggested;
    void [swatch, suggestion];
  } else {
    const path: string = problem.setting;
    void path;
  }
}
definePage({
  data: { sample: preview },
  setup: page => ({ actions: { show() { page.set({ sample: api.check(draft) }); } } }),
});
void [corner, textSize, reason, preview.changed.dark, JSON.stringify(preview)];
api.check({ accent: '#0f766e', colors: { '*': 'auto', canvas: { dark: '#000' } } });
// @ts-expect-error The wildcard takes only auto.
api.check({ colors: { '*': '#fff' } });
// @ts-expect-error The wildcard always covers both looks.
api.check({ colors: { '*': { light: 'auto' } } });
// @ts-expect-error The look is required when pinning a color.
api.repair({}, { keep: { color: 'text' } });
// @ts-expect-error A color of your own needs paint.
api.check({ colors: { coral: { use: 'fill', light: 'auto' } } });
// @ts-expect-error A color of your own needs a use.
api.check({ colors: { coral: 'auto' } });
// @ts-expect-error A list must be named chart or hue.
api.check({ colors: { primary: ['#123'] } });
// @ts-expect-error An unknown name needs a color of your own.
api.check({ colors: { canvass: '#fff' } });
// @ts-expect-error The product supplies the base.
lx.control.preferences.theme.check({ extends: './base.json' });
// @ts-expect-error Schema hints belong to files on disk.
lx.control.preferences.theme.check({ $schema: 'schema' });
// @ts-expect-error A ground names its look.
lx.control.preferences.theme.check({ colors: { canvas: 'white' } });
// @ts-expect-error The chart is a single list.
lx.control.preferences.theme.check({ colors: { 'chart-1': 'red' } });
const language: Live<string> = lx.app.language;
// @ts-expect-error Layout follows the View's viewport.
lx.device.orientation;
const network: Live<NetworkInfo> = lx.network.status;
const networkNow: NetworkInfo = lx.network.status.get();
// @ts-expect-error status is read with get(), synchronously
lx.network.status().then(() => {});
// @ts-expect-error follow connectivity through status.watch
lx.network.watch(() => {});
export type NetworkGate = [typeof network, typeof networkNow];
export type LiveGate = [typeof appearance, typeof appearancePreference, typeof contrastPreference, typeof theme, typeof language];

// A framework-called callback returns `unknown`: expression bodies and async callbacks both fit.
const languages: string[] = [];
lx.app.language.watch(language => languages.push(language));
lx.network.status.watch(async () => {});
updates.pending.watch(info => info?.version);
