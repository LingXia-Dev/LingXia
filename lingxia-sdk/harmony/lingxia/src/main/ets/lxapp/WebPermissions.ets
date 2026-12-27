import { Permissions } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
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

  /** The system's own permission. */
  system(): Promise<boolean> {
    if (this.resources.length === 0) {
      return Promise.resolve(false);
    }
    return this.camera
      ? PermissionManager.ensureCameraAccess(PermissionFeature.CAMERA, this.microphone)
      : PermissionManager.ensureMicrophoneAccess();
  }

  answer(granted: boolean): void {
    if (granted) {
      this.request.grant(this.resources);
    } else {
      this.request.deny();
    }
  }

  /** Grants it once the system's own permission is there. */
  grant(): void {
    this.system().then((granted: boolean) => this.answer(granted)).catch(() => this.answer(false));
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
  private waiting: Map<string, Array<(granted: boolean) => void>> = new Map();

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
    this.ask(view, request.getOrigin() ?? '', question, needed, () => capture.system(),
      (granted: boolean) => capture.answer(granted));
  }

  location(view: string, event: OnGeolocationShowEvent, refused: boolean): void {
    if (refused) {
      event.geolocation.invoke(event.origin ?? '', false, false);
      return;
    }
    this.ask(view, event.origin ?? '', 'lx_browser_ask_location', [LOCATION],
      () => PermissionManager.ensureLocationAccess(),
      (granted: boolean) => event.geolocation.invoke(event.origin ?? '', granted, false));
  }

  /** A permission the app does not declare can never be had: the site gets its no unasked. */
  private ask(
    view: string,
    origin: string,
    question: string,
    needed: Array<Permissions>,
    system: () => Promise<boolean>,
    answer: (granted: boolean) => void
  ): void {
    if (origin.length === 0 || needed.length === 0 || !PermissionManager.declares(needed)) {
      answer(false);
      return;
    }
    const key = `${view} ${origin} ${question}`;
    const known = this.answers.given(view, origin, question);
    if (known === false) {
      answer(false);
      return;
    }
    const waiting = this.waiting.get(key);
    if (waiting !== undefined) {
      waiting.push(answer);
      return;
    }
    const answers: Array<(granted: boolean) => void> = [answer];
    this.waiting.set(key, answers);
    const done = (granted: boolean): void => {
      this.waiting.delete(key);
      answers.forEach((each: (granted: boolean) => void) => {
        try {
          each(granted);
        } catch (error) {
          hilog.info(0x0000, 'LingXia.WebPermissions', `a request was gone before its answer: ${error}`);
        }
      });
    };
    const askSystem = (): void => {
      system().catch(() => false).then((granted: boolean) => {
        if (!granted) {
          this.answers.keep(view, origin, question, false);
        }
        done(granted);
      });
    };
    if (known === true) {
      askSystem();
      return;
    }
    this.dialogs.permission(view, origin, this.text(question), (given: WebJsDialogAnswer) => {
      if (given.byPerson) {
        this.answers.keep(view, origin, question, given.accepted);
      }
      if (given.accepted) {
        askSystem();
      } else {
        done(false);
      }
    });
  }
}
