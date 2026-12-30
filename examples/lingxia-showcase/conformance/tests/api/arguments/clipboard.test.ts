import { argumentContracts } from './contract.js';

// LOGIC-CLIPBOARD-001 exercises valid reads against known contents. A system pasteboard
// left by another app can require permission even with valid arguments.
argumentContracts({
  'clipboard.read': [
    ['options not object', ['text'], 'E_INVALID_ARG'],
    ['unknown type', [{ kind: 'html' }], 'E_INVALID_ARG'],
    ['number type', [{ kind: 1 }], 'E_INVALID_ARG'],
  ],
  'clipboard.write': [
    ['no item', [], 'E_INVALID_ARG'],
    ['item not object', ['text'], 'E_INVALID_ARG'],
    ['unknown type', [{ kind: 'html', text: 'x' }], 'E_INVALID_ARG'],
    ['text missing', [{ kind: 'text' }], 'E_INVALID_ARG'],
    ['image empty path', [{ kind: 'image', path: '' }], 'E_INVALID_ARG'],
    ['image native absolute', [{ kind: 'image', path: '/tmp/a.png' }], 'E_INVALID_ARG'],
  ],
  'clipboard.writeText': [
    ['no text', [], 'E_INVALID_ARG'],
    ['number text', [1], 'E_INVALID_ARG'],
    ['over 1 MiB', ['x'.repeat(1024 * 1024 + 1)], 'E_INVALID_ARG'],
  ],
});
