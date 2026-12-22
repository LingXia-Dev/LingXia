import { ABORTED, argumentContracts, type Row } from './contract.js';

// A valid call opens a system picker that waits for a person, so these only refuse.
const fileRows: readonly Row[] = [
  ['options not object', ['x'], 'E_INVALID_ARG'],
  ['filters not array', [{ filters: 'x' }], 'E_INVALID_ARG'],
  ['filter without extensions', [{ filters: [{}] }], 'E_INVALID_ARG'],
  ['number extensions', [{ filters: [{ extensions: 1 }] }], 'E_INVALID_ARG'],
  ['native startIn path', [{ startIn: '/etc' }], 'E_INVALID_ARG'],
  ['startIn handle on a read-only pick', [{ startIn: { id: 'missing-handle' } }], 'E_INVALID_ARG'],
  ["startIn in another app's files", [{ startIn: 'lx://lxapp/other.app/docs' }], 'E_INVALID_ARG'],
  ['startIn path stepping up', [{ startIn: 'lx://temp/x/../y' }], 'E_INVALID_ARG'],
  ['aborted signal', [{ signal: ABORTED }], 'E_ABORT'],
];

argumentContracts({
  'pick.file': {
    refuseOnly: true,
    rows: [
      ...fileRows,
      ['invalid mode', [{ mode: 'write' }], 'E_INVALID_ARG'],
      ['readwrite with native startIn', [{ mode: 'readwrite', startIn: '/etc' }], 'E_INVALID_ARG'],
      ['readwrite with unknown startIn handle', [{ mode: 'readwrite', startIn: { id: 'missing-handle' } }], 'E_INVALID_ARG'],
      ['readwrite with aborted signal', [{ mode: 'readwrite', signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'pick.files': {
    refuseOnly: true,
    rows: [
      ...fileRows,
      ['mode not allowed', [{ mode: 'readwrite' }], 'E_INVALID_ARG'],
    ],
  },
  'pick.saveFile': {
    refuseOnly: true,
    rows: [
      ['no options', [], 'E_INVALID_ARG'],
      ['empty suggestedName', [{ suggestedName: '' }], 'E_INVALID_ARG'],
      ['both data and from', [{ suggestedName: 'a.md', data: 'x', from: 'lx://userdata/a.md' }], 'E_INVALID_ARG'],
      ['native startIn path', [{ suggestedName: 'a.md', startIn: '/etc' }], 'E_INVALID_ARG'],
      ['unknown startIn handle', [{ suggestedName: 'a.md', startIn: { id: 'missing-handle' } }], 'E_INVALID_ARG'],
      ["startIn in another app's files", [{ suggestedName: 'a.md', startIn: 'lx://lxapp/other.app/docs' }], 'E_INVALID_ARG'],
      ['startIn path stepping up', [{ suggestedName: 'a.md', startIn: 'lx://temp/x/../y' }], 'E_INVALID_ARG'],
      ['missing from file', [{ suggestedName: 'a.md', from: 'lx://userdata/does-not-exist-save.md' }], 'E_NOT_FOUND'],
      ['aborted signal', [{ suggestedName: 'a.md', signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'pick.directory': {
    feature: 'pick.directory',
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ["startIn in another app's files", [{ startIn: 'lx://lxapp/other.app/docs' }], 'E_INVALID_ARG'],
      ['startIn path stepping up', [{ startIn: 'lx://temp/x/../y' }], 'E_INVALID_ARG'],
      ['aborted signal', [{ signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'pick.media': {
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['empty sources', [{ sources: [] }], 'E_INVALID_ARG'],
      ['unknown source', [{ sources: ['moon'] }], 'E_INVALID_ARG'],
      ['unknown kind', [{ kinds: ['moon'] }], 'E_INVALID_ARG'],
      ['string limit', [{ limit: 'x' }], 'E_INVALID_ARG'],
      ['zero limit', [{ limit: 0 }], 'E_INVALID_ARG'],
      ['aborted signal', [{ signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'pick.capture': {
    feature: 'pick.camera',
    refuseOnly: true,
    rows: [
      ['no options', [], 'E_INVALID_ARG'],
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['no kind', [{}], 'E_INVALID_ARG'],
      ['unknown kind', [{ kind: 'audio' }], 'E_INVALID_ARG'],
      ['aborted signal', [{ kind: 'image', signal: ABORTED }], 'E_ABORT'],
    ],
  },
  'pick.code': {
    feature: 'pick.code',
    refuseOnly: true,
    rows: [
      ['options not object', ['x'], 'E_INVALID_ARG'],
      ['unknown format', [{ formats: ['moon'] }], 'E_INVALID_ARG'],
      ['aborted signal', [{ signal: ABORTED }], 'E_ABORT'],
    ],
  },
});
