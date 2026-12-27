import { webview } from '@kit.ArkWeb';

export const BLANK_PAGE = 'about:blank';
/** A page enlarged is better than one that never loads. */
const GIVE_UP_MS = 1000;

/**
 * `blank`: before the tab's own load. `late`: that was asked for, the blank page took too long. `asked`:
 * the load has begun no page. Then its page is not shown yet: `start` when the tab itself starts blank,
 * `first` otherwise.
 */
type Stage = 'blank' | 'late' | 'asked' | 'start' | 'first';

/**
 * A new web view opens a blank page of its own before the first page of its tab. A page loaded before
 * any other is at times fitted while the view has no size yet, and stays enlarged fourfold.
 * The blank page is neither the runtime's nor in the history.
 */
export class WebFirstPages {
  private stages: WeakMap<webview.WebviewController, Stage> = new WeakMap();
  private loads: WeakMap<webview.WebviewController, () => void> = new WeakMap();

  /** Runs `load`, the tab's own, once the blank page is through. */
  open(controller: webview.WebviewController, load: () => void): void {
    this.stages.set(controller, 'blank');
    this.loads.set(controller, load);
    setTimeout(() => this.leave(controller, 'late'), GIVE_UP_MS);
  }

  /** Whether the view still has the blank page. */
  isBlank(controller: webview.WebviewController): boolean {
    const stage = this.stages.get(controller);
    return stage === 'blank' || stage === 'late' || stage === 'asked';
  }

  /** Whether the page that begins is the blank one, as below. */
  begins(controller: webview.WebviewController, url: string): boolean {
    const stage = this.stages.get(controller);
    if (stage === 'asked' || (stage === 'late' && url !== BLANK_PAGE)) {
      this.stages.set(controller, url === BLANK_PAGE ? 'start' : 'first');
    } else if (stage === 'start') {
      // Back returns to the start.
      this.stages.delete(controller);
    }
    return stage === 'blank' || (stage === 'late' && url === BLANK_PAGE);
  }

  shows(controller: webview.WebviewController, url: string): boolean {
    const stage = this.stages.get(controller);
    if (stage === 'first' && url !== BLANK_PAGE) {
      this.settle(controller);
      return false;
    }
    return stage !== undefined && stage !== 'start';
  }

  ends(controller: webview.WebviewController, url: string): boolean {
    const stage = this.stages.get(controller);
    if (stage === 'blank') {
      this.leave(controller, 'asked');
      return true;
    }
    if (stage === 'late') {
      this.stages.set(controller, 'asked');
      return true;
    }
    if (stage === 'start') {
      this.settle(controller);
      return false;
    }
    // A page that is not on screen may end without having been shown.
    return this.shows(controller, url);
  }

  /** Whether the blank page crashed, before the tab had asked for its own. */
  crashes(controller: webview.WebviewController): boolean {
    const blank = this.stages.get(controller) === 'blank';
    this.leave(controller, 'asked');
    return blank;
  }

  private settle(controller: webview.WebviewController): void {
    this.stages.delete(controller);
    controller.clearHistory();
  }

  private leave(controller: webview.WebviewController, stage: Stage): void {
    if (this.stages.get(controller) === 'blank') {
      this.stages.set(controller, stage);
      this.loads.get(controller)?.();
      this.loads.delete(controller);
    }
  }
}
