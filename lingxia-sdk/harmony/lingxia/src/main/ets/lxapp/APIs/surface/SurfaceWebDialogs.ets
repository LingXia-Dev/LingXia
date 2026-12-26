import { hilog } from '@kit.PerformanceAnalysisKit';
import { urlSurfaceDialogClosed, urlSurfaceDialogTitle } from 'liblingxia.so';
import { localizedString } from '../../../app/DisplayLanguageResources';
import { OpenWebJsDialog, WebJsDialogContent, WebJsDialogPanel } from '../../WebJsDialog';

type DialogAnswer = (accepted: boolean, text: string) => void;

/** The JavaScript dialogs of the URL surfaces that one component shows in a `Web` of its own. */
export class SurfaceWebDialogs {
  /** Set by the [SurfaceWebDialogHost] beside them. */
  show: ((dialog: OpenWebJsDialog, content: WebJsDialogContent) => void) | null = null;
  private open: Map<OpenWebJsDialog, string> = new Map();

  alert(surfaceId: string, event: OnAlertEvent): boolean {
    this.ask(surfaceId, event.url, event.message, undefined, false, () => event.result.handleConfirm());
    return true;
  }

  confirm(surfaceId: string, event: OnConfirmEvent): boolean {
    this.ask(surfaceId, event.url, event.message, undefined, true, (accepted: boolean) => {
      if (accepted) {
        event.result.handleConfirm();
      } else {
        event.result.handleCancel();
      }
    });
    return true;
  }

  prompt(surfaceId: string, event: OnPromptEvent): boolean {
    this.ask(surfaceId, event.url, event.message, event.value, true, (accepted: boolean, text: string) => {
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

  /** The surface left the screen for good, or all of them when `surfaceId` is absent. */
  dismiss(surfaceId?: string): void {
    Array.from(this.open.entries()).forEach((entry: [OpenWebJsDialog, string]) => {
      if (surfaceId === undefined || entry[1] === surfaceId) {
        entry[0].finish(false, '');
      }
    });
  }

  private ask(
    surfaceId: string,
    frameUrl: string,
    message: string,
    text: string | undefined,
    cancelable: boolean,
    answer: DialogAnswer
  ): void {
    const title: string = this.show !== null ? urlSurfaceDialogTitle(surfaceId, frameUrl) : '';
    if (this.show === null || title.length === 0) {
      hilog.info(0x0000, 'LingXia.Surface', `answered a JavaScript dialog unseen in ${surfaceId}`);
      answer(false, '');
      return;
    }
    const dialog: OpenWebJsDialog = new OpenWebJsDialog((accepted: boolean, value: string) => {
      this.open.delete(dialog);
      urlSurfaceDialogClosed(surfaceId);
      answer(accepted, value);
    });
    this.open.set(dialog, surfaceId);
    const content: WebJsDialogContent = { title, message, text, cancelable, okLabel: '', cancelLabel: '' };
    this.show(dialog, content);
  }
}

/** Draws them; it takes no room itself. */
@Component
export struct SurfaceWebDialogHost {
  dialogs: SurfaceWebDialogs = new SurfaceWebDialogs();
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
