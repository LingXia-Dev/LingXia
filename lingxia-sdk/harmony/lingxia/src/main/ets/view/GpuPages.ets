import { HostOverlays } from '../lxapp/HostOverlays';
import { componentSnapshot, NodeContent } from '@kit.ArkUI';
import { image } from '@kit.ImageKit';
import { util } from '@kit.ArkTS';
import { BusinessError, commonEventManager, pasteboard } from '@kit.BasicServicesKit';
import { LxLog } from '../app/LxLog';
import { GpuFrameTextMenu } from './generated/GpuFrame';
import {
  gpuPageClipboardRead, gpuPageCopied, gpuPageFocusByKey, gpuPageReveal, gpuPageScreenshotReply, gpuPagesTimeChanged, gpuPageWebViewPicture
} from 'liblingxia.so';
import { webview } from '@kit.ArkWeb';
import { WebViewManager } from '../lxapp/WebViewBridge';
import { GpuRect } from './GpuEnvironment';
import { GpuOverlays } from './GpuOverlays';
import { clipboardFiles, GpuHandedFile, withOpenFiles } from './GpuFiles';

const TAG = 'LingXia.GpuPages';
const PASTED_TYPES: string[] = [pasteboard.MIMETYPE_TEXT_PLAIN, pasteboard.MIMETYPE_TEXT_HTML,
  pasteboard.MIMETYPE_TEXT_URI, pasteboard.MIMETYPE_PIXELMAP];

/** Colours the host paints its chrome with while a GPU page is shown (ARGB). */
export class GpuChrome {
  canvas: number = 0;
  bar: number = 0;
  barLine: number = 0;
  content: number = 0;
  contentMuted: number = 0;
  accent: number = 0;
  dark: boolean = false;
}

/** Press or focus-ring feedback: the node's rounded rect, then its clip masks (vp). */
export class GpuFeedback {
  ring: boolean = false;
  shape: number[] = [];
  color: number = 0;
  width: number = 0;
}

/** Handles over a static-text selection, page vp: each end is [center x, line bottom, line
 *  middle], or null while that end is scrolled out or clipped. */
export class GpuSelectionHandles {
  identity: string = '';
  color: number = 0;
  ends: (number[] | null)[] = [];
}

class GpuPageIdentity {
  appId: string = '';
  path: string = '';
  webTag: string = '';
  pageInstanceId: string = '';
}

export class GpuRecovery {
  error: string = '';
  retained: boolean = false;
  /** Index into the panel's messages: update required, session failed, update failed, display failed. */
  message: number = 3;
  /** Index into its actions, retry or reload; -1 offers none. */
  action: number = -1;
  /** Offer Back: the user's back path leaves this page. */
  back: boolean = false;
  /** The error itself, shown under the message in a dev build; empty otherwise. */
  detail: string = '';
  /** Set on arrival: each panel the core shows gets its own nodes and automation source. */
  serial: number = 0;
}

let recoverySerial = 0;

export interface GpuClipMount {
  bounds: number[];
  radius: number;
  radii: number[][] | null;
}

interface GpuPictureRequest {
  ids: string[];
  scale: number;
}

/** A credential field (`autoComplete` username, current-password, new-password) of a GPU page. The
 *  page lays an ArkUI input over it: Password Vault fills and saves only those. */
export interface GpuAutofillField {
  id: string;
  /** `username`, `password` or `newPassword`. */
  kind: string;
  /** Page virtual pixels: x, y, width, height. */
  rect: number[];
  value: string;
  /** The core's editor focus: the proxy holds the keyboard while it is set. */
  focused: boolean;
  secure: boolean;
  /** The return key: `next`, `go`, `done`, `send`, `search`, ... */
  enter: string;
  /** `none`, `sentences`, `words` or `characters`. */
  capitalize: string;
}

/** Embedded `<webview>` mount geometry and state for a GPU page, in page virtual pixels. */
export class GpuWebViewMount {
  webId: string = '';
  webTag: string = '';
  bounds: number[] = [0, 0, 0, 0];
  visibleBounds: number[] = [0, 0, 0, 0];
  radius: number = 0;
  radii: number[][] | null = null;
  clips: GpuClipMount[] = [];
  occluders: GpuClipMount[] = [];
  degraded: boolean = false;
  accessibilityHidden: boolean = false;
  /** The web page handles its own drags: none passes to the View page. */
  handlesDrags: boolean = false;
  /** The page's appearance, followed live. */
  dark?: boolean;
}

/** One GPU page as ArkTS sees it: the slot Rust mounts its XComponent node into, and chrome state. */
@Observed
export class GpuPageModel {
  readonly token: number;
  readonly appId: string;
  readonly path: string;
  readonly webTag: string;
  readonly pageInstanceId: string;
  /** Where the page's view sits in its window, in vp, as last laid out. */
  origin: number[] = [0, 0];
  readonly content: NodeContent = new NodeContent();
  mounted: boolean = false;
  loaded: boolean = false;
  chrome: GpuChrome | null = null;
  press: GpuFeedback | null = null;
  focusRing: GpuFeedback | null = null;
  textMenu: GpuFrameTextMenu | null = null;
  handles: GpuSelectionHandles | null = null;
  autofill: GpuAutofillField[] = [];
  /** Those of `autofill` whose editors left while the entry goes on. */
  autofillLeft: GpuAutofillField[] = [];
  webViews: GpuWebViewMount[] = [];
  /** Web views being pictured. */
  picturing: Set<string> = new Set();
  topLayer: boolean = false;
  /** What a bar of the app covers at the window's bottom, px; only a notice's page hears of it. */
  coveredBottom: number = 0;
  /** A player is shown full screen: the host hides its bars and the system's meanwhile. */
  videoFullscreen: boolean = false;
  /** The bar-snapshot generation the frame on screen draws; 0 when none. */
  chromeSnapshot: number = 0;
  recovery: GpuRecovery | null = null;
  holdSurface: boolean = false;
  /** Its surface has shown a frame and still holds it. */
  revealed: boolean = false;
  /** Mounts the XComponent; the core lets a hidden page give its surface up to save memory. */
  surfaceKept: boolean = true;
  /** Runs once the core reveals the page; a later reveal replaces it. */
  revealWaiter: (() => void) | null = null;
  /** Runs once a frame in the current size and appearance is on screen after `gpuPageCover`. */
  uncoverWaiter: (() => void) | null = null;
  /** The scheme a held picture waits for: the page covers once it is measured in it, so the
   *  frame the cover asks for is already in the new scheme. */
  schemeCoverFor: boolean | null = null;
  /** Whether the window's focus is in its keyboard state; set while the page's component lives. */
  keyboardFocus: (() => boolean) | null = null;
  /** Moves the window's focus to the proxy of the focused credential field, or off the proxies
   *  when none is; set by the mounted component. */
  autofillFocus: ((id: string | null) => void) | null = null;
  /** Offers to save what the proxies hold, set by the mounted component. */
  autofillSave: (() => void) | null = null;
  /** Shows the page's cursor (a `cursor` wire name; empty leaves it), set by the mounted component. */
  cursor: ((name: string) => void) | null = null;
  /** Where the page shows in its window, device pixels; null while it is hidden. A window
   *  snapshot leaves the XComponent surface out, so screenshots draw this page in beneath. */
  onScreen: GpuRect | null = null;

  constructor(token: number, identity: GpuPageIdentity) {
    this.token = token;
    this.appId = identity.appId;
    this.path = identity.path;
    this.webTag = identity.webTag;
    this.pageInstanceId = identity.pageInstanceId;
  }
}

export type GpuPageListener = (page: GpuPageModel) => void;

/** What `copy` brings: `html` is empty where the page gave none. */
class GpuClipboardContent {
  text: string = '';
  html: string = '';
}

/**
 * Registry of live GPU pages by token, fed by Rust through `gpuPageEvent`. The container
 * hosts a `GpuPage` for a page's webtag in place of its WebView.
 */
export class GpuPages {
  /** Hears that page `token` was laid out; the window overlays set it. */
  static moved: (token: number) => void = () => {};
  /** ArkWeb errors: the controller has no `Web` yet; the snapshot cannot be taken yet. */
  private static readonly WEB_NOT_ATTACHED = 17100001;
  private static readonly WEB_NOT_ENABLED = 17100004;
  private static pages: Map<number, GpuPageModel> = new Map();
  private static created: GpuPageListener[] = [];
  private static disposed: GpuPageListener[] = [];
  private static changed: GpuPageListener[] = [];

  static byToken(token: number): GpuPageModel | undefined {
    return GpuPages.pages.get(token);
  }

  static byWebTag(webTag: string): GpuPageModel | undefined {
    for (const page of GpuPages.pages.values()) {
      if (page.webTag === webTag) {
        return page;
      }
    }
    return undefined;
  }

  static all(): GpuPageModel[] {
    return Array.from(GpuPages.pages.values());
  }

  static onCreated(listener: GpuPageListener): void {
    GpuPages.created.push(listener);
  }

  static onDisposed(listener: GpuPageListener): void {
    GpuPages.disposed.push(listener);
  }

  /** Drop `listener` from every list it was added to. */
  static off(listener: GpuPageListener): void {
    GpuPages.created = GpuPages.created.filter((l: GpuPageListener) => l !== listener);
    GpuPages.disposed = GpuPages.disposed.filter((l: GpuPageListener) => l !== listener);
    GpuPages.changed = GpuPages.changed.filter((l: GpuPageListener) => l !== listener);
  }

  /**
   * Ask the core to reveal `page` in place of the one on screen; `then` runs when it has a frame
   * to show (or the core gives up waiting), never with the surface still empty.
   */
  static reveal(page: GpuPageModel, then: () => void): void {
    page.revealWaiter = then;
    page.surfaceKept = true;
    gpuPageReveal(page.token, page.revealed);
  }

  /** Chrome, top layer or recovery changed; whoever shows the page re-reads it. */
  static onChanged(listener: GpuPageListener): void {
    GpuPages.changed.push(listener);
  }

  /** `menu` without Paste while the clipboard is empty; null when nothing else is offered. */
  private static pasteable(menu: GpuFrameTextMenu): GpuFrameTextMenu | null {
    if (menu.actions.indexOf('paste') < 0 || pasteboard.getSystemPasteboard().hasDataSync()) {
      return menu;
    }
    menu.actions = menu.actions.filter((action: string) => action !== 'paste');
    return menu.actions.length > 0 ? menu : null;
  }

  /** `gpuPageEvent(token, kind, payload)` from Rust; tokens are decimal strings. */
  static event(tokenText: string, kind: string, payload: string): boolean {
    const token = Number.parseInt(tokenText);
    // Both are answered, by what stands in place of a page's token.
    if (kind === 'copy') {
      GpuPages.copy(tokenText, payload);
      return true;
    }
    if (kind === 'readClipboard') {
      GpuPages.readClipboard(tokenText);
      return true;
    }
    if (kind === 'create' || kind === 'overlayOpen') {
      GpuPages.watchClock();
    }
    if (kind === 'create') {
      const page = new GpuPageModel(token, JSON.parse(payload) as GpuPageIdentity);
      GpuPages.pages.set(token, page);
      GpuPages.created.forEach((listener: GpuPageListener) => listener(page));
      return true;
    }
    if (kind === 'overlayOpen') {
      // A window overlay's page: it shows in its own sub-window, never in an lxapp's container.
      const page = new GpuPageModel(token, new GpuPageIdentity());
      GpuPages.pages.set(token, page);
      GpuOverlays.open(page);
      return true;
    }
    if (kind === 'overlayClose') {
      // After the page's own dispose, so it closes even when the page is already gone.
      GpuPages.pages.delete(token);
      GpuOverlays.close(token);
      return true;
    }
    const page = GpuPages.pages.get(token);
    if (page === undefined) {
      LxLog.w(TAG, `${kind} for unknown GPU page ${tokenText}`);
      return false;
    }
    switch (kind) {
      case 'overlayInput':
        GpuOverlays.input(token, payload === 'true');
        return true;
      case 'overlayBeneath':
        GpuOverlays.look(token, payload === '' ? undefined : Number.parseInt(payload));
        return true;
      case 'overlayFocus':
        GpuOverlays.focus(token, payload === 'true');
        return true;
      case 'overlayHide':
        GpuOverlays.hide(token);
        return true;
      case 'overlayShow':
        GpuOverlays.show(token);
        return true;
      case 'dispose':
        // A page that closes with its fields still on it ends the entry too, unless another page
        // of the app is in the middle of one: Password Vault saves for the whole window.
        if (page.autofill.length > 0 && !GpuPages.othersFilling(token, page.appId)) {
          page.autofillSave?.();
        }
        GpuPages.pages.delete(token);
        GpuPages.dropRecovery(page);
        GpuPages.disposed.forEach((listener: GpuPageListener) => listener(page));
        return true;
      case 'loaded':
        page.loaded = true;
        break;
      case 'hostChrome':
        page.chrome = JSON.parse(payload) as GpuChrome;
        break;
      case 'feedback': {
        const feedback = JSON.parse(payload) as GpuFeedback;
        const shown: GpuFeedback | null = feedback.shape.length > 0 ? feedback : null;
        if (feedback.ring) {
          page.focusRing = shown;
        } else {
          page.press = shown;
        }
        break;
      }
      case 'focusGained':
        // A touch, a tab switch and a returning window focus the node too; only a key shows a ring.
        if (page.keyboardFocus?.() === true) {
          gpuPageFocusByKey(token);
        }
        break;
      case 'textMenu':
        page.textMenu = payload.length > 0
          ? GpuPages.pasteable(JSON.parse(payload) as GpuFrameTextMenu) : null;
        break;
      case 'cursor':
        page.cursor?.(payload);
        break;
      case 'selectionHandles':
        page.handles = payload.length > 0 ? JSON.parse(payload) as GpuSelectionHandles : null;
        break;
      case 'autofill': {
        page.autofill = GpuPages.withLeft(page, JSON.parse(payload) as GpuAutofillField[]);
        const focused = page.autofill.find((field: GpuAutofillField) => field.focused);
        page.autofillFocus?.(focused?.id ?? null);
        break;
      }
      case 'autofillEnded':
        // Without a proxy there is nothing for Password Vault to read.
        if (page.autofill.length > 0) {
          page.autofillSave?.();
          page.autofill = [];
          page.autofillLeft = [];
        }
        break;
      case 'topLayer':
        page.topLayer = payload === 'true';
        break;
      case 'chromeSnapshot':
        page.chromeSnapshot = Number(payload) || 0;
        break;
      case 'videoFullscreen':
        page.videoFullscreen = payload === 'true';
        break;
      case 'recovery':
        if (payload.length > 0) {
          const recovery = JSON.parse(payload) as GpuRecovery;
          const shown = page.recovery;
          // The same panel again keeps its nodes: a new one would leave the chrome empty
          // until it lays out.
          if (shown !== null && shown.retained === recovery.retained && shown.message === recovery.message
            && shown.action === recovery.action && shown.back === recovery.back && shown.detail === recovery.detail) {
            break;
          }
          // A panel replaced or cleared before it laid out never drops itself; readers must not
          // wait for it.
          GpuPages.dropRecovery(page);
          recovery.serial = ++recoverySerial;
          page.recovery = recovery;
          const parts: string[] = ['message'];
          if (recovery.back) {
            parts.push('back');
          }
          if (recovery.action >= 0) {
            parts.push('action');
          }
          // Readers wait for these until the panel has laid them out.
          HostOverlays.expect(`gpu-recovery-${page.token}-${recovery.serial}`, parts);
        } else {
          GpuPages.dropRecovery(page);
          page.recovery = null;
        }
        break;
      case 'revealed': {
        LxLog.d(TAG, `revealed ${page.webTag} hold=${payload}`);
        page.holdSurface = payload === 'true';
        page.revealed = true;
        const waiter = page.revealWaiter;
        page.revealWaiter = null;
        waiter?.();
        break;
      }
      case 'uncover': {
        const waiter = page.uncoverWaiter;
        page.uncoverWaiter = null;
        waiter?.();
        break;
      }
      case 'retainSurface':
        if (payload === 'true') {
          page.surfaceKept = true;
        } else if (page.onScreen === null && page.revealWaiter === null) {
          // A decision that raced the page back onto the screen is stale.
          page.surfaceKept = false;
          page.revealed = false;
        }
        break;
      case 'webviews':
        page.webViews = payload.length > 0 ? JSON.parse(payload) as GpuWebViewMount[] : [];
        break;
      case 'screenshot':
        GpuPages.captureScreenshot(token, payload);
        return true;
      case 'pictureWebviews':
        GpuPages.pictureWebViews(page, payload);
        return true;
      default:
        LxLog.w(TAG, `unknown GPU page event ${kind}`);
        return false;
    }
    GpuPages.changed.forEach((listener: GpuPageListener) => listener(page));
    return true;
  }

  /** `fields` with the page's fields that left while the entry goes on in another step: Password
   *  Vault saves what is on the page when it ends. Another form with a field for the same thing
   *  takes their place. */
  private static withLeft(page: GpuPageModel, fields: GpuAutofillField[]): GpuAutofillField[] {
    const secret = (field: GpuAutofillField): boolean => field.kind !== 'username';
    const same = (one: GpuAutofillField, other: GpuAutofillField): boolean => one.id === other.id;
    page.autofill.forEach((old: GpuAutofillField) => {
      const kept = page.autofillLeft.some((left: GpuAutofillField) => same(left, old));
      if (!kept && !fields.some((field: GpuAutofillField) => same(field, old))) {
        old.focused = false;
        page.autofillLeft.push(old);
      }
    });
    if (page.autofillLeft.some((left: GpuAutofillField) =>
      fields.some((field: GpuAutofillField) => same(field, left) || secret(field) === secret(left)))) {
      page.autofillLeft = [];
    }
    return fields.concat(page.autofillLeft);
  }

  private static othersFilling(token: number, appId: string): boolean {
    let filling = false;
    GpuPages.pages.forEach((other: GpuPageModel, id: number) => {
      filling = filling || (id !== token && other.appId === appId && other.autofill.length > 0);
    });
    return filling;
  }

  private static clockSubscriber: commonEventManager.CommonEventSubscriber | null = null;

  /** A page reading the time hears a clock set or a zone change at once, not at its next tick. */
  private static watchClock(): void {
    if (GpuPages.clockSubscriber !== null) {
      return;
    }
    try {
      const subscriber = commonEventManager.createSubscriberSync({
        events: [commonEventManager.Support.COMMON_EVENT_TIME_CHANGED,
          commonEventManager.Support.COMMON_EVENT_TIMEZONE_CHANGED],
      });
      GpuPages.clockSubscriber = subscriber;
      commonEventManager.subscribe(subscriber, (error: BusinessError) => {
        if (error && error.code !== 0) {
          LxLog.w(TAG, `clock events: ${error.message}`);
          return;
        }
        gpuPagesTimeChanged();
      });
    } catch (error) {
      LxLog.w(TAG, `clock events: ${error}`);
    }
  }

  private static dropRecovery(page: GpuPageModel): void {
    if (page.recovery !== null) {
      HostOverlays.drop(`gpu-recovery-${page.token}-${page.recovery.serial}`);
    }
  }

  /** Picture each asked web view as its page shows it, for the page to draw while it moves. */
  private static pictureWebViews(page: GpuPageModel, payload: string): void {
    let ids: string[] = [];
    try {
      ids = (JSON.parse(payload) as GpuPictureRequest).ids;
    } catch (_) {
      return;
    }
    for (const id of ids) {
      GpuPages.pictureWebView(page, id, 0);
    }
  }

  private static pictureWebView(page: GpuPageModel, id: string, attempt: number): void {
    if (page.picturing.has(id)) {
      return;
    }
    const mount = page.webViews.find((m: GpuWebViewMount) => m.webId === id);
    const controller = mount ? WebViewManager.getController(mount.webTag) : undefined;
    if (!mount || !controller) {
      return;
    }
    page.picturing.add(id);
    const failed = (raw: number | string | undefined, why: string) => {
      page.picturing.delete(id);
      // ArkWeb throws its codes as strings.
      const code = Number(raw);
      // The native web view reports ready up to ~2 s before ArkWeb can snapshot it, with no
      // event for that moment.
      if ((code === GpuPages.WEB_NOT_ATTACHED || code === GpuPages.WEB_NOT_ENABLED) && attempt < 4) {
        setTimeout(() => GpuPages.pictureWebView(page, id, attempt + 1), 250 * Math.pow(2, attempt));
      } else {
        LxLog.w(TAG, `web view picture ${id}: ${why}`);
      }
    };
    try {
      controller.webPageSnapshot({ id: id, size: { width: mount.bounds[2], height: mount.bounds[3] } },
        (err: BusinessError, result: webview.SnapshotResult) => {
          const pixelMap = result?.imagePixelMap;
          if ((err && err.code !== 0) || !pixelMap) {
            failed(err?.code, `${err?.code} ${err?.message}`);
            return;
          }
          const packer = image.createImagePacker();
          const opts: image.PackingOption = { format: 'image/png', quality: 100 };
          packer.packing(pixelMap, opts, (packErr: BusinessError | null, buffer: ArrayBuffer) => {
            page.picturing.delete(id);
            try {
              if (!packErr || packErr.code === 0) {
                LxLog.d(TAG, `web view picture ${id}: ${buffer.byteLength} bytes`);
                gpuPageWebViewPicture(page.token, id, buffer);
              }
            } finally {
              try { packer.release(); } catch (_) {}
              try { pixelMap.release(); } catch (_) {}
            }
          });
        });
    } catch (e) {
      failed((e as BusinessError).code, `${e}`);
    }
  }

  private static captureScreenshot(token: number, requestId: string): void {
    try {
      componentSnapshot.get(`lx-gpu-page-${token}`, (err: BusinessError, pixelMap: image.PixelMap) => {
        if (err && err.code !== 0 || !pixelMap) {
          gpuPageScreenshotReply(requestId, '');
          return;
        }
        try {
          const packer = image.createImagePacker();
          const opts: image.PackingOption = { format: 'image/png', quality: 100 };
          packer.packing(pixelMap, opts, (packErr: BusinessError | null, buffer: ArrayBuffer) => {
            try {
              if (packErr && packErr.code !== 0) {
                gpuPageScreenshotReply(requestId, '');
                return;
              }
              const b64 = new util.Base64Helper().encodeToStringSync(new Uint8Array(buffer));
              gpuPageScreenshotReply(requestId, b64);
            } finally {
              try { packer.release(); } catch (_) {}
              try { pixelMap.release(); } catch (_) {}
            }
          });
        } catch (_) {
          try { pixelMap.release(); } catch (_) {}
          gpuPageScreenshotReply(requestId, '');
        }
      });
    } catch (_) {
      gpuPageScreenshotReply(requestId, '');
    }
  }

  private static async copy(requestId: string, payload: string): Promise<void> {
    let written = false;
    try {
      const content = JSON.parse(payload) as GpuClipboardContent;
      // One record, so an app that takes both pastes one of them. The first is its default type.
      const flavors: Record<string, pasteboard.ValueType> = {};
      flavors[pasteboard.MIMETYPE_TEXT_PLAIN] = content.text;
      if (content.html.length > 0) {
        flavors[pasteboard.MIMETYPE_TEXT_HTML] = content.html;
      }
      await pasteboard.getSystemPasteboard().setData(pasteboard.createData(flavors));
      written = true;
    } catch (error) {
      LxLog.e(TAG, `copy failed: ${(error as BusinessError)?.message ?? error}`);
    }
    gpuPageCopied(requestId, written);
  }

  /** What the clipboard holds is told to anyone; the contents only after a `PasteButton` press. */
  private static async readClipboard(requestId: string): Promise<void> {
    let offered = false;
    let text = '';
    let html = '';
    let handed: GpuHandedFile[] = [];
    try {
      const board = pasteboard.getSystemPasteboard();
      offered = PASTED_TYPES.some((type) => board.hasDataType(type));
      if (offered) {
        const data = await board.getData();
        text = await GpuPages.flavor(data, pasteboard.MIMETYPE_TEXT_PLAIN);
        html = await GpuPages.flavor(data, pasteboard.MIMETYPE_TEXT_HTML);
        // Text that comes with a picture of itself is pasted as text.
        handed = text.length > 0 ? [] : clipboardFiles(data);
      }
    } catch (error) {
      LxLog.w(TAG, `the clipboard was not read: ${(error as BusinessError)?.message ?? error}`);
    }
    await withOpenFiles(handed, (files, omitted): void => {
      gpuPageClipboardRead(requestId, offered, text, html, files, omitted);
    });
  }

  /** Of the first record that has it; the `getPrimary…` calls see only a record's default type. */
  private static async flavor(data: pasteboard.PasteData, type: string): Promise<string> {
    for (let index = 0; index < data.getRecordCount(); index++) {
      const record = data.getRecord(index);
      if (record.getValidTypes([type]).length > 0) {
        const value = await record.getData(type);
        return typeof value === 'string' ? value : '';
      }
    }
    return '';
  }
}
