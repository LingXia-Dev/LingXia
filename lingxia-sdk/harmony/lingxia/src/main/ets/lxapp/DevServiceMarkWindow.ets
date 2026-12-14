import { display, promptAction, window } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { devMark } from 'liblingxia.so';
import { Lingxia } from '../app/Lingxia';
import { LxLog } from '../app/LxLog';
import { DevPairingManager } from './DevPairingManager';

const DOMAIN = 0xA000;
const TAG = 'LingXia.DevMark';
const ROUTE = 'LingXiaDevServiceMark';
const WINDOW_NAME = 'lx_dev_service_mark';

interface PairedCliSummary {
  cliId: string;
  label?: string;
  lastAddr?: string;
}

interface DiscoveredCliSummary {
  serviceName: string;
  cliId: string;
  pairingOpen?: boolean;
  addrs: string[];
  port: number;
}

interface PairingSnapshot {
  status: string;
  deviceId: string;
  pairedClis?: PairedCliSummary[];
  discoveredClis?: DiscoveredCliSummary[];
  lastError?: string;
  activePin?: string;
  pinStatus?: string;
  pinExpiresInSecs?: number;
}

/**
 * Dev mark overlay.
 * - For prod builds on `dev` service env (`pairingStatus === 0`): full-screen
 *   touch-through `DEV` pill, non-clickable.
 * - For `dev-bridge` builds (`pairingStatus > 0`): compact left-edge status
 *   pill (`PAIR` / green dot / red dot) sized to the chip itself so the rest
 *   of the screen stays touch-through, while tapping the chip opens the native
 *   dev-pairing dialog.
 */
export class DevServiceMarkWindow {
  private static opened: boolean = false;
  private static markWindow: window.Window | null = null;
  private static interactive: boolean = false;

  /** Put the chip back above a surface sub-window that was just shown. */
  static async raise(): Promise<void> {
    const win = DevServiceMarkWindow.markWindow;
    if (!win) {
      return;
    }
    try {
      await win.showWindow();
    } catch (error) {
      LxLog.e(TAG, `raise failed: ${error}`);
    }
  }

  static async open(): Promise<void> {
    if (DevServiceMarkWindow.opened) {
      return;
    }
    let label = '';
    const pairingStatus = DevPairingManager.pairingStatus();
    try {
      label = devMark(true);
    } catch (error) {
      LxLog.e(TAG, `dev service mark failed: ${error}`);
      return;
    }
    if (label.length === 0 && pairingStatus === 0) {
      return;
    }
    const stage = Lingxia.windowStage;
    if (!stage) {
      LxLog.e(TAG, 'windowStage missing');
      return;
    }
    const interactive = pairingStatus > 0 && DevPairingManager.isAvailable();
    DevServiceMarkWindow.interactive = interactive;
    DevServiceMarkWindow.opened = true;
    try {
      const win = await stage.createSubWindowWithOptions(WINDOW_NAME, {
        title: 'DEV',
        decorEnabled: false,
        isModal: false,
        // Above float sub-windows, which use zLevel 1.
        zLevel: 10,
      });
      DevServiceMarkWindow.markWindow = win;
      await win.loadContentByName(ROUTE);
      const info = display.getDefaultDisplaySync();
      const density = info.densityPixels > 0 ? info.densityPixels : 3;
      if (interactive) {
        // Size the sub-window to the chip itself so touches everywhere else pass straight through.
        const chipW = Math.round(28 * density);
        const chipH = Math.round(68 * density);
        await win.resize(chipW, chipH);
        await win.moveWindowTo(0, Math.round((info.height - chipH) / 2));
        await win.setWindowBackgroundColor('#00000000');
        await win.setWindowFocusable(false);
        await win.setWindowTouchable(true);
      } else {
        await win.resize(info.width, info.height);
        await win.moveWindowTo(0, 0);
        await win.setWindowBackgroundColor('#00000000');
        await win.setWindowFocusable(false);
        await win.setWindowTouchable(false);
      }
      await win.showWindow();
      hilog.info(DOMAIN, TAG, 'dev service mark window shown');
    } catch (error) {
      DevServiceMarkWindow.opened = false;
      DevServiceMarkWindow.markWindow = null;
      LxLog.e(TAG, `open failed: ${error}`);
    }
  }

  static isInteractive(): boolean {
    return DevServiceMarkWindow.interactive;
  }

  static async expandForDialog(focusable: boolean = false): Promise<void> {
    const win = DevServiceMarkWindow.markWindow;
    if (!win || !DevServiceMarkWindow.interactive) { return; }
    try {
      const info = display.getDefaultDisplaySync();
      await win.resize(info.width, info.height);
      await win.moveWindowTo(0, 0);
      await win.setWindowFocusable(focusable);
    } catch (_) {}
  }

  static async collapseToChip(): Promise<void> {
    const win = DevServiceMarkWindow.markWindow;
    if (!win || !DevServiceMarkWindow.interactive) { return; }
    try {
      const info = display.getDefaultDisplaySync();
      const density = info.densityPixels > 0 ? info.densityPixels : 3;
      const chipW = Math.round(28 * density);
      const chipH = Math.round(68 * density);
      await win.setWindowFocusable(false);
      await win.resize(chipW, chipH);
      await win.moveWindowTo(0, Math.round((info.height - chipH) / 2));
    } catch (_) {}
  }
}

@CustomDialog
struct DevPairingDialog {
  controller: CustomDialogController;
  @Prop initialPairingMode: boolean = true;
  @State pairingMode: boolean = true;
  @State statusTitle: string = 'Dev · Pair';
  @State lastError: string = '';
  @State activePin: string = '';
  @State pinStatus: string = 'Searching Wi-Fi…';
  @State pairedCliId: string = '';
  @State pairedCliName: string = '';
  private initialPairedCount: number = 0;
  private pollTimer: number = -1;

  aboutToAppear(): void {
    this.pairingMode = this.initialPairingMode;
    const snap = this.readSnapshot();
    this.initialPairedCount = (snap.pairedClis ?? []).length;
    this.syncFromSnapshot(snap);
    if (this.pairingMode) {
      this.enterPinMode();
    }
    this.pollTimer = setInterval(() => {
      const s = this.readSnapshot();
      this.syncFromSnapshot(s);
      if (this.pairingMode) {
        const pairedNow = (s.pairedClis ?? []).length;
        if (pairedNow > this.initialPairedCount && !s.activePin) {
          promptAction.showToast({ message: 'Paired', duration: 2000 });
          this.closeDialog();
          return;
        }
      }
    }, 500);
  }

  aboutToDisappear(): void {
    if (this.pollTimer !== -1) {
      clearInterval(this.pollTimer);
      this.pollTimer = -1;
    }
    if (this.pairingMode) {
      DevPairingManager.cancelPin();
    }
    DevServiceMarkWindow.collapseToChip();
  }

  private readSnapshot(): PairingSnapshot {
    try {
      return JSON.parse(DevPairingManager.snapshotJson()) as PairingSnapshot;
    } catch (_) {
      return { status: 'unpaired', deviceId: '' };
    }
  }

  private syncFromSnapshot(snap: PairingSnapshot): void {
    const label = snap.status.length > 0
      ? snap.status.charAt(0).toUpperCase() + snap.status.substring(1)
      : 'Unpaired';
    this.statusTitle = this.pairingMode ? 'Dev · Pair' : `Dev · ${label}`;
    this.lastError = snap.lastError ?? '';
    if (snap.activePin) {
      this.activePin = snap.activePin;
    }
    if (snap.pinStatus) {
      this.pinStatus = snap.pinStatus;
    }
    const paired = snap.pairedClis ?? [];
    if (paired.length > 0) {
      const first = paired[0];
      this.pairedCliId = first.cliId;
      this.pairedCliName = first.label && first.label.length > 0
        ? first.label
        : first.cliId.substring(0, 8);
    } else {
      this.pairedCliId = '';
      this.pairedCliName = '';
    }
  }

  private enterPinMode(): void {
    this.pairingMode = true;
    this.statusTitle = 'Dev · Pair';
    const pin = DevPairingManager.startPin('');
    if (pin.length > 0) {
      this.activePin = pin;
    }
    this.pinStatus = 'Searching Wi-Fi…';
  }

  private closeDialog(): void {
    if (this.pollTimer !== -1) {
      clearInterval(this.pollTimer);
      this.pollTimer = -1;
    }
    if (this.pairingMode) {
      DevPairingManager.cancelPin();
      this.pairingMode = false;
    }
    DevServiceMarkWindow.collapseToChip();
    this.controller.close();
  }

  build() {
    Column({ space: 14 }) {
      Text(this.statusTitle)
        .fontSize(17)
        .fontWeight(FontWeight.Medium)
        .width('100%')

      if (this.pairingMode) {
        Text(this.activePin.length > 0 ? this.activePin : '--- ---')
          .fontSize(34)
          .fontWeight(FontWeight.Bold)
          .letterSpacing(3)
          .textAlign(TextAlign.Center)
          .width('100%')
          .padding({ top: 6, bottom: 4 })

        Text(this.pinStatus)
          .fontSize(13)
          .fontColor('#6B7280')
          .textAlign(TextAlign.Center)
          .width('100%')

        Button('Close')
          .width('100%')
          .backgroundColor('#E5E7EB')
          .fontColor('#111827')
          .onClick(() => {
            this.closeDialog();
          })
      } else {
        if (this.lastError.length > 0) {
          Text(this.lastError)
            .fontSize(12)
            .fontColor('#DC2626')
            .width('100%')
        }

        Button('Pair new host')
          .width('100%')
          .onClick(() => {
            this.enterPinMode();
          })

        if (this.pairedCliId.length > 0) {
          Button(`Unpair ${this.pairedCliName}`)
            .width('100%')
            .backgroundColor('#FEE2E2')
            .fontColor('#DC2626')
            .onClick(() => {
              DevPairingManager.unpair(this.pairedCliId);
              promptAction.showToast({ message: 'Unpaired', duration: 2000 });
              this.closeDialog();
            })
        }

        Button('Close')
          .width('100%')
          .backgroundColor('#E5E7EB')
          .fontColor('#111827')
          .onClick(() => {
            this.closeDialog();
          })
      }
    }
    .padding(20)
    .width('100%')
  }
}

@Entry({ routeName: ROUTE })
@Component
struct DevServiceMarkPage {
  @State label: string = '';
  @State pairingStatus: number = 0;
  private pollTimer: number = -1;
  private pairingDialog: CustomDialogController | null = null;

  aboutToAppear(): void {
    this.label = devMark(true);
    this.pairingStatus = DevPairingManager.pairingStatus();
    if (DevPairingManager.isAvailable()) {
      this.pollTimer = setInterval(() => {
        const next = DevPairingManager.pairingStatus();
        if (next !== this.pairingStatus) {
          this.pairingStatus = next;
        }
      }, 500);
    }
  }

  aboutToDisappear(): void {
    if (this.pollTimer !== -1) {
      clearInterval(this.pollTimer);
      this.pollTimer = -1;
    }
  }

  private dotOnly(): boolean {
    return this.pairingStatus === 2 || this.pairingStatus === 3;
  }

  private displayLabel(): string {
    if (this.pairingStatus === 1) { return 'PAIR'; }
    if (this.dotOnly()) { return ''; }
    return this.label;
  }

  private chipColor(): string {
    if (this.pairingStatus === 1) { return '#D97706'; }
    if (this.dotOnly()) { return '#D91F1F1F'; }
    return '#C62828';
  }

  private dotColor(): string {
    if (this.pairingStatus === 2) { return '#EF4444'; }
    if (this.pairingStatus === 3) { return '#22C55E'; }
    return '#FFFFFF';
  }

  private textWidth(): number {
    const text = this.displayLabel();
    return text.length <= 3 ? 36 : text.length * 8 + 4;
  }

  private tabHeight(): number {
    if (this.dotOnly()) { return 24; }
    const text = this.displayLabel();
    return text.length <= 3 ? 60 : this.textWidth() + 28;
  }

  private openPairingMenu(): void {
    if (!DevServiceMarkWindow.isInteractive()) {
      return;
    }
    const unpaired = this.pairingStatus === 1;
    DevServiceMarkWindow.expandForDialog(false).then(() => {
      this.pairingDialog = new CustomDialogController({
        builder: DevPairingDialog({
          initialPairingMode: unpaired,
        }),
        autoCancel: true,
        cancel: () => {
          DevPairingManager.cancelPin();
          DevServiceMarkWindow.collapseToChip();
        },
        onWillDismiss: (action: DismissDialogAction) => {
          DevPairingManager.cancelPin();
          DevServiceMarkWindow.collapseToChip();
          action.dismiss();
        },
      });
      this.pairingDialog.open();
    });
  }

  build() {
    Row() {
      Stack() {
        Circle()
          .width(7)
          .height(7)
          .fill(this.dotColor())
          .position({ x: 8.5, y: this.dotOnly() ? 8.5 : 8 })
        if (!this.dotOnly()) {
          Text(this.displayLabel())
            .fontSize(11)
            .fontWeight(FontWeight.Medium)
            .fontColor(Color.White)
            .textAlign(TextAlign.Center)
            .width(this.textWidth())
            .height(16)
            .rotate({ angle: -90 })
            .position({
              x: (24 - this.textWidth()) / 2,
              y: (this.tabHeight() - 16) / 2 + (this.displayLabel().length <= 3 ? 7 : 8)
            })
        }
      }
      .width(24)
      .height(this.tabHeight())
      .borderRadius({ topLeft: 0, topRight: 12, bottomRight: 12, bottomLeft: 0 })
      .backgroundColor(this.chipColor())
      .onClick(() => {
        this.openPairingMenu();
      })
    }
    .alignItems(VerticalAlign.Center)
    .justifyContent(FlexAlign.Start)
    .width('100%')
    .height('100%')
    .backgroundColor(Color.Transparent)
    .hitTestBehavior(DevServiceMarkWindow.isInteractive() ? HitTestMode.Default : HitTestMode.None)
  }
}
