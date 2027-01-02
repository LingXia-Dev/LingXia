import { ABORTED, FN, argumentContracts, subscriptionRows, type Row } from './contract.js';

// Valid calls badge the dock, show banners, notify or switch the host's
// preferences for everyone else on the session, so most tables only refuse.
const preferenceSetRows = (bad: string): readonly Row[] => [
  ['no value', [], 'E_INVALID_ARG'],
  ['number value', [1], 'E_INVALID_ARG'],
  ['unknown value', [bad], 'E_INVALID_ARG'],
];

const idRows = (): readonly Row[] => [
  ['no id', [], 'E_INVALID_ARG'],
  ['number id', [1], 'E_INVALID_ARG'],
  ['empty id', [''], 'E_INVALID_ARG'],
  ['unknown id resolves', ['nosuch'], 'ok'],
];

argumentContracts({
  'control.badge.set': {
    feature: 'control.badge',
    refuseOnly: true,
    rows: [
      ['no value', [], 'E_INVALID_ARG'],
      ['empty text', [''], 'E_INVALID_ARG'],
      ['negative count', [-1], 'E_INVALID_ARG'],
      ['fractional count', [1.5], 'E_INVALID_ARG'],
      ['object value', [{}], 'E_INVALID_ARG'],
      ['options not object', [1, 'x'], 'E_INVALID_ARG'],
      ['unknown surface', [1, { surface: 'moon' }], 'E_INVALID_ARG'],
    ],
  },
  'control.badge.clear': {
    feature: 'control.badge',
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['unknown surface', [{ surface: 'moon' }], 'E_INVALID_ARG'],
    ],
  },
  'host.banner.show': {
    feature: 'host.banner',
    refuseOnly: true,
    rows: [
      ['no options', [], 'E_INVALID_ARG'],
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['no title', [{}], 'E_INVALID_ARG'],
      ['number title', [{ title: 1 }], 'E_INVALID_ARG'],
      ['three actions', [{ title: 't', actions: [{}, {}, {}] }], 'E_INVALID_ARG'],
      ['unknown background', [{ title: 't', background: 'neon' }], 'E_INVALID_ARG'],
    ],
  },
  'host.banner.dismiss': { feature: 'host.banner', rows: idRows() },
  'host.notification.show': {
    feature: 'host.notification',
    refuseOnly: true,
    rows: [
      ['no options', [], 'E_INVALID_ARG'],
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['no title', [{}], 'E_INVALID_ARG'],
      ['number title', [{ title: 1 }], 'E_INVALID_ARG'],
    ],
  },
  'host.notification.cancel': { feature: 'host.notification', rows: idRows() },
  'control.screenshot': [
    ['options not object', ['x'], 'E_INVALID_ARG'],
    ['window id not a window', [{ windowId: 'x' }], 'E_INVALID_ARG'],
    // A large window needs a full capture, composite and downsample in a debug host.
    ['current window', [], 'ok', { largeDisplaySettleMs: 20_000 }],
  ],
  'control.preferences.appearance.set': { refuseOnly: true, rows: preferenceSetRows('purple') },
  'control.preferences.contrast.set': { refuseOnly: true, rows: preferenceSetRows('max') },
  'control.preferences.language.set': { refuseOnly: true, rows: preferenceSetRows('not a tag!') },
  'control.preferences.appearance.watch': subscriptionRows(),
  'control.preferences.contrast.watch': subscriptionRows(),
  'control.preferences.theme.watch': subscriptionRows(),
  'control.preferences.theme.set': {
    refuseOnly: true,
    rows: [
      ...preferenceSetRows('dark'),
      ['array instead of a file', [[]], 'E_INVALID_ARG'],
      ['negative radius', [{ radius: { lg: -1 } }], 'E_INVALID_ARG'],
      ['wildcard paint', [{ colors: { '*': '#fff' } }], 'E_INVALID_ARG'],
      ['wildcard in one look', [{ colors: { '*': { light: 'auto' } } }], 'E_INVALID_ARG'],
    ],
  },
  'control.preferences.theme.check': [
    ['no file', [], 'E_INVALID_ARG'],
    ['not a file', ['dark'], 'E_INVALID_ARG'],
    ['array instead of a file', [[]], 'E_INVALID_ARG'],
    ['automatic choice', ['auto'], 'ok'],
    ['product theme', [{}], 'ok'],
    ['accent throughout', [{ accent: '#0f766e', colors: { '*': 'auto', canvas: { dark: '#000' } } }], 'ok'],
    ['report invalid wildcard', [{ colors: { '*': 'red' } }], 'ok'],
    ['reports problems', [{ accent: 'oops' }], 'ok'],
  ],
  'control.preferences.theme.repair': [
    ['no file', [], 'E_INVALID_ARG'],
    ['options not object', [{}, 'x'], 'E_INVALID_ARG'],
    ['missing look', [{}, { keep: { color: 'text' } }], 'E_INVALID_ARG'],
    ['unknown look', [{}, { keep: { color: 'text', look: 'night' } }], 'E_INVALID_ARG'],
    ['unknown color', [{}, { keep: { color: 'unknown', look: 'dark' } }], 'E_INVALID_ARG'],
    ['keep a color', [{ accent: '#0f766e' }, { keep: { color: 'accent', look: 'dark' } }], 'ok'],
    ['bad paint', [{ accent: '#12' }], 'ok'],
    ['passing choice', [{ colors: { '*': 'auto' } }], 'ok', { then: 'theme' }],
    ['repaired setting', [{ radius: { lg: -1 } }], 'ok', { then: 'moved' }],
  ],
  'control.preferences.theme.withColor': [
    ['no file', [], 'E_INVALID_ARG'],
    ['no color', [{}, {}, 'red'], 'E_INVALID_ARG'],
    ['missing paint is not a reset', [{}, { color: 'accent' }], 'E_INVALID_ARG'],
    ['bad look', [{}, { color: 'accent', look: 'night' }, 'red'], 'E_INVALID_ARG'],
    ['computed', [{}, { color: 'selection' }, 'red'], 'E_INVALID_ARG'],
    ['bad value', [{}, { color: 'accent' }, 2], 'E_INVALID_ARG'],
    ['wildcard is not a color', [{}, { color: '*' }, 'auto'], 'E_INVALID_ARG'],
    ['reset to wildcard', [{ colors: { '*': 'auto', text: { light: '#222' } } }, { color: 'text' }, null], 'ok'],
    ['one entry', ['auto', { color: 'chart-3', look: 'dark' }, 'red'], 'ok'],
    ['reset', [{ accent: 'red' }, { color: 'accent' }, null], 'ok'],
  ],
  'control.preferences.language.watch': subscriptionRows(),
  'control.update.check': {
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['signal not a signal', [{ signal: 1 }], 'E_INVALID_ARG'],
      ['aborted signal', [{ signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'control.tray.update': {
    feature: 'control.tray',
    refuseOnly: true,
    rows: [
      ['no patch', [], 'E_INVALID_ARG'],
      ['patch not object', ['x'], 'E_INVALID_ARG'],
      ['number title', [{ title: 1 }], 'E_INVALID_ARG'],
      ['string visible', [{ visible: 'x' }], 'E_INVALID_ARG'],
      ['number icon', [{ icon: 1 }], 'E_INVALID_ARG'],
      ['missing icon', [{ icon: 'no/such.png' }], 'E_NOT_FOUND'],
      ['absolute icon', [{ icon: '/etc/hosts' }], 'E_INVALID_ARG'],
    ],
  },
  'control.tray.onClick': { feature: 'control.tray', rows: subscriptionRows() },
  'control.tray.menu.replace': {
    feature: 'control.tray',
    refuseOnly: true,
    rows: [
      ['no items', [], 'E_INVALID_ARG'],
      ['items not array', ['x'], 'E_INVALID_ARG'],
      ['empty item', [[{}]], 'E_INVALID_ARG'],
      ['number label', [[{ label: 1 }]], 'E_INVALID_ARG'],
      ['empty label', [[{ label: ' ' }]], 'E_INVALID_ARG'],
      ['onSelect not function', [[{ label: 'a', onSelect: 1 }]], 'E_INVALID_ARG'],
      ['string separator', [[{ separator: 'yes' }]], 'E_INVALID_ARG'],
    ],
  },
});
