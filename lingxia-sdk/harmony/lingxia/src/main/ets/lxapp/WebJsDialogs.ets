import { hilog } from '@kit.PerformanceAnalysisKit';
import { webview } from '@kit.ArkWeb';
import { LoginServer, admitJsDialog, loginServer, onJsDialogClosed, urlSurfaceDialogClosed, urlSurfaceDialogTitle } from 'liblingxia.so';
import { localizedString } from '../app/DisplayLanguageResources';
import {
  OpenWebJsDialog,
  UNASKED,
  WebJsDialogAnswer,
  WebJsDialogContent,
  WebJsDialogPanel,
  WebLoginHints
} from './WebJsDialog';
import { WebViewManager } from './WebViewBridge';

/** What the runtime, which every platform asks, says of a dialog that may show. */
export interface AdmittedDialog {
  title: string;
  /** Counts the dialog that is gone as one of a row. */
  closed: () => void;
}

/** Asked with the view's own name and the URL of the frame; null answers as Cancel, unseen. */
export type DialogGate = (view: string, frameUrl: string) => AdmittedDialog | null;

export function admitSurfaceDialog(surfaceId: string, frameUrl: string): AdmittedDialog | null {
  const title: string = urlSurfaceDialogTitle(surfaceId, frameUrl);
  return title.length === 0 ? null : { title, closed: () => { urlSurfaceDialogClosed(surfaceId); } };
}

export function admitWebViewDialog(
  webTag: string,
  controller: webview.WebviewController,
  frameUrl: string
): AdmittedDialog | null {
  const token = WebViewManager.getGenerationForController(webTag, controller);
  const title: string = token ? admitJsDialog(webTag, token, frameUrl) : '';
  return title.length === 0 ? null : { title, closed: () => { onJsDialogClosed(webTag, token); } };
}

/** The JavaScript dialogs of the web views that one component shows. */
export class WebJsDialogs {
  /** Set by the [WebJsDialogHost] beside them; it takes the labels by their keys. */
  show: ((dialog: OpenWebJsDialog, content: WebJsDialogContent) => void) | null = null;
  private open: Map<OpenWebJsDialog, string> = new Map();
  /** The address each view is on its way to. */
  private loading: Map<string, string> = new Map();
  private outOfSight: Set<string> = new Set();
  private gate: DialogGate;

  constructor(gate: DialogGate) {
    this.gate = gate;
  }

  alert(view: string, event: OnAlertEvent): boolean {
    this.ask(view, event.url, event.message, undefined, false, () => event.result.handleConfirm());
    return true;
  }

  confirm(view: string, event: OnConfirmEvent): boolean {
    this.ask(view, event.url, event.message, undefined, true, (given: WebJsDialogAnswer) => {
      if (given.accepted) {
        event.result.handleConfirm();
      } else {
        event.result.handleCancel();
      }
    });
    return true;
  }

  prompt(view: string, event: OnPromptEvent): boolean {
    this.ask(view, event.url, event.message, event.value, true, (given: WebJsDialogAnswer) => {
      if (given.accepted) {
        event.result.handlePromptConfirm(given.text);
      } else {
        event.result.handleCancel();
      }
    });
    return true;
  }

  /** Our own question about a site, under the same rules as the site's. */
  permission(
    view: string,
    origin: string,
    message: string,
    answer: (given: WebJsDialogAnswer) => void
  ): void {
    this.ask(view, origin, message, undefined, true, answer, 'lx_browser_allow', 'lx_browser_dont_allow');
  }

  /** `view` is about to load `url`. */
  loads(view: string, url: string): void {
    this.loading.set(view, url);
  }

  /** The next page of `view` began: a question goes with the page that asked. */
  pageBegins(view: string): void {
    this.loading.delete(view);
    this.dismiss(view);
  }

  /** What `view` was about to load became a download. */
  loadEnds(view: string): void {
    this.loading.delete(view);
  }

  /** The person sees `view`, or no longer does: then its questions go, and none comes. */
  sees(view: string, inSight: boolean): void {
    if (inSight) {
      this.outOfSight.delete(view);
    } else {
      this.outOfSight.add(view);
      this.dismiss(view);
    }
  }

  /** Who the person is, asked for a server that wants a user name and a password. */
  login(view: string, event: OnHttpAuthRequestEvent, page: string): boolean {
    const address = this.loading.get(view) ?? page;
    const server: LoginServer = loginServer(event.host, address);
    const message: Array<string> = [server.elsewhere ? 'lx_browser_ask_login_elsewhere' : 'lx_browser_ask_login'];
    if (server.unprotected) {
      message.push('lx_browser_login_unprotected');
    }
    this.ask(view, address, '', undefined, true, (given: WebJsDialogAnswer) => {
      if (given.accepted) {
        event.handler.confirm(given.text, given.password ?? '');
      } else {
        event.handler.cancel();
      }
    }, 'lx_browser_sign_in', 'lx_common_cancel', {
      message,
      userName: 'lx_browser_user_name',
      password: 'lx_browser_password'
    }, server.name);
    return true;
  }

  /** Never asked: Cancel would keep the document from ever being left. */
  beforeUnload(event: OnBeforeUnloadEvent): boolean {
    event.result.handleConfirm();
    return true;
  }

  /** The view left the screen, or all of them when `view` is absent. */
  dismiss(view?: string): void {
    Array.from(this.open.entries()).forEach((entry: [OpenWebJsDialog, string]) => {
      if (view === undefined || entry[1] === view) {
        entry[0].finish(UNASKED);
      }
    });
  }

  private ask(
    view: string,
    frameUrl: string,
    message: string,
    text: string | undefined,
    cancelable: boolean,
    answer: (given: WebJsDialogAnswer) => void,
    okKey: string = 'lx_common_ok',
    cancelKey: string = 'lx_common_cancel',
    login?: WebLoginHints,
    title?: string
  ): void {
    const shows = this.show !== null && !this.outOfSight.has(view);
    const admitted: AdmittedDialog | null = shows ? this.gate(view, frameUrl) : null;
    if (this.show === null || admitted === null) {
      hilog.info(0x0000, 'LingXia.WebDialogs', `answered a JavaScript dialog unseen in ${view}`);
      answer(UNASKED);
      return;
    }
    const dialog: OpenWebJsDialog = new OpenWebJsDialog((given: WebJsDialogAnswer) => {
      this.open.delete(dialog);
      // Who typed a password is not being held in a row of dialogs, wrong as it may be.
      if (login === undefined || !given.accepted) {
        admitted.closed();
      }
      answer(given);
    });
    this.open.set(dialog, view);
    this.show(dialog, { title: title ?? admitted.title, message, text, cancelable, okLabel: okKey, cancelLabel: cancelKey, login });
  }
}

/** Draws them; it takes no room itself. */
@Component
export struct WebJsDialogHost {
  dialogs: WebJsDialogs = new WebJsDialogs(() => null);
  // The compiler ties a dialog to its panel only through a member it is assigned to.
  private controller: CustomDialogController | null = null;

  aboutToAppear(): void {
    this.dialogs.show = (dialog: OpenWebJsDialog, content: WebJsDialogContent) => this.show(dialog, content);
  }

  aboutToDisappear(): void {
    this.dialogs.show = null;
    this.dialogs.dismiss();
  }

  private show(dialog: OpenWebJsDialog, content: WebJsDialogContent): void {
    const resources = getContext(this).resourceManager;
    content.okLabel = localizedString(resources, content.okLabel);
    content.cancelLabel = localizedString(resources, content.cancelLabel);
    if (content.login !== undefined) {
      const message = content.login.message.map((key: string): string => localizedString(resources, key));
      content.message = message.join('\n\n');
      content.login = {
        message,
        userName: localizedString(resources, content.login.userName),
        password: localizedString(resources, content.login.password)
      };
    }
    this.controller = new CustomDialogController({
      builder: WebJsDialogPanel({
        content,
        done: (answer: WebJsDialogAnswer) => dialog.finish(answer)
      }),
      autoCancel: false,
      // Back, which on a phone is how a person says Cancel.
      onWillDismiss: () => dialog.finish({ accepted: false, text: '', byPerson: true })
    });
    dialog.open(this.controller);
  }

  build() {
    Column().width(0).height(0).hitTestBehavior(HitTestMode.None)
  }
}
