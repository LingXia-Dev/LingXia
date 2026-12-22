import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxLog } from '../../app/LxLog';
import { display } from '@kit.ArkUI';
import { call } from '@kit.TelephonyKit';
import { vibrator } from '@kit.SensorServiceKit';
import liblingxia from 'liblingxia.so';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Device';

export interface ScreenInfo {
  width: number;
  height: number;
  scale: number;
}

const DEFAULT_SCREEN_INFO: ScreenInfo = {
  width: 360,
  height: 640,
  scale: 2.0
};

// Each touch kind's preset effects, lightest first; a device plays the first it supports.
const SELECTION_EFFECTS: string[] = ['haptic.clock.timer', 'haptic.effect.soft'];
const SHORT_EFFECTS: string[] = ['haptic.effect.sharp', 'haptic.effect.hard'];
// Played when a device has none of a kind's presets.
const SELECTION_FALLBACK_MS = 10;
const SHORT_FALLBACK_MS = 25;
const LONG_VIBRATION_MS = 400;

function supportedEffect(candidates: string[]): string | undefined {
  for (const effectId of candidates) {
    try {
      if (vibrator.isSupportEffectSync(effectId)) {
        return effectId;
      }
    } catch (_) {
      // A query the device rejects counts as unsupported.
    }
  }
  return undefined;
}

export class LxAppDevice {
  private static selectionEffect: string | undefined | null = null;
  private static shortEffect: string | undefined | null = null;

  /**
   * `kind` is "selection" (the lightest tick), "short" (a crisp click) or "long" (a long buzz).
   * Selection and short are touch feedback, so the system's touch-feedback setting applies to them.
   */
  public static haptics(kind: string): void {
    let effect: vibrator.VibrateEffect;
    let usage: vibrator.Usage = 'touch';
    if (kind === 'long') {
      effect = { type: 'time', duration: LONG_VIBRATION_MS };
      usage = 'physicalFeedback';
    } else {
      const selection = kind === 'selection';
      if (selection && LxAppDevice.selectionEffect === null) {
        LxAppDevice.selectionEffect = supportedEffect(SELECTION_EFFECTS);
      } else if (!selection && LxAppDevice.shortEffect === null) {
        LxAppDevice.shortEffect = supportedEffect(SHORT_EFFECTS);
      }
      const effectId = selection ? LxAppDevice.selectionEffect : LxAppDevice.shortEffect;
      effect = effectId
        ? { type: 'preset', effectId: effectId, count: 1 }
        : { type: 'time', duration: selection ? SELECTION_FALLBACK_MS : SHORT_FALLBACK_MS };
    }
    vibrator.startVibration(effect, { id: 0, usage: usage }).catch((error: Error) => {
      LxLog.e(TAG, `Failed to play haptics '${kind}': ${error.message}`);
    });
  }

  public static getScreenInfo(callbackId: string): void {
    try {
      const defaultDisplay = display.getDefaultDisplaySync();

      const screenInfo: ScreenInfo = {
        width: Math.round(defaultDisplay.width / defaultDisplay.densityPixels),
        height: Math.round(defaultDisplay.height / defaultDisplay.densityPixels),
        scale: defaultDisplay.densityPixels
      };

      hilog.info(DOMAIN, TAG, `Screen info: ${screenInfo.width}x${screenInfo.height}, scale: ${screenInfo.scale}`);

      const success: boolean = liblingxia.onCallback(callbackId, true, JSON.stringify(screenInfo));
      if (!success) {
        LxLog.e(TAG, `Failed to send screen info callback for ID: ${callbackId}`);
      }
    } catch (error) {
      LxLog.e(TAG, `Failed to get screen info: ${error}`);
      liblingxia.onCallback(callbackId, false, JSON.stringify(DEFAULT_SCREEN_INFO));
    }
  }

  public static makePhoneCall(phoneNumber: string): void {
    try {
      hilog.info(DOMAIN, TAG, `Phone call requested: ${phoneNumber}`);

      call.makeCall(phoneNumber, (err) => {
        if (err) {
          LxLog.e(TAG, `Failed to make call: ${err.code} - ${err.message}`);
        } else {
          hilog.info(DOMAIN, TAG, `Successfully opened dialer for: ${phoneNumber}`);
        }
      });
    } catch (error) {
      LxLog.e(TAG, `Failed to make phone call: ${error}`);
    }
  }
}
