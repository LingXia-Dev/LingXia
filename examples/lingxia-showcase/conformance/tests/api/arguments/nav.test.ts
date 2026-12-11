import { argumentContracts, subscriptionRows, type Row } from './contract.js';

// A valid move would take the suite's page away, so navigation only refuses.
const targetRows: readonly Row[] = [
  ['no target', [], 'E_INVALID_ARG'],
  ['target not object', ['x'], 'E_INVALID_ARG'],
  ['empty target', [{}], 'E_INVALID_ARG'],
  ['number page', [{ page: 1 }], 'E_INVALID_ARG'],
  ['undeclared page', [{ page: 'nosuchpage' }], 'E_NOT_FOUND'],
  ['undeclared tab', [{ tab: 'nosuchtab' }], 'E_NOT_FOUND'],
];

argumentContracts({
  'nav.go': {
    refuseOnly: true,
    rows: [
      ...targetRows,
      ['two kinds', [{ url: 'https://example.com', app: 'x' }], 'E_INVALID_ARG'],
      ['unknown key', [{ page: 'home', extra: 1 }], 'E_INVALID_ARG'],
      ['options not object', [{ page: 'home' }, 'x'], 'E_INVALID_ARG'],
      ['placement for a page', [{ page: 'home' }, { placement: 'float' }], 'E_INVALID_ARG'],
      ['surface option for a page', [{ page: 'home' }, { key: 'k' }], 'E_INVALID_ARG'],
      ['non-boolean replace', [{ page: 'home' }, { replace: 'yes' }], 'E_INVALID_ARG'],
      ['option for a tab', [{ tab: 'home' }, { replace: true }], 'E_INVALID_ARG'],
      ['empty app', [{ app: '' }], 'E_INVALID_ARG'],
      ['sheet for an app', [{ app: 'x' }, { placement: 'sheet' }], 'E_INVALID_ARG'],
      ['relative url', [{ url: 'notaurl' }], 'E_INVALID_ARG'],
      ['number url', [{ url: 1 }], 'E_INVALID_ARG'],
      ['plain http', [{ url: 'http://example.com' }], 'E_INVALID_ARG'],
      ['option for a url', [{ url: 'https://example.com' }, { placement: 'aside' }], 'E_INVALID_ARG'],
      ['empty declared id', [{ declared: '' }], 'E_INVALID_ARG'],
      ['undeclared surface', [{ declared: 'nosuch' }], 'E_NOT_FOUND'],
      ['option for a declared surface', [{ declared: 'terminal' }, { key: 'k' }], 'E_INVALID_ARG'],
    ],
  },
  'nav.surface': [
    ['empty key', [''], 'E_INVALID_ARG'],
    ['unknown key', ['nosuch'], 'ok'],
  ],
  'nav.isPage': [
    ['a page', ['home'], 'ok'],
    ['unknown name', ['nosuchpage'], 'ok'],
    ['not a string', [1], 'ok'],
  ],
  'nav.reset': { refuseOnly: true, rows: targetRows },
  'nav.current.watch': subscriptionRows(),
  'nav.back': {
    refuseOnly: true,
    rows: [
      ['string count', ['x'], 'E_INVALID_ARG'],
      ['zero', [0], 'E_INVALID_ARG'],
      ['negative', [-1], 'E_INVALID_ARG'],
      ['fraction', [1.5], 'E_INVALID_ARG'],
    ],
  },
  'control.workspace.open': {
    refuseOnly: true,
    rows: [
      ['no target', [], 'E_INVALID_ARG'],
      ['target not object', ['x'], 'E_INVALID_ARG'],
      ['empty app', [{ app: '' }], 'E_INVALID_ARG'],
      ['unknown placement', [{ app: 'x' }, { placement: 'moon' }], 'E_INVALID_ARG'],
      ['window placement', [{ app: 'x' }, { placement: 'window' }], 'E_INVALID_ARG'],
      ['unknown option', [{ app: 'x' }, { placement: 'aside', bogus: 1 }], 'E_INVALID_ARG'],
      ['app not installed', [{ app: 'no.such.app' }, { placement: 'aside' }], 'E_NOT_FOUND', { then: 'opened' }],
    ],
  },
  'control.workspace.openDeclared': {
    refuseOnly: true,
    rows: [
      ['number declared id', [1], 'E_INVALID_ARG'],
      ['undeclared id', ['nosuch'], 'E_NOT_FOUND'],
    ],
  },
  'control.terminal.open': {
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['unknown placement', [{ placement: 'moon' }], 'E_INVALID_ARG'],
      ['window placement', [{ placement: 'window' }], 'E_INVALID_ARG'],
      ['number key', [{ key: 1 }], 'E_INVALID_ARG'],
    ],
  },
  'control.workspace.get': [
    ['no query', [], 'E_INVALID_ARG'],
    ['bare key', ['nosuch'], 'E_INVALID_ARG'],
    ['page key', [{ key: 'nosuch' }], 'E_INVALID_ARG'],
    ['unknown app', [{ app: 'nosuch' }], 'ok'],
    ['undeclared id', [{ declared: 'nosuch' }], 'ok'],
    ['number declared key', [{ declared: 'nosuch', key: 1 }], 'E_INVALID_ARG'],
  ],
  'control.workspace.collapse': {
    refuseOnly: true,
    rows: [['unknown slot', ['moon'], 'E_INVALID_ARG']],
  },
  'control.workspace.restore': {
    refuseOnly: true,
    rows: [['unknown slot', ['moon'], 'E_INVALID_ARG']],
  },
  'control.workspace.move': {
    refuseOnly: true,
    rows: [
      ['empty id', ['', { to: 'aside' }], 'E_INVALID_ARG'],
      ['bare target', ['chat', 'aside'], 'E_INVALID_ARG'],
      ['unknown target', ['chat', { to: 'moon' }], 'E_INVALID_ARG'],
      ['unknown option', ['chat', { to: 'aside', bogus: 1 }], 'E_INVALID_ARG'],
    ],
  },
  // Refused at the call, before a page is pushed.
  'nav.open': {
    refuseOnly: true,
    rows: [
      ['no target', [], 'E_INVALID_ARG'],
      ['target not object', ['x'], 'E_INVALID_ARG'],
      ['empty target', [{}], 'E_INVALID_ARG'],
      ['number page', [{ page: 1 }], 'E_INVALID_ARG'],
      ['tab target', [{ tab: 'home' }], 'E_INVALID_ARG'],
      ['declared target', [{ declared: 'terminal' }], 'E_INVALID_ARG'],
      ['app without sheet', [{ app: 'x' }], 'E_INVALID_ARG'],
      ['unknown placement', [{ page: 'home' }, { placement: 'moon' }], 'E_INVALID_ARG'],
      ['main for a page', [{ page: 'home' }, { placement: 'main' }], 'E_INVALID_ARG'],
      ['surface option without placement', [{ page: 'home' }, { key: 'k' }], 'E_INVALID_ARG'],
      ['plain http', [{ url: 'http://example.com' }], 'E_INVALID_ARG'],
      ['edge without aside', [{ url: 'https://example.com' }, { edge: 'start' }], 'E_INVALID_ARG'],
      ['window for a url', [{ url: 'https://example.com' }, { placement: 'window' }], 'E_INVALID_ARG'],
      ['undeclared page', [{ page: 'nosuchpage' }], 'E_NOT_FOUND'],
      ['options not object', [{ page: 'home' }, 'x'], 'E_INVALID_ARG'],
      ['replace', [{ page: 'home' }, { replace: true }], 'E_INVALID_ARG'],
      ['reuse', [{ page: 'home' }, { reuse: true }], 'E_INVALID_ARG'],
    ],
  },
});
