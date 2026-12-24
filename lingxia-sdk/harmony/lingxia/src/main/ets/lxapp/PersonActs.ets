import { KeyCode } from '@kit.InputKit';

/** How far a finger may move, in vp, and still tap. */
const TAP_SLOP = 10;

// Going back, waking the screen and the volume belong to the phone, not to the document.
const PHONE_KEYS: number[] = [
  KeyCode.KEYCODE_HOME,
  KeyCode.KEYCODE_BACK,
  KeyCode.KEYCODE_VOLUME_UP,
  KeyCode.KEYCODE_VOLUME_DOWN,
  KeyCode.KEYCODE_VOLUME_MUTE,
  KeyCode.KEYCODE_POWER
];

/** Tells a tap, a click or a key in a web view from a scroll. */
export class PersonActs {
  private downX: number = 0;
  private downY: number = 0;
  private mayBeTap: boolean = false;

  /** Whether this event ends a tap. Every touch event of the view goes through here. */
  isTap(event: TouchEvent): boolean {
    if (event.source === SourceType.Mouse) {
      return false; // `isPress` answers for it.
    }
    const finger = event.touches[0] ?? event.changedTouches[0];
    if (event.type === TouchType.Down) {
      this.mayBeTap = event.touches.length <= 1;
      this.downX = finger?.x ?? 0;
      this.downY = finger?.y ?? 0;
      return false;
    }
    if (event.type === TouchType.Move && finger
      && Math.hypot(finger.x - this.downX, finger.y - this.downY) > TAP_SLOP) {
      this.mayBeTap = false;
    }
    if (event.type === TouchType.Move) {
      return false;
    }
    const tap = event.type === TouchType.Up && this.mayBeTap;
    this.mayBeTap = false;
    return tap;
  }

  /**
   * Whether an act of the person started this navigation, by the engine's word. A redirect of it
   * carries that word on and tells of no other act.
   */
  static started(request: WebResourceRequest): boolean {
    return request.isRequestGesture() && !request.isRedirect();
  }

  isPress(event: MouseEvent): boolean {
    return event.action === MouseAction.Press;
  }

  isKey(event: KeyEvent): boolean {
    return event.type === KeyType.Down && !PHONE_KEYS.includes(event.keyCode);
  }
}
