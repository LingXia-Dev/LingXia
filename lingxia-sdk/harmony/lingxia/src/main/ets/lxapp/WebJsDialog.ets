/** What a page's `alert`, `confirm` or `prompt`, or our own question, shows; ArkWeb draws none. */
export interface WebJsDialogContent {
  /** The host that asked, which the runtime names. */
  title: string;
  message: string;
  /** A prompt's first text; `undefined` for the others. */
  text?: string;
  /** Set when it asks for a user name and a password. */
  login?: WebLoginHints;
  cancelable: boolean;
  okLabel: string;
  cancelLabel: string;
}

export interface WebLoginHints {
  /** The sentences of the message. */
  message: Array<string>;
  /** The hints of its two fields. */
  userName: string;
  password: string;
}

/** How a dialog went. */
export interface WebJsDialogAnswer {
  accepted: boolean;
  text: string;
  password?: string;
  /** Otherwise it was taken from the screen, or never came there. */
  byPerson: boolean;
}

export const UNASKED: WebJsDialogAnswer = { accepted: false, text: '', byPerson: false };

/** One dialog on screen. However it goes, the page gets one answer. */
export class OpenWebJsDialog {
  private answer?: (answer: WebJsDialogAnswer) => void;
  private controller?: CustomDialogController;

  constructor(answer: (answer: WebJsDialogAnswer) => void) {
    this.answer = answer;
  }

  open(controller: CustomDialogController): void {
    this.controller = controller;
    controller.open();
  }

  /** Takes the dialog off the screen and answers; later calls do nothing. */
  finish(given: WebJsDialogAnswer): void {
    const answer = this.answer;
    this.answer = undefined;
    const controller = this.controller;
    this.controller = undefined;
    controller?.close();
    answer?.(given);
  }
}

@CustomDialog
export struct WebJsDialogPanel {
  controller: CustomDialogController;
  content: WebJsDialogContent = {
    title: '', message: '', cancelable: false, okLabel: '', cancelLabel: ''
  };
  done: (answer: WebJsDialogAnswer) => void = () => {};
  @State private text: string = '';
  private password: string = '';

  aboutToAppear(): void {
    this.text = this.content.text ?? '';
  }

  build() {
    Column({ space: 12 }) {
      // Whole: the end of a host name says whose it is.
      Text(this.content.title)
        .fontSize(18)
        .fontWeight(FontWeight.Medium)
        .fontColor($r('sys.color.ohos_id_color_text_primary'))
        .width('100%')

      if (this.content.message.length > 0) {
        Scroll() {
          Text(this.content.message)
            .fontSize(15)
            .fontColor($r('sys.color.ohos_id_color_text_primary'))
            .width('100%')
        }
        .align(Alignment.Top)
        .constraintSize({ maxHeight: 320 })
      }

      if (this.content.text !== undefined) {
        TextInput({ text: this.text })
          .defaultFocus(true)
          .onChange((value: string) => {
            this.text = value;
          })
      }

      if (this.content.login !== undefined) {
        TextInput({ placeholder: this.content.login.userName })
          // The system's keyboard starts a user name with a capital, whatever the field asks for.
          .type(InputType.URL)
          .contentType(ContentType.USER_NAME)
          .defaultFocus(true)
          .onChange((value: string) => {
            this.text = value;
          })
        TextInput({ placeholder: this.content.login.password })
          .type(InputType.Password)
          .onChange((value: string) => {
            this.password = value;
          })
      }

      Row({ space: 12 }) {
        if (this.content.cancelable) {
          Button(this.content.cancelLabel, { buttonStyle: ButtonStyleMode.TEXTUAL })
            .layoutWeight(1)
            .onClick(() => this.done({ accepted: false, text: '', byPerson: true }))
        }
        Button(this.content.okLabel, { buttonStyle: ButtonStyleMode.TEXTUAL })
          .layoutWeight(1)
          .onClick(() => this.done({
            accepted: true,
            text: this.text,
            password: this.password,
            byPerson: true
          }))
      }
      .width('100%')
    }
    .padding(20)
    .width('100%')
  }
}
