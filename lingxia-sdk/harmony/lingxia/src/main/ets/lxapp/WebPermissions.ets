import { Permissions } from '@kit.AbilityKit';
import { PermissionFeature } from '../app/PermissionGate';
import { PermissionManager } from '../app/PermissionManager';
import { WebJsDialogAnswer } from './WebJsDialog';
import { WebJsDialogs } from './WebJsDialogs';

const CAMERA: Permissions = 'ohos.permission.CAMERA';
const MICROPHONE: Permissions = 'ohos.permission.MICROPHONE';
const LOCATION: Permissions = 'ohos.permission.APPROXIMATELY_LOCATION';

/** What of a page's request can be granted: camera and microphone, nothing else. */
export class WebCapture {
  readonly resources: Array<string>;
  readonly camera: boolean;
  readonly microphone: boolean;
  private request: PermissionRequest;

  constructor(request: PermissionRequest) {
    const asked = request.getAccessibleResource() ?? [];
    this.request = request;
    this.camera = asked.includes('TYPE_VIDEO_CAPTURE');
    this.microphone = asked.includes('TYPE_AUDIO_CAPTURE');
    this.resources = asked.filter((resource: string) =>
      resource === 'TYPE_VIDEO_CAPTURE' || resource === 'TYPE_AUDIO_CAPTURE');
  }

  /** Grants it once the system's own permission is there. */
  grant(): void {
    if (this.resources.length === 0) {
      this.request.deny();
      return;
    }
    const system: Promise<boolean> = this.camera
      ? PermissionManager.ensureCameraAccess(PermissionFeature.CAMERA, this.microphone)
      : PermissionManager.ensureMicrophoneAccess();
    system.then((granted: boolean) => granted ? this.request.grant(this.resources) : this.request.deny())
      .catch(() => this.request.deny());
  }
}

/** Tells the page its location once the system's own permission is there. */
export function grantLocation(event: OnGeolocationShowEvent): void {
  PermissionManager.ensureLocationAccess()
    .then((granted: boolean) => event.geolocation.invoke(event.origin, granted, false))
    .catch(() => event.geolocation.invoke(event.origin, false, false));
}

/**
 * The browser's questions before a site gets the camera, the microphone or the location: the
 * person first, the system's permission after a yes. A yes holds for the origin while its tab is
 * open, a no until the tab loads again, or a site could ask in a loop.
 */
export class WebPermissions {
  private dialogs: WebJsDialogs;
  private text: (key: string) => string;
  private answers: Map<string, boolean> = new Map();
  private waiting: Map<string, Array<(yes: boolean) => void>> = new Map();

  constructor(dialogs: WebJsDialogs, text: (key: string) => string) {
    this.dialogs = dialogs;
    this.text = text;
  }

  capture(view: string, request: PermissionRequest): void {
    const capture = new WebCapture(request);
    const needed: Array<Permissions> = [];
    if (capture.camera) {
      needed.push(CAMERA);
    }
    if (capture.microphone) {
      needed.push(MICROPHONE);
    }
    const question = capture.camera
      ? (capture.microphone ? 'lx_browser_ask_camera_microphone' : 'lx_browser_ask_camera')
      : 'lx_browser_ask_microphone';
    this.ask(view, request.getOrigin() ?? '', question, needed, (yes: boolean) => {
      if (yes) {
        capture.grant();
      } else {
        request.deny();
      }
    });
  }

  location(view: string, event: OnGeolocationShowEvent): void {
    this.ask(view, event.origin ?? '', 'lx_browser_ask_location', [LOCATION], (yes: boolean) => {
      if (yes) {
        grantLocation(event);
      } else {
        event.geolocation.invoke(event.origin ?? '', false, false);
      }
    });
  }

  /** The tab of `view` loads. */
  loads(view: string): void {
    Array.from(this.answers.entries()).forEach((entry: [string, boolean]) => {
      if (!entry[1] && entry[0].startsWith(`${view} `)) {
        this.answers.delete(entry[0]);
      }
    });
  }

  forget(): void {
    this.answers.clear();
  }

  /** A permission the app does not declare can never be had: the site gets its no unasked. */
  private ask(
    view: string,
    origin: string,
    question: string,
    needed: Array<Permissions>,
    answer: (yes: boolean) => void
  ): void {
    if (origin.length === 0 || needed.length === 0 || !PermissionManager.declares(needed)) {
      answer(false);
      return;
    }
    const key = `${view} ${origin} ${question}`;
    const known: boolean | undefined = this.answers.get(key);
    if (known !== undefined) {
      answer(known);
      return;
    }
    const waiting = this.waiting.get(key);
    if (waiting !== undefined) {
      waiting.push(answer);
      return;
    }
    const answers: Array<(yes: boolean) => void> = [answer];
    this.waiting.set(key, answers);
    this.dialogs.permission(view, origin, this.text(question), (given: WebJsDialogAnswer) => {
      this.waiting.delete(key);
      if (given.byPerson) {
        this.answers.set(key, given.accepted);
      }
      answers.forEach((each: (yes: boolean) => void) => each(given.accepted));
    });
  }
}
