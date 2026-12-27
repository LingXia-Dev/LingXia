import { webview } from '@kit.ArkWeb';

const WEB = "!['about:', 'lx:', 'lingxia:'].includes(location.protocol)";
const PAINTED =
  `(performance.getEntriesByType('paint').length > 0 || document.readyState === 'complete') && ${WEB}`;

/**
 * Whether a web document lies in the view and has painted: white comes under the first one then,
 * not before, so that a dark document does not flash while its styles load. Over white the engine
 * paints its own dark canvas for a document that declares `color-scheme: dark`. The engine's event
 * for the first paint waits for content, so a document that paints only a colour is asked; once it
 * has loaded, its styles are there.
 */
export async function hasPaintedDocument(
  controller: webview.WebviewController,
  paints: boolean = false
): Promise<boolean> {
  try {
    return await controller.runJavaScript(paints ? WEB : PAINTED) === 'true';
  } catch (_) {
    return false;
  }
}
