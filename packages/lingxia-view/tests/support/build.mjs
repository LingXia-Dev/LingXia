// `buildPages` with the paths the CLI always names: no catalogues unless the test gives some, and
// the inputs record in the project. Pages build single-file, so a test can run one on its own;
// a test of the shared chunk passes `chunks: true`, as the CLI's builds are.
import { join } from 'node:path';
import { buildPages } from '../../compiler/index.mjs';

export const build = (root, pages, output, catalogs = {}, options = {}) =>
  buildPages(root, pages, output, catalogs, { messages: null, inputsRecord: join(root, '.lingxia', 'gpu-inputs.json'), chunks: false, ...options });

export const buildChunked = (root, pages, output, catalogs = {}, options = {}) => build(root, pages, output, catalogs, { chunks: true, ...options });
