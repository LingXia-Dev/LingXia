import { viewAbi, viewContract } from '../src/generated/wire.js';
import { CHECKPOINT, insertCheckpoints } from './checkpoints.mjs';

/** Lines `wrapScript` puts before the body: the manifest and the wrapper's opening line. */
export const PREFIX_LINES = 2;

// A bundle runs only on a host built from the same View contract: `viewAbi` and `contract` both equal.
export function moduleManifest(compiler, extra = {}) {
  return {
    viewAbi,
    contract: viewContract,
    compiler,
    checkpoints: extra.checkpoints ?? 0,
    ...(extra.chunkBuildId ? { chunkBuildId: extra.chunkBuildId } : {}),
    ...(extra.catalogueChunk ? { catalogueChunk: extra.catalogueChunk } : {}),
    ...(extra.catalogueSource ? { catalogueSource: extra.catalogueSource } : {}),
    ...(extra.catalogueLanguages?.length ? { catalogueLanguages: extra.catalogueLanguages } : {}),
  };
}

/**
 * The classic script every View file is: its completion value is the function the host calls with
 * `(require, module, module.exports, abort)`. `body` already holds its checkpoints; the whole script
 * must hold exactly `manifest.checkpoints` of them.
 */
export function wrapScript(manifest, body) {
  const json = JSON.stringify(manifest);
  const text = `// LingXia View module; ${json}
(function (require, module, exports, __lx_abort) {"use strict"; {const host = globalThis.__lingxiaViewHost; if (!host || host.viewAbi !== ${manifest.viewAbi} || host.contract !== ${JSON.stringify(manifest.contract)}) throw Error('VIEW_COMPAT: this View bundle needs View contract ${manifest.viewAbi}/${manifest.contract}, but the native host has ' + (host ? host.viewAbi + '/' + host.contract : 'none') + '; build the lxapp and the app with the same LingXia version');}
${body}${body.endsWith('\n') ? '' : '\n'}})
`;
  // The statement as inserted, counted as text: parsing the whole bundle again cost an
  // interpreting engine (QuickJS) as much as building it. The tests count by syntax.
  const found = text.split(CHECKPOINT).length - 1;
  if (found !== manifest.checkpoints) throw Error(`View compiler: the built module holds ${found} abort checkpoints, not the ${manifest.checkpoints} inserted`);
  return text;
}

// A warm dev compiler rebuilds the same chunk and catalogues on every save.
const scripts = new Map();

/** `body`, esbuild's CommonJS output, with its checkpoints and wrapper. */
export function viewScript(compiler, extra, body) {
  const key = `${compiler}\0${JSON.stringify(extra)}\0${body}`;
  let text = scripts.get(key);
  if (text === undefined) {
    const spliced = insertCheckpoints(body);
    text = wrapScript(moduleManifest(compiler, { ...extra, checkpoints: spliced.count }), spliced.code);
    if (scripts.size >= 16) scripts.delete(scripts.keys().next().value);
  }
  scripts.delete(key);
  scripts.set(key, text);
  return text;
}
