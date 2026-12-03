import { window } from '@kit.ArkUI';
import { image } from '@kit.ImageKit';
import { util } from '@kit.ArkTS';
import { BusinessError } from '@kit.BasicServicesKit';
import { onCallback } from 'liblingxia.so';
import { Lingxia } from './Lingxia';
import { LxLog } from './LxLog';
import { GpuPages } from '../view/GpuPages';

const TAG = 'LingXia.AppScreenshot';

/// Envelope shape sent back to Rust via `onCallback(_, true, JSON)`. ArkTS
/// strict mode (arkts-no-untyped-obj-literals) forbids ad-hoc object
/// literals at call sites; declaring the interface gives every literal
/// an explicit type.
interface CapturedSurface {
  handle: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

interface ScreenshotEnvelope {
  ok: boolean;
  data?: string;
  error?: string;
  surfaces?: CapturedSurface[];
}

/** GPU pages on screen: the window snapshot leaves their XComponent surfaces out, so native
 *  draws each page's newest frame in beneath the snapshot. */
function gpuSurfaces(): CapturedSurface[] {
  const surfaces: CapturedSurface[] = [];
  for (const page of GpuPages.all()) {
    const rect = page.onScreen;
    if (rect !== null) {
      const surface: CapturedSurface = {
        handle: page.token, x: Math.round(rect.x), y: Math.round(rect.y),
        width: Math.round(rect.width), height: Math.round(rect.height)
      };
      surfaces.push(surface);
    }
  }
  return surfaces;
}

/** Snapshots retaken while the window is mid-rotation, `SETTLE_PAUSE_MS` apart (about 1.5 s). */
const SETTLE_ATTEMPTS = 30;
const SETTLE_PAUSE_MS = 50;

function atWindowSize(win: window.Window, pixelMap: image.PixelMap): boolean {
  try {
    const rect = win.getWindowProperties().windowRect;
    const size = pixelMap.getImageInfoSync().size;
    const settled = size.width === rect.width && size.height === rect.height;
    if (!settled) {
      LxLog.d(TAG, `capture ${size.width}x${size.height} is not the window's ${rect.width}x${rect.height}`);
    }
    return settled;
  } catch (_) {
    return true;
  }
}

/**
 * Capture a PNG snapshot of the host app's main window. Always
 * delivers an envelope JSON via `onCallback(callbackId, true, "<json>")` —
 * `{ok:true,data:"<b64>"}` on success, `{ok:false,error:"<msg>"}` on
 * failure. The `success=false` branch of
 * `lingxia/src/ffi/harmony.rs::on_callback` tries to parse data as a u32
 * error code and discards anything else, which would collapse our
 * diagnostic messages into BusinessError(1000). Always-true + envelope
 * side-steps that limitation.
 *
 * Counterpart of Android's `com.lingxia.app.AppScreenshot.captureWindow`.
 */
export function captureAppScreenshot(callbackIdStr: string): boolean {
  const deliverEnvelope = (envelope: ScreenshotEnvelope): void => {
    try {
      onCallback(callbackIdStr, true, JSON.stringify(envelope));
    } catch (callbackError) {
      LxLog.e(TAG, `Failed to deliver app screenshot envelope: ${callbackError}`);
    }
  };
  const fail = (reason: string): boolean => {
    const envelope: ScreenshotEnvelope = { ok: false, error: reason };
    deliverEnvelope(envelope);
    return false;
  };

  const pack = (pixelMap: image.PixelMap): void => {
    try {
      const packer = image.createImagePacker();
      const opts: image.PackingOption = { format: 'image/png', quality: 100 };
      packer.packing(
        pixelMap,
        opts,
        (packError: BusinessError | null, buffer: ArrayBuffer) => {
          try {
            if (packError && packError.code !== 0) {
              fail(`PNG packing failed: code=${packError.code} msg=${packError.message}`);
              return;
            }
            const b64 = new util.Base64Helper().encodeToStringSync(new Uint8Array(buffer));
            const envelope: ScreenshotEnvelope = { ok: true, data: b64, surfaces: gpuSurfaces() };
            deliverEnvelope(envelope);
          } finally {
            try { packer.release(); } catch (_) { /* ignore */ }
            try { pixelMap.release(); } catch (_) { /* ignore */ }
          }
        }
      );
    } catch (packerError) {
      try { pixelMap.release(); } catch (_) { /* ignore */ }
      fail(`Failed to create image packer: ${packerError}`);
    }
  };

  const capture = (win: window.Window, attempt: number): void => {
    try {
      win.snapshot((snapshotErr: BusinessError, pixelMap: image.PixelMap) => {
        if (snapshotErr && snapshotErr.code !== 0) {
          fail(`window.snapshot failed: code=${snapshotErr.code} msg=${snapshotErr.message}`);
          return;
        }
        if (!pixelMap) {
          fail('window.snapshot returned no PixelMap');
          return;
        }
        // A rotation animates the window through sizes it never lays out at: such a capture is
        // neither the old nor the new window, so wait for the one at the window's own size.
        if (attempt < SETTLE_ATTEMPTS && !atWindowSize(win, pixelMap)) {
          try { pixelMap.release(); } catch (_) { /* ignore */ }
          setTimeout(() => capture(win, attempt + 1), SETTLE_PAUSE_MS);
          return;
        }
        pack(pixelMap);
      });
    } catch (snapshotThrow) {
      fail(`window.snapshot threw: ${snapshotThrow}`);
    }
  };

  // BusinessError convention in OHOS varies: some APIs pass `null` on
  // success, others pass `{code:0, message:''}`. Always treat code 0 as
  // success to handle both shapes.
  const snap = (err: BusinessError, win: window.Window): void => {
    if (err && err.code !== 0) {
      fail(`window lookup failed: code=${err.code} msg=${err.message}`);
      return;
    }
    capture(win, 0);
  };

  try {
    const ctx = Lingxia.context;
    if (!ctx) {
      return fail('LxApp UIAbility context is not available');
    }
    // The last window is the dev mark or a float when one is up; the app lives in the main window.
    const stage = Lingxia.windowStage;
    if (stage) {
      stage.getMainWindow(snap);
    } else {
      window.getLastWindow(ctx, snap);
    }
    return true;
  } catch (error) {
    return fail(`captureAppScreenshot threw: ${error}`);
  }
}
