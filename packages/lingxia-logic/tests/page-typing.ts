import type { DeepReadonly } from "../src/index.js";
import "../src/index.js";
import { defineApp } from "../src/page.js";

type NestedReadonlyView = DeepReadonly<{ nested: { count: number } }>["nested"];
function nestedViewIsReadonly(view: NestedReadonlyView): void {
  // @ts-expect-error DeepReadonly must block nested writes
  view.count = 2;
}
void nestedViewIsReadonly;

defineApp({
  onLaunch() {
    // @ts-expect-error hooks run with `this` undefined
    this.onShow;
  },
  // @ts-expect-error an App takes hooks only
  refresh() {},
});

defineApp({
  // @ts-expect-error 'onlaunch' differs from `onLaunch` only in case
  onlaunch() {},
});

// App state lives in modules; the page stack is reached through `page`.
// @ts-expect-error getCurrentPages is gone
getCurrentPages;
// @ts-expect-error getApp is gone
getApp;
// @ts-expect-error global App() is gone
App;

defineApp({ onLaunch: () => ({ tab: 'home' }) });
defineApp({
  // @ts-expect-error the start page is one of this lxapp's own
  onLaunch: () => ({ app: 'other' }),
});
defineApp({
  // @ts-expect-error what is asked goes to onOpen
  onLaunch(launch) { void launch; },
});

defineApp({
  async onOpen({ link, page, params }) {
    if (link?.query.id) return { page: 'detail', params: { id: link.query.id } };
    if (page === null) return Object.keys(params).length ? 'handled' : undefined;
    return page.startsWith('home') ? { tab: 'home' } : { page: 'detail', params: { id: '1' }, reuse: true };
  },
});

defineApp({
  onShow({ reason }) {
    if (reason === 'open') return;
    // @ts-expect-error a hide has its own reasons
    void (reason === 'close');
  },
  onHide({ reason }) {
    void (reason === 'close');
  },
  // @ts-expect-error a screenshot says nothing more
  onScreenshot(event) {
    void event;
  },
});

defineApp({
  // @ts-expect-error onOpen answers a navigation target, not a page name
  onOpen: () => 'detail',
});
