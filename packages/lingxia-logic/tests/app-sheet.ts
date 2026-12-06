import type { LxFeature, OpenAppSheetOptions, SheetSurface } from '../src/index.js';

declare const lx: import('../src/index.js').Lx;

const feature: LxFeature = 'nav.appSheet';
void feature;

async function validSheetCalls() {
  const sheet: SheetSurface = await lx.nav.go({ app: 'com.example.shop' }, { placement: 'sheet' });
  sheet.onClose(event => void event.reason);
  await sheet.close();
  const options: OpenAppSheetOptions = {
    placement: 'sheet',
    size: { height: '50%' },
    expandable: false,
    dismissible: false,
  };
  await lx.nav.go({ app: 'com.example.shop', page: 'detail', params: { id: '1' } }, options);
  const plain: void = await lx.nav.go({ app: 'com.example.shop' });
  void plain;
}

async function invalidSheetCalls() {
  // @ts-expect-error a sheet opens another lxapp, not a page.
  await lx.nav.go({ page: 'home' }, { placement: 'sheet' });
  // @ts-expect-error height is a percentage.
  await lx.nav.go({ app: 'com.example.shop' }, { placement: 'sheet', size: { height: 0.7 } });
  const sheet = await lx.nav.go({ app: 'com.example.shop' }, { placement: 'sheet' });
  // @ts-expect-error a sheet is closed, never hidden.
  await sheet.hide();
  // @ts-expect-error a sheet has no fallback list: desktop opens the app as usual.
  await lx.nav.go({ app: 'com.example.shop' }, { placement: ['sheet', 'main'] });
}

void validSheetCalls;
void invalidSheetCalls;
