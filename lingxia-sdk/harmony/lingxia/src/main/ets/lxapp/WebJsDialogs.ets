import { hilog } from '@kit.PerformanceAnalysisKit';
import { webview } from '@kit.ArkWeb';
import { admitJsDialog, onJsDialogClosed, urlSurfaceDialogClosed, urlSurfaceDialogTitle } from 'liblingxia.so';
import { localizedString } from '../app/DisplayLanguageResources';
import { OpenWebJsDialog, WebJsDialogContent, WebJsDialogPanel } from './WebJsDialog';
import { WebViewManager } from './WebViewBridge';

type DialogAnswer = (accepted: boolean, text: string) => void;

/** What the runtime, which every platform asks, says of a dialog that may show. */
export interface AdmittedDialog {
  title: string;
  /** Owed once, when the dialog is gone. */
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
  /** Set by the [WebJsDialogHost] beside them. */
  show: ((dialog: OpenWebJsDialog, content: WebJsDialogContent) => void) | null = null;
  private open: Map<OpenWebJsDialog, string> = new Map();
  private gate: DialogGate;

  constructor(gate: DialogGate) {
    this.gate = gate;
  }

  alert(view: string, event: OnAlertEvent): boolean {
    this.ask(view, event.url, event.message, undefined, false, () => event.result.handleConfirm());
    return true;
  }

  confirm(view: string, event: OnConfirmEvent): boolean {
    this.ask(view, event.url, event.message, undefined, true, (accepted: boolean) => {
      if (accepted) {
        event.result.handleConfirm();
      } else {
        event.result.handleCancel();
      }
    });
    return true;
  }

  prompt(view: string, event: OnPromptEvent): boolean {
    this.ask(view, event.url, event.message, event.value, true, (accepted: boolean, text: string) => {
      if (accepted) {
        event.result.handlePromptConfirm(text);
      } else {
        event.result.handleCancel();
      }
    });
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
        entry[0].finish(false, '');
      }
    });
  }

  private ask(
    view: string,
    frameUrl: string,
    message: string,
    text: string | undefined,
    cancelable: boolean,
    answer: DialogAnswer
  ): void {
    const admitted: AdmittedDialog | null = this.show !== null ? this.gate(view, frameUrl) : null;
    if (this.show === null || admitted === null) {
      hilog.info(0x0000, 'LingXia.WebDialogs', `answered a JavaScript dialog unseen in ${view}`);
      answer(false, '');
      return;
    }
    const dialog: OpenWebJsDialog = new OpenWebJsDialog((accepted: boolean, value: string) => {
      this.open.delete(dialog);
      admitted.closed();
      answer(accepted, value);
    });
    this.open.set(dialog, view);
    const content: WebJsDialogContent = { title: admitted.title, message, text, cancelable, okLabel: '', cancelLabel: '' };
    this.show(dialog, content);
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
    content.okLabel = localizedString(resources, 'lx_common_ok');
    content.cancelLabel = localizedString(resources, 'lx_common_cancel');
    this.controller = new CustomDialogController({
      builder: WebJsDialogPanel({
        content,
        done: (accepted: boolean, value: string) => dialog.finish(accepted, value)
      }),
      autoCancel: false,
      // Back, which on a phone is how a person says Cancel.
      onWillDismiss: () => dialog.finish(false, '')
    });
    dialog.open(this.controller);
  }

  build() {
    Column().width(0).height(0).hitTestBehavior(HitTestMode.None)
  }
}
