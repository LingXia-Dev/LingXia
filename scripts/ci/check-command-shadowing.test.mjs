import assert from 'node:assert/strict';
import { test } from 'node:test';
import { shadowing } from './check-command-shadowing.mjs';

test('a file named after a command with a PATHEXT extension shadows it', () => {
  assert.deepEqual(shadowing(['node.js', 'NPM.CMD', 'tsc.vbs', 'git.exe']), ['node.js', 'NPM.CMD', 'tsc.vbs', 'git.exe']);
});

test('other names and non-PATHEXT extensions do not', () => {
  assert.deepEqual(shadowing(['index.node.js', 'node.mjs', 'node.ts', 'node', 'nodes.js', 'package.json', '.node.js']), []);
});
