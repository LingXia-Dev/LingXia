import { webview } from '@kit.ArkWeb';
import { onCallback } from 'liblingxia.so';
import { LxLog } from '../app/LxLog';

const TAG = 'LingXia.WebSharedData';

/**
 * Clears what ArkWeb keeps for every view that is not incognito, the browser's tabs and the lxapps'
 * pages: the HTTP cache, or the cookies and web storage. It has no call for service workers.
 */
export function clearSharedWebData(what: string, callbackId: string): void {
  clear(what).then(() => {
    onCallback(callbackId, true, '');
  }).catch((error: Error) => {
    LxLog.e(TAG, `failed to clear ${what}: ${error.message}`);
    onCallback(callbackId, false, '1000');
  });
}

async function clear(what: string): Promise<void> {
  if (what === 'cache') {
    webview.WebviewController.removeAllCache(true);
    return;
  }
  webview.WebStorage.deleteAllData();
  webview.WebCookieManager.clearAllCookiesSync();
  // Else ArkWeb writes it to the disk later, and an app ended before then has the cookies back.
  await webview.WebCookieManager.saveCookieAsync();
}
