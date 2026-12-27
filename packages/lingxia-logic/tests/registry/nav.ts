// A project whose CLI-generated registry is present: names, tabs and each
// page's declared params and result reach lx.nav.
import { definePage, type } from '../../src/page.js';
import type { Lx, PageParams } from '../../src/index.js';
import type { alpha, beta } from './cycle.js';

declare const lx: Lx;

const detail = definePage({
  params: type<{ id: number }>(),
  result: type<{ saved: boolean }>(),
  messages: type<{ in: { draft: string }; out: { typing: boolean } }>(),
});
const settings = definePage({
  setup: () => ({
    // A page that declares no params still reads whatever query arrived, an App Link's say.
    onLoad(query) { const from: unknown = query.from; void from; },
  }),
});
const link = definePage({ params: type<PageParams>() });
const feed = definePage({
  params: type<{ item?: string }>(),
  setup: () => ({
    onParams(params) {
      const item: string | undefined = params.item;
      // @ts-expect-error they are the page's declared params
      const wrong: number | undefined = params.item;
      void item; void wrong;
    },
  }),
});
definePage({
  // @ts-expect-error a show says only that the page can be seen; its params are in onParams
  setup: () => ({ onShow(options: { params?: object }) { void options; } }),
});
const inbox = definePage({ params: type<{ thread: string }>() });

declare module '../../src/index.js' {
  interface LxAppPages { home: true; detail: true; settings: true; link: true; alpha: true; beta: true; feed: true; inbox: true }
  interface LxAppTabs { home: true; feed: true; inbox: true }
  interface LxAppPageTypes {
    detail: typeof detail; settings: typeof settings; link: typeof link; alpha: typeof alpha; beta: typeof beta;
    feed: typeof feed; inbox: typeof inbox;
  }
}

async function navigation(): Promise<boolean> {
  const handle = lx.nav.open({ page: 'detail', params: { id: 1 } });
  handle.send({ draft: 'hi' });
  handle.onMessage((message) => { const typing: boolean = message.typing; void typing; });
  // @ts-expect-error the opener sends the page's declared `in`
  handle.send({ typing: true });
  lx.nav.open({ page: 'settings' }).send({ anything: 1 });
  await handle.opened;
  const result = await handle.result;
  await lx.nav.go({ page: 'settings' });
  await lx.nav.go({ page: 'settings', params: {} });
  // @ts-expect-error a page that declares no params is opened without any
  lx.nav.go({ page: 'settings', params: { from: 'x' } });
  await lx.nav.go({ page: 'link', params: { from: 'x', n: 1 } });
  // A page without Logic has no declaration to check against.
  await lx.nav.go({ page: 'home', params: { from: 'x' } });
  await lx.nav.go({ tab: 'home' });
  await lx.nav.reset({ tab: 'home' });
  await lx.nav.go({ tab: 'feed', params: { item: '7' } });
  await lx.nav.go({ tab: 'feed' });
  await lx.nav.reset({ tab: 'feed', params: { item: '7' } });
  // @ts-expect-error a tab's params are checked against its page's declaration
  lx.nav.go({ tab: 'feed', params: { item: 7 } });
  // @ts-expect-error a tab page with a required param takes no params from a switch
  lx.nav.go({ tab: 'inbox', params: { thread: 'a' } });
  // @ts-expect-error detail declares required params
  lx.nav.go({ page: 'detail' });
  // @ts-expect-error params are checked against the page's declaration
  lx.nav.go({ page: 'detail', params: { id: '1' } });
  // @ts-expect-error only tab roots are tabs
  lx.nav.go({ tab: 'settings' });
  // @ts-expect-error an unknown page
  lx.nav.go({ page: 'missing' });
  return result.status === 'ok' ? result.value.saved : false;
}

// lx.nav.open takes page targets with placement options, preserving params and handle typing.
async function surfaces(): Promise<boolean> {
  const sheet = lx.nav.open({ page: 'detail', params: { id: 1 } }, { placement: 'float' });
  sheet.send({ draft: 'hi' });
  // @ts-expect-error the opener sends the page's declared `in`
  sheet.send({ typing: true });
  lx.nav.open({ page: 'settings' }, { placement: 'window' });
  // @ts-expect-error detail declares required params
  lx.nav.open({ page: 'detail' }, { placement: 'float' });
  // @ts-expect-error params are checked against the page's declaration
  lx.nav.open({ page: 'detail', params: { id: '1' } });
  // @ts-expect-error an unknown page
  lx.nav.open({ page: 'missing' });
  const outcome = await sheet.result;
  return outcome.status === 'ok' ? outcome.value.saved : false;
}

export type RegistryGate = [typeof navigation, typeof surfaces];
