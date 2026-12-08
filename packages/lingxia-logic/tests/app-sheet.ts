import type { AppSurface, LxFeature, OpenAppSheetOptions } from '../src/index.js';

declare const lx: import('../src/index.js').Lx;

const feature: LxFeature = 'nav.appSheet';
void feature;

async function validSheetCalls() {
  const sheet: AppSurface = lx.nav.open({ app: 'com.example.shop' }, { placement: 'sheet' });
  await sheet.opened;
  void sheet.closed.then(event => event.reason);
  const shown: boolean = sheet.visible.get();
  void shown;
  if (sheet.placement === 'main') await sheet.focus();
  await sheet.close();
  const options: OpenAppSheetOptions = {
    placement: 'sheet',
    size: { height: '50%' },
    expandable: false,
    dismissible: false,
  };
  await lx.nav.open({ app: 'com.example.shop', page: 'detail', params: { id: '1' } }, options).opened;
  const plain: void = await lx.nav.go({ app: 'com.example.shop' });
  void plain;
}

async function invalidSheetCalls() {
  // @ts-expect-error a sheet opens another lxapp, not a page.
  lx.nav.open({ page: 'home' }, { placement: 'sheet' });
  // @ts-expect-error height is a percentage.
  lx.nav.open({ app: 'com.example.shop' }, { placement: 'sheet', size: { height: 0.7 } });
  // @ts-expect-error a sheet has no fallback list: desktop opens the app as usual.
  lx.nav.open({ app: 'com.example.shop' }, { placement: ['sheet', 'main'] });
  const sheet = lx.nav.open({ app: 'com.example.shop' }, { placement: 'sheet' });
  if (sheet.placement === 'sheet') {
    // @ts-expect-error a sheet is closed, never hidden.
    await sheet.hide();
  }
  // @ts-expect-error a handle is told of its close by `closed`.
  sheet.onClose(() => {});
  // @ts-expect-error go settles with nothing; the handle is lx.nav.open's.
  const handle: AppSurface = await lx.nav.go({ app: 'com.example.shop' });
  void handle;
}

void validSheetCalls;
void invalidSheetCalls;
