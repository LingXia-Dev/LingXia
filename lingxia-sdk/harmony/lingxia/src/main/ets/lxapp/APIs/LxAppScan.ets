import { USER_DISMISSED_CODE } from '../LxAppDismissal';
import { LxLog } from '../../app/LxLog';
import { scanBarcode, scanCore } from '@kit.ScanKit';
import { Lingxia } from '../../app/Lingxia';
import { onCallback } from 'liblingxia.so';
import { BusinessError } from '@kit.BasicServicesKit';
import { PermissionManager } from '../../app/PermissionManager';
import { PermissionFeature } from '../../app/PermissionGate';

const TAG = 'LingXia.Scan';

interface ScanCodePayload {
  // Accept both scanType (string or list) and scanTypes (list) for compatibility
  scanType?: string | string[];
  scanTypes?: string[];
  onlyFromCamera: boolean;
  callbackId: string | number;
}

interface ScanReply {
  scanResult: string;
  scanType: string;
}

export class LxAppScan {
  public static scanCode(payload: string): boolean {
    try {
      const options: ScanCodePayload = JSON.parse(payload || '{}');

      const hasCb = options && (typeof options.callbackId === 'string' || typeof options.callbackId === 'number');
      if (!hasCb) {
        LxLog.e(TAG, 'scanCode: invalid payload');
        return false;
      }

      const normalized: ScanCodePayload = {
        callbackId: String(options.callbackId),
        // Normalize both scanType and scanTypes into scanTypes list; empty => ALL
        scanType: options.scanType,
        scanTypes: Array.isArray(options.scanTypes) ? options.scanTypes : undefined,
        onlyFromCamera: options.onlyFromCamera !== false
      };

      LxAppScan.startScan(normalized);
      return true;
    } catch (err) {
      const message = err instanceof Error ? err.message : `${err}`;
      LxLog.e(TAG, `scanCode: failed to parse payload: ${message}`);
      return false;
    }
  }

  private static async startScan(options: ScanCodePayload): Promise<void> {
    try {
      if (!Lingxia.context) {
        onCallback(String(options.callbackId), false, '1000');
        return;
      }

      const cameraGranted: boolean = await PermissionManager.ensureCameraAccess(PermissionFeature.SCAN_CODE, false);
      if (!cameraGranted) {
        onCallback(String(options.callbackId), false, '3001');
        return;
      }

      // Configure scan options based on the requested scan types
      const scanTypes: scanCore.ScanType[] = LxAppScan.convertScanTypes(options);

      const scanOptions: scanBarcode.ScanOptions = {
        scanTypes: scanTypes,
        enableMultiMode: false,
        enableAlbum: !options.onlyFromCamera
      };

      // Start scan and normalize to a single result without using 'any' or index access
      interface ScanResultLike { originalValue?: string; value?: string; text?: string; scanType?: scanCore.ScanType; }
      const rawRes: scanBarcode.ScanResult | scanBarcode.ScanResult[] = await scanBarcode.startScanForResult(Lingxia.context, scanOptions);
      let res: ScanResultLike | undefined;
      if (Array.isArray(rawRes)) {
        for (const item of (rawRes as Array<ScanResultLike>)) { res = item; break; }
      } else {
        res = rawRes as ScanResultLike;
      }
      const text: string = (res?.originalValue ?? res?.value ?? res?.text) ?? '';
      const mappedType: string = LxAppScan.getScanTypeString((res?.scanType as scanCore.ScanType) ?? scanCore.ScanType.ALL);
      const typeOk: boolean = (res?.scanType !== undefined) ? LxAppScan.isAllowedType(res!.scanType as scanCore.ScanType, scanTypes) : false;

      if (text && typeOk) {
        const payload: ScanReply = {
          scanResult: text,
          scanType: LxAppScan.getScanTypeString(res!.scanType as scanCore.ScanType),
        };
        const out = JSON.stringify(payload);
        onCallback(String(options.callbackId), true, out);
      } else {
        onCallback(String(options.callbackId), false, '1001');
      }
    } catch (err) {
      const error = err as BusinessError;
      // Handle cancel case
      if (error.code === scanCore.ScanErrorCode.SCAN_SERVICE_CANCELED) {
        onCallback(String(options.callbackId), false, USER_DISMISSED_CODE);
      } else {
        const message = error.message || (err instanceof Error ? err.message : `${err}`);
        LxLog.e(TAG, `startScan failed: ${message}`);
        onCallback(String(options.callbackId), false, '1001');
      }
    }
  }

  private static convertScanTypes(options: ScanCodePayload): scanCore.ScanType[] {
    const tokens: string[] = [];
    const pushToken = (v: string): void => {
      const s = (v || '').trim();
      if (s) tokens.push(s);
    };
    if (Array.isArray(options.scanTypes)) {
      for (const it of options.scanTypes) { pushToken(String(it)); }
    }
    if (options.scanType !== undefined) {
      if (Array.isArray(options.scanType)) {
        for (const it of options.scanType) { pushToken(String(it)); }
      } else {
        // Allow comma/space separated, or a single token
        String(options.scanType)
          .split(/[,\s]+/)
          .forEach((it: string): void => { pushToken(it); });
      }
    }

    const result: scanCore.ScanType[] = [];
    const toKey = (raw: string): string => raw.toLowerCase().replace(/[_\-\s]/g, '');

    for (const raw of tokens) {
      const key = toKey(raw);
      if (key === 'all' || key === 'auto') {
        result.push(scanCore.ScanType.ALL);
      } else if (key === 'aztec') {
        result.push(scanCore.ScanType.AZTEC_CODE);
      } else if (key === 'code128') {
        result.push(scanCore.ScanType.CODE128_CODE);
      } else if (key === 'code39') {
        result.push(scanCore.ScanType.CODE39_CODE);
      } else if (key === 'code93') {
        result.push(scanCore.ScanType.CODE93_CODE);
      } else if (key === 'codabar') {
        result.push(scanCore.ScanType.CODABAR_CODE);
      } else if (key === 'datamatrix' || key === 'datamatrixcode') {
        result.push(scanCore.ScanType.DATAMATRIX_CODE);
      } else if (key === 'ean13') {
        result.push(scanCore.ScanType.EAN13_CODE);
      } else if (key === 'ean8') {
        result.push(scanCore.ScanType.EAN8_CODE);
      } else if (key === 'itf' || key === 'itf14') {
        result.push(scanCore.ScanType.ITF14_CODE);
      } else if (key === 'pdf417' || key === 'pdf417code') {
        result.push(scanCore.ScanType.PDF417_CODE);
      } else if (key === 'qrcode' || key === 'qr' || key === 'qrcodecode') {
        result.push(scanCore.ScanType.QR_CODE);
      } else if (key === 'upca') {
        result.push(scanCore.ScanType.UPC_A_CODE);
      } else if (key === 'upce') {
        result.push(scanCore.ScanType.UPC_E_CODE);
      }
    }

    // If nothing matched, default to ALL
    if (result.length === 0) {
      return [scanCore.ScanType.ALL];
    }
    // Deduplicate while preserving order
    const unique: scanCore.ScanType[] = [];
    const seen = new Set<number>();
    for (const item of result) {
      const v: number = item as number;
      if (!seen.has(v)) {
        unique.push(item);
        seen.add(v);
      }
    }
    return unique;
  }

  private static isOneDType(t: scanCore.ScanType): boolean {
    switch (t) {
      case scanCore.ScanType.CODABAR_CODE:
      case scanCore.ScanType.CODE39_CODE:
      case scanCore.ScanType.CODE93_CODE:
      case scanCore.ScanType.CODE128_CODE:
      case scanCore.ScanType.EAN8_CODE:
      case scanCore.ScanType.EAN13_CODE:
      case scanCore.ScanType.ITF14_CODE:
      case scanCore.ScanType.UPC_A_CODE:
      case scanCore.ScanType.UPC_E_CODE:
      case scanCore.ScanType.ONE_D_CODE:
        return true;
      default:
        return false;
    }
  }

  // Ensure the returned type is within requested whitelist
  private static isAllowedType(actual: scanCore.ScanType, allowList: scanCore.ScanType[]): boolean {
    // Allow everything when ALL is present or allowList is empty
    if (!allowList || allowList.length === 0 || allowList.indexOf(scanCore.ScanType.ALL) !== -1) {
      return true;
    }
    // Exact match allowed
    if (allowList.indexOf(actual) !== -1) {
      return true;
    }
    // ONE_D_CODE in allowList allows any 1D subtype
    if (allowList.indexOf(scanCore.ScanType.ONE_D_CODE) !== -1 && LxAppScan.isOneDType(actual)) {
      return true;
    }
    return false;
  }

  private static getScanTypeString(type: scanCore.ScanType): string {
    switch (type) {
      case scanCore.ScanType.AZTEC_CODE:
        return 'aztec';
      case scanCore.ScanType.QR_CODE:
        return 'qr_code';
      case scanCore.ScanType.DATAMATRIX_CODE:
        return 'data_matrix';
      case scanCore.ScanType.PDF417_CODE:
        return 'pdf417';
      case scanCore.ScanType.CODABAR_CODE:
        return 'codabar';
      case scanCore.ScanType.CODE39_CODE:
        return 'code_39';
      case scanCore.ScanType.CODE93_CODE:
        return 'code_93';
      case scanCore.ScanType.CODE128_CODE:
        return 'code_128';
      case scanCore.ScanType.EAN8_CODE:
        return 'ean_8';
      case scanCore.ScanType.EAN13_CODE:
        return 'ean_13';
      case scanCore.ScanType.ITF14_CODE:
        return 'itf';
      case scanCore.ScanType.UPC_A_CODE:
        return 'upc_a';
      case scanCore.ScanType.UPC_E_CODE:
        return 'upc_e';
      default:
        return 'unknown';
    }
  }
}
