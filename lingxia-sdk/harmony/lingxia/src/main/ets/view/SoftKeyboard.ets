import { UIContext, window } from '@kit.ArkUI';
import { inputMethod } from '@kit.IMEKit';
import { LxLog } from '../app/LxLog';

const TAG = 'LingXia.Keyboard';
/** As long as the keyboard's way out may take. */
const CLOSING_MS = 500;

let closedAt: number = 0;
let refused: boolean = false;

/**
 * Back's first rule: the on-screen keyboard over the window of `context` closes and takes Back; the
 * field keeps its focus. ArkUI asks only its own inputs, and nothing before the edge swipe.
 */
export function backClosesKeyboard(context: UIContext): boolean {
  if (refused) {
    // It cannot be closed from here: Back must not end at it for good.
    refused = false;
    return false;
  }
  try {
    const name: string | undefined = context.getWindowName();
    if (!name || window.findWindow(name).getWindowAvoidArea(window.AvoidAreaType.TYPE_KEYBOARD).bottomRect.height <= 0) {
      return false;
    }
    closedAt = Date.now();
    inputMethod.getController().hideTextInput().catch((error: Error) => {
      refused = true;
      LxLog.w(TAG, `keyboard stays: ${error.message}`);
    });
    return true;
  } catch (error) {
    LxLog.w(TAG, `keyboard unknown: ${error}`);
    return false;
  }
}

/** What opens over a page hides its keyboard; the editor keeps its focus for when that closes. */
export function hideKeyboard(): void {
  try {
    inputMethod.getController().hideTextInput().catch(() => {});
  } catch (_) {
  }
}

/** Whether a keyboard that hides now does so because of Back. */
export function closedByBack(): boolean {
  return Date.now() - closedAt < CLOSING_MS;
}
