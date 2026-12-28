import { webview } from '@kit.ArkWeb';
import { LxLog } from '../app/LxLog';

const TAG = 'LingXia.WebFlowData';

/**
 * ArkWeb keeps a site's service worker and Cache Storage until the app ends, and nothing clears
 * them: the next sign-in there would run under a worker that an earlier view left. So no view of the
 * one incognito store has either. Storage buckets are a second door to Cache Storage. Inside a
 * worker of the page the caches stay in reach.
 */
export const NO_LASTING_STORES: string = `(function () {
  var drop = function (from, name) { try { delete from[name]; } catch (_) {} };
  drop(Navigator.prototype, 'serviceWorker');
  drop(Navigator.prototype, 'storageBuckets');
  drop(window, 'caches');
  drop(Window.prototype, 'caches');
})();`;

/** What an incognito view runs in every document and frame, before the site's own scripts. */
export function incognitoScripts(incognito: boolean): Array<ScriptItem> {
  const script: ScriptItem = { script: NO_LASTING_STORES, scriptRules: ['*'] };
  return incognito ? [script] : [];
}

class FlowState {
  ended: boolean = false;
  onScreen: boolean = true;
}

// A hidden view can still use the shared store until its flow ends.
const flows: Map<webview.WebviewController, FlowState> = new Map();

/**
 * ArkWeb shares one incognito store across the app. Clearing it for the first load
 * also signs out every other incognito view.
 */
export function loadWebFlow(view: webview.WebviewController, url: string): void {
  const open = flows.get(view);
  if (open) {
    open.onScreen = true;
    view.loadUrl(url);
    return;
  }
  clearIncognitoData();
  view.loadUrl(url);
  flows.set(view, new FlowState());
}

/** The web flow in `view` ended. */
export function endWebFlow(view: webview.WebviewController): void {
  const flow = flows.get(view);
  if (flow) {
    flow.ended = true;
    settle(view, flow);
  }
}

/** `view` left the screen: a hidden one comes back, and an ended one can write no more. */
export function leaveWebFlow(view: webview.WebviewController): void {
  const flow = flows.get(view);
  if (flow) {
    flow.onScreen = false;
    settle(view, flow);
  }
}

/**
 * The next incognito view must not find the account. A web flow started meanwhile keeps its session,
 * and clears the store when it is over itself.
 */
function settle(view: webview.WebviewController, flow: FlowState): void {
  if (!flow.ended || flow.onScreen) {
    return;
  }
  flows.delete(view);
  if (flows.size === 0) {
    clearIncognitoData();
  }
}

/**
 * All that ArkWeb clears for incognito alone. It documents no way to clear IndexedDB, has none for
 * service workers and Cache Storage (`NO_LASTING_STORES`), and clears its HTTP cache and HTTP
 * passwords only together with those of the browser's tabs.
 */
function clearIncognitoData(): void {
  attempt('cookies', () => webview.WebCookieManager.clearAllCookiesSync(true));
  attempt('web storage', () => webview.WebStorage.deleteAllData(true));
  attempt('location permissions', () => webview.GeolocationPermissions.deleteAllGeolocation(true));
}

function attempt(what: string, clear: () => void): void {
  try {
    clear();
  } catch (error) {
    LxLog.e(TAG, `failed to clear incognito ${what}: ${error}`);
  }
}
