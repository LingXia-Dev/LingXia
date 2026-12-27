import { Permissions } from '@kit.AbilityKit';
import { keepSiteAnswer, siteAnswer, urlSurfaceKeepSiteAnswer, urlSurfaceSiteAnswer } from 'liblingxia.so';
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

/** Where the runtime keeps what the person answered about a site in a view. */
export interface SiteAnswers {
  given: (view: string, origin: string, question: string) => boolean | null;
  keep: (view: string, origin: string, question: string, yes: boolean) => void;
}

/** Of web views the runtime knows by a token, by their web tags. */
export function webViewAnswers(token: (view: string) => string): SiteAnswers {
  const answers: SiteAnswers = {
    given: (view: string, origin: string, question: string): boolean | null => {
      const yes: boolean | null = siteAnswer(view, token(view), origin, question) ?? null;
      return yes;
    },
    keep: (view: string, origin: string, question: string, yes: boolean): void => {
      keepSiteAnswer(view, token(view), origin, question, yes);
    }
  };
  return answers;
}

/** Of the addresses an app opens in a float, a sheet or the side panel, by their surfaces. */
export const surfaceAnswers: SiteAnswers = {
  given: (view: string, origin: string, question: string): boolean | null => {
    const yes: boolean | null = urlSurfaceSiteAnswer(view, origin, question) ?? null;
    return yes;
  },
  keep: (view: string, origin: string, question: string, yes: boolean): void => {
    urlSurfaceKeepSiteAnswer(view, origin, question, yes);
  }
};

/**
 * Ask the person before requesting system permission for camera, microphone or location.
 * URL surfaces keep both answers until close. Tabs keep approvals until close and clear
 * refusals when the person reloads or enters an address.
 */
export class WebPermissions {
  private dialogs: WebJsDialogs;
  private text: (key: string) => string;
  private answers: SiteAnswers;
  private waiting: Map<string, Array<(yes: boolean) => void>> = new Map();

  constructor(dialogs: WebJsDialogs, text: (key: string) => string, answers: SiteAnswers) {
    this.dialogs = dialogs;
    this.text = text;
    this.answers = answers;
  }

  /** `refused`: a sign-in, or a view out of sight, gets its no unasked. */
  capture(view: string, request: PermissionRequest, refused: boolean): void {
    if (refused) {
      request.deny();
      return;
    }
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

  location(view: string, event: OnGeolocationShowEvent, refused: boolean): void {
    if (refused) {
      event.geolocation.invoke(event.origin ?? '', false, false);
      return;
    }
    this.ask(view, event.origin ?? '', 'lx_browser_ask_location', [LOCATION], (yes: boolean) => {
      if (yes) {
        grantLocation(event);
      } else {
        event.geolocation.invoke(event.origin ?? '', false, false);
      }
    });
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
    const known = this.answers.given(view, origin, question);
    if (known !== null) {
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
        this.answers.keep(view, origin, question, given.accepted);
      }
      answers.forEach((each: (yes: boolean) => void) => each(given.accepted));
    });
  }
}
