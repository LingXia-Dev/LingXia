import { webview } from '@kit.ArkWeb';
import { LxLog } from '../app/LxLog';

const TAG = 'LingXia.WebDocumentData';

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

class SignIn {
  ended: boolean = false;
  onScreen: boolean = true;
}

// The sign-ins that are not over yet, by their web view.
const signIns: Map<webview.WebviewController, SignIn> = new Map();

/**
 * Loads a page of a sign-in. Before the first one the account of an earlier sign-in goes: ArkWeb
 * has one incognito store for the whole app, so every other incognito view is signed out too.
 */
export function loadWebDocument(view: webview.WebviewController, url: string): void {
  const open = signIns.get(view);
  if (open) {
    open.onScreen = true;
    view.loadUrl(url);
    return;
  }
  clearIncognitoData();
  view.loadUrl(url);
  signIns.set(view, new SignIn());
}

/** The document in `view` ended. */
export function endWebDocument(view: webview.WebviewController): void {
  const signIn = signIns.get(view);
  if (signIn) {
    signIn.ended = true;
    settle(view, signIn);
  }
}

/** `view` left the screen: a hidden one comes back, and an ended one can write no more. */
export function leaveWebDocument(view: webview.WebviewController): void {
  const signIn = signIns.get(view);
  if (signIn) {
    signIn.onScreen = false;
    settle(view, signIn);
  }
}

/**
 * The next incognito view must not find the account. A sign-in opened meanwhile keeps its session,
 * and clears the store when it is over itself.
 */
function settle(view: webview.WebviewController, signIn: SignIn): void {
  if (!signIn.ended || signIn.onScreen) {
    return;
  }
  signIns.delete(view);
  if (signIns.size === 0) {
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
