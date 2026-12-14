import { common, Want } from '@kit.AbilityKit';
import { deviceInfo } from '@kit.BasicServicesKit';
import { mdns } from '@kit.NetworkKit';
import * as nativeLib from 'liblingxia.so';
import { LxLog } from '../app/LxLog';

const TAG = 'LingXia.DevPairing';
const SERVICE_TYPE = '_lingxia-dev._tcp';

interface DevPairingNativeApi {
  devPairingInitStorage?: (fallbackDir: string) => void;
  devPairingSetDeviceName?: (name: string) => void;
  devPairingInjectUsbBootstrap?: (token: string) => void;
  devPairingSnapshot?: () => string;
  devPairingUpdateDiscovered?: (json: string) => boolean;
  devPairingRemoveDiscovered?: (serviceName: string) => void;
  devPairingUnpair?: (cliId: string) => string;
  devPairingStartPin?: () => string;
  devPairingCancelPin?: () => void;
  devPairingStatus?: () => number;
}

const nativeApi: DevPairingNativeApi = nativeLib as DevPairingNativeApi;

/**
 * HarmonyOS mobile dev-bridge pairing manager:
 * - Storage init + USB `lxDevBootstrap` Want extraction
 * - `@kit.NetworkKit` mDNS discovery for `_lingxia-dev._tcp`
 *
 * In release builds without `dev-bridge`, native N-API exports are absent and
 * every entry point is a silent no-op.
 */
export class DevPairingManager {
  private static bootstrapped: boolean = false;
  private static browsing: boolean = false;
  private static appContext: common.Context | null = null;
  private static discovery: mdns.DiscoveryService | null = null;

  static isAvailable(): boolean {
    return typeof nativeApi.devPairingInitStorage === 'function';
  }

  static pairingStatus(): number {
    if (typeof nativeApi.devPairingStatus === 'function') {
      try {
        return nativeApi.devPairingStatus();
      } catch (_) {
        return 0;
      }
    }
    return 0;
  }

  static bootstrap(context: common.Context): void {
    if (!DevPairingManager.isAvailable() || DevPairingManager.bootstrapped) {
      return;
    }
    DevPairingManager.bootstrapped = true;
    try {
      const dir = `${context.filesDir}/lingxia`;
      nativeApi.devPairingInitStorage?.(dir);
      const name = deviceInfo.marketName || deviceInfo.productModel || 'HarmonyOS';
      nativeApi.devPairingSetDeviceName?.(name);
    } catch (err) {
      LxLog.w(TAG, `bootstrap failed: ${JSON.stringify(err)}`);
    }
  }

  static startBrowsing(context: common.Context): void {
    DevPairingManager.appContext = context;
    if (!DevPairingManager.isAvailable() || DevPairingManager.browsing) {
      return;
    }
    DevPairingManager.browsing = true;
    try {
      const discovery = mdns.createDiscoveryService(context, SERVICE_TYPE);
      DevPairingManager.discovery = discovery;
      discovery.on('serviceFound', (info: mdns.LocalServiceInfo) => {
        mdns.resolveLocalService(context, info).then((resolved: mdns.LocalServiceInfo) => {
          const attrs = resolved.serviceAttribute ?? [];
          const txt = (key: string): string => {
            const found = attrs.find((a) => a.key === key);
            if (!found || !found.value) { return ''; }
            let out = '';
            for (let i = 0; i < found.value.length; i++) {
              out += String.fromCharCode(found.value[i]);
            }
            return out;
          };
          const txtIp = txt('ip');
          const rawAddr = resolved.host?.address ?? '';
          const addr = txtIp.length > 0 ? txtIp : rawAddr;
          const port = resolved.host?.port ?? 0;
          if (!addr || addr.startsWith('fe80:') || port <= 0) { return; }
          const payload = JSON.stringify({
            serviceName: resolved.serviceName,
            cliId: txt('cli'),
            hostId: txt('host'),
            project: txt('project'),
            protocolVersion: parseInt(txt('v'), 10) || 0,
            pairingOpen: txt('pair') === '1',
            addrs: [addr],
            port: port,
          });
          nativeApi.devPairingUpdateDiscovered?.(payload);
        }).catch(() => {});
      });
      discovery.on('serviceLost', (info: mdns.LocalServiceInfo) => {
        nativeApi.devPairingRemoveDiscovered?.(info.serviceName);
      });
      discovery.startSearchingMDNS();
    } catch (err) {
      LxLog.w(TAG, `mDNS discovery failed: ${JSON.stringify(err)}`);
      DevPairingManager.browsing = false;
    }
  }

  static refreshBrowsing(): void {
    if (!DevPairingManager.isAvailable()) {
      return;
    }
    try {
      DevPairingManager.discovery?.stopSearchingMDNS();
    } catch (_) {}
    DevPairingManager.discovery = null;
    DevPairingManager.browsing = false;
    if (DevPairingManager.appContext) {
      DevPairingManager.startBrowsing(DevPairingManager.appContext);
    }
  }

  static handleWant(want: Want): boolean {
    if (!DevPairingManager.isAvailable() || !want) {
      return false;
    }
    let handled = false;
    const params = want.parameters;
    if (params && typeof params['lxDevBootstrap'] === 'string') {
      const token = (params['lxDevBootstrap'] as string).trim();
      if (token.length > 0) {
        nativeApi.devPairingInjectUsbBootstrap?.(token);
        LxLog.i(TAG, 'Injected USB dev bootstrap token from Want');
        handled = true;
      }
    }
    return handled;
  }

  static snapshotJson(): string {
    return nativeApi.devPairingSnapshot?.() ?? '{}';
  }

  static unpair(cliId: string): string {
    return nativeApi.devPairingUnpair?.(cliId) ?? '{"ok":false,"error":"unavailable"}';
  }

  static startPin(): string {
    DevPairingManager.refreshBrowsing();
    return nativeApi.devPairingStartPin?.() ?? '';
  }

  static cancelPin(): void {
    nativeApi.devPairingCancelPin?.();
  }
}
