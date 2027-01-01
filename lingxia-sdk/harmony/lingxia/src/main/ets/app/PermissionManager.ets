import { hilog } from '@kit.PerformanceAnalysisKit';
import { abilityAccessCtrl, bundleManager, Permissions } from '@kit.AbilityKit';
import common from '@ohos.app.ability.common';
import { onCallback } from 'liblingxia.so';
import { LxLog } from './LxLog';
import { PermissionFeature, PermissionGates, PermissionOutcome } from './PermissionGate';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Permission';

// Harmony PermissionResult code for PERMISSION_GRANTED.
function permissionGrantedCode(): number {
  return 0;
}

interface DevicePermissionSpec {
  feature: PermissionFeature;
  perms: Permissions[];
  anyIsEnough: boolean;
}

export class PermissionManager {
  private static context: common.UIAbilityContext | null = null;

  public static initialize(context: common.UIAbilityContext): void {
    PermissionManager.context = context;
  }

  public static hasContext(): boolean {
    return PermissionManager.context !== null;
  }

  public static async ensureCameraAccess(feature: PermissionFeature, includeMicrophone: boolean): Promise<boolean> {
    const required: Permissions[] = ['ohos.permission.CAMERA' as Permissions];
    if (includeMicrophone) {
      required.push('ohos.permission.MICROPHONE' as Permissions);
    }
    const granted = await PermissionManager.ensurePermissions(required, feature);
    if (!granted) {
      hilog.warn(DOMAIN, TAG, 'Camera/microphone permission not granted');
    }
    return granted;
  }

  public static async ensureMicrophoneAccess(): Promise<boolean> {
    const granted = await PermissionManager.ensurePermissions([
      'ohos.permission.MICROPHONE' as Permissions
    ], PermissionFeature.MICROPHONE);
    if (!granted) {
      hilog.warn(DOMAIN, TAG, 'Microphone permission not granted');
    }
    return granted;
  }

  public static async ensureMediaWriteAccess(): Promise<boolean> {
    const granted = await PermissionManager.ensurePermissions([
      'ohos.permission.WRITE_IMAGEVIDEO' as Permissions
    ], PermissionFeature.SAVE_MEDIA);
    if (!granted) {
      hilog.warn(DOMAIN, TAG, 'Media write permission not granted');
    }
    return granted;
  }

  public static async ensureLocationAccess(
    feature: PermissionFeature = PermissionFeature.LOCATION
  ): Promise<boolean> {
    const permissions: Permissions[] = [
      'ohos.permission.LOCATION' as Permissions,
      'ohos.permission.APPROXIMATELY_LOCATION' as Permissions
    ];
    const ctx = PermissionManager.context;
    if (!ctx) {
      hilog.warn(DOMAIN, TAG, 'ensureLocationAccess called before context is ready');
      return false;
    }

    if (PermissionManager.holdsAny(permissions)) {
      return true;
    }

    const grantedAll = await PermissionManager.ensurePermissions(permissions, feature, true);
    if (grantedAll) {
      return true;
    }

    const grantedAny = PermissionManager.holdsAny(permissions);
    if (!grantedAny) {
      hilog.warn(DOMAIN, TAG, 'Location permission not granted');
    }
    return grantedAny;
  }

  public static requestLocationPermission(callbackId: string): boolean {
    const id = String(callbackId ?? '').trim();
    if (!id) {
      hilog.warn(DOMAIN, TAG, 'requestLocationPermission: missing callbackId');
      return false;
    }

    (async () => {
      try {
        const granted: boolean = await PermissionManager.ensureLocationAccess();
        if (granted) {
          onCallback(id, true, '{}');
        } else {
          onCallback(id, false, '3002');
        }
        hilog.info(DOMAIN, TAG, `requestLocationPermission result: ${granted}`);
      } catch (error) {
        const message = String(error);
        LxLog.e(TAG, `requestLocationPermission failed: ${message}`);
        onCallback(id, false, '1000');
      }
    })();

    return true;
  }

  public static async ensureWifiAccess(): Promise<boolean> {
    const ctx = PermissionManager.context;
    if (!ctx) {
      hilog.warn(DOMAIN, TAG, 'ensureWifiAccess called before context is ready');
      return false;
    }

    // Request both GET and SET WiFi permissions
    const wifiPermissionsGranted = await PermissionManager.ensurePermissions([
      'ohos.permission.GET_WIFI_INFO' as Permissions,
      'ohos.permission.SET_WIFI_INFO' as Permissions
    ], PermissionFeature.WIFI);
    if (!wifiPermissionsGranted) {
      hilog.warn(DOMAIN, TAG, 'WiFi permissions not granted');
      return false;
    }

    const locationGranted = await PermissionManager.ensureLocationAccess(PermissionFeature.WIFI);
    if (!locationGranted) {
      hilog.warn(DOMAIN, TAG, 'WiFi location permission not granted');
      return false;
    }
    return true;
  }

  private static holdsAny(permissions: Permissions[]): boolean {
    return permissions.some((permission: Permissions) => PermissionManager.holds(permission));
  }

  /** [anyIsEnough]: one granted permission satisfies the request (precise vs approximate location). */
  public static async ensurePermissions(
    permissions: Permissions[],
    feature: PermissionFeature,
    anyIsEnough: boolean = false
  ): Promise<boolean> {
    if (!permissions || permissions.length === 0) {
      return true;
    }
    const ctx = PermissionManager.context;
    if (!ctx) {
      hilog.warn(DOMAIN, TAG, 'ensurePermissions called before context is ready');
      return false;
    }

    const missing = permissions.filter((permission: Permissions) => !PermissionManager.holds(permission));
    if (missing.length === 0) {
      return true;
    }

    const blocked = missing.some((permission: Permissions) =>
      PermissionManager.statusOf(permission) === abilityAccessCtrl.PermissionStatus.DENIED);
    return PermissionGates.run(ctx, feature, missing, blocked, () => {
      // Harmony never re-shows a denied prompt; with a gate deciding to go
      // ahead, offer the system re-grant sheet instead of failing silently.
      return blocked && PermissionGates.isGated()
        ? PermissionManager.requestOnSetting(ctx, missing, anyIsEnough)
        : PermissionManager.requestPermissions(ctx, missing, anyIsEnough);
    });
  }

  /** Whether the app's module.json5 declares them all; the system grants no other. */
  public static declares(permissions: Permissions[]): boolean {
    try {
      const declared = bundleManager.getBundleInfoForSelfSync(
        bundleManager.BundleFlag.GET_BUNDLE_INFO_WITH_REQUESTED_PERMISSION).reqPermissionDetails;
      return permissions.every((permission: Permissions) =>
        declared.some((detail: bundleManager.ReqPermissionDetail) => detail.name === permission));
    } catch (error) {
      LxLog.e(TAG, `requested permissions unknown: ${String(error)}`);
      return false;
    }
  }

  public static async isGranted(permission: Permissions): Promise<boolean> {
    return PermissionManager.holds(permission);
  }

  /** Asked of the system each time: the person changes it in Settings while the app runs. */
  private static statusOf(permission: Permissions): abilityAccessCtrl.PermissionStatus {
    try {
      return abilityAccessCtrl.createAtManager().getSelfPermissionStatus(permission);
    } catch (error) {
      LxLog.w(TAG, `status of ${permission} unknown: ${String(error)}`);
      return abilityAccessCtrl.PermissionStatus.INVALID;
    }
  }

  private static holds(permission: Permissions): boolean {
    return PermissionManager.statusOf(permission) === abilityAccessCtrl.PermissionStatus.GRANTED;
  }

  private static outcomeOf(results: number[], count: number, anyIsEnough: boolean): PermissionOutcome {
    const grantedCode = permissionGrantedCode();
    const grantedCount = results.filter((code: number) => code === grantedCode).length;
    if (results.length === count && (anyIsEnough ? grantedCount > 0 : grantedCount === count)) {
      return PermissionOutcome.GRANTED;
    }
    // -1 is a user denial, which Harmony never prompts for again.
    return results.some((code: number) => code === -1)
      ? PermissionOutcome.DENIED_PERMANENTLY
      : PermissionOutcome.DENIED;
  }

  private static async requestOnSetting(
    context: common.UIAbilityContext,
    permissions: Permissions[],
    anyIsEnough: boolean
  ): Promise<PermissionOutcome> {
    try {
      const atManager = abilityAccessCtrl.createAtManager();
      const results = await atManager.requestPermissionOnSetting(context, permissions);
      const outcome = PermissionManager.outcomeOf(results as number[], permissions.length, anyIsEnough);
      return outcome === PermissionOutcome.GRANTED ? outcome : PermissionOutcome.DENIED_PERMANENTLY;
    } catch (error) {
      LxLog.e(TAG, `requestPermissionOnSetting failed: ${String(error)}`);
      return PermissionOutcome.DENIED_PERMANENTLY;
    }
  }

  private static async requestPermissions(
    context: common.UIAbilityContext,
    permissions: Permissions[],
    anyIsEnough: boolean
  ): Promise<PermissionOutcome> {
    try {
      const atManager = abilityAccessCtrl.createAtManager();
      const result = await atManager.requestPermissionsFromUser(context, permissions);
      if (!result || !Array.isArray(result.authResults)) {
        return PermissionOutcome.DENIED;
      }
      return PermissionManager.outcomeOf(result.authResults, permissions.length, anyIsEnough);
    } catch (error) {
      LxLog.e(TAG, `requestPermissionsFromUser failed: ${String(error)}`);
      return PermissionOutcome.DENIED;
    }
  }

  private static devicePermissionSpec(name: string): DevicePermissionSpec | null {
    if (name === 'camera') {
      return { feature: PermissionFeature.CAMERA, perms: ['ohos.permission.CAMERA'], anyIsEnough: false };
    }
    if (name === 'microphone') {
      return { feature: PermissionFeature.MICROPHONE, perms: ['ohos.permission.MICROPHONE'], anyIsEnough: false };
    }
    if (name === 'location') {
      return {
        feature: PermissionFeature.LOCATION,
        perms: ['ohos.permission.APPROXIMATELY_LOCATION', 'ohos.permission.LOCATION'],
        anyIsEnough: true
      };
    }
    if (name === 'photos') {
      return { feature: PermissionFeature.SAVE_MEDIA, perms: ['ohos.permission.WRITE_IMAGEVIDEO'], anyIsEnough: false };
    }
    return null;
  }

  /** This app's page in Settings, where the person changes its permissions and notifications. */
  public static async openSettings(): Promise<void> {
    const ctx = PermissionManager.context as common.UIAbilityContext | null;
    if (!ctx) {
      throw new Error('no ability context');
    }
    await ctx.startAbility({
      bundleName: 'com.huawei.hmos.settings',
      abilityName: 'com.huawei.hmos.settings.MainAbility',
      uri: 'application_info_entry',
      parameters: { pushParams: ctx.abilityInfo.bundleName }
    });
  }

  public static async getDevicePermissionState(name: string): Promise<string> {
    const spec = PermissionManager.devicePermissionSpec(name);
    if (!spec) {
      return 'denied';
    }
    const statuses = spec.perms.map((perm: Permissions) => PermissionManager.statusOf(perm));
    const granted = (status: abilityAccessCtrl.PermissionStatus): boolean =>
      status === abilityAccessCtrl.PermissionStatus.GRANTED;
    if (spec.anyIsEnough ? statuses.some(granted) : statuses.every(granted)) {
      return 'granted';
    }
    return statuses.some((status: abilityAccessCtrl.PermissionStatus) =>
      status === abilityAccessCtrl.PermissionStatus.NOT_DETERMINED) ? 'default' : 'denied';
  }

  public static async requestDevicePermissionState(name: string): Promise<string> {
    const spec = PermissionManager.devicePermissionSpec(name);
    if (!spec) {
      return 'denied';
    }
    await PermissionManager.ensurePermissions(spec.perms, spec.feature, spec.anyIsEnough);
    return PermissionManager.getDevicePermissionState(name);
  }
}
