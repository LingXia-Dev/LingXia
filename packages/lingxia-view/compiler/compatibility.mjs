import { viewAbi } from '../src/generated/wire.js';
import { countCheckpoints, insertCheckpoints } from './checkpoints.mjs';

/** Lines `wrapScript` puts before the body: the manifest and the wrapper's opening line. */
export const PREFIX_LINES = 2;

// `minField` is a lower bound from what the page's source names (`fieldFloor`); the runtime's encoder
// refuses any later field the host lacks, so a page is never held to fields it does not write.
export function moduleManifest(compiler, extra = {}) {
  return {
    viewAbi,
    minField: extra.minField ?? 0,
    requiredFeatures: ['candidate-transactions', 'bounded-jobs', 'script-modules', ...(extra.requiredFeatures ?? [])],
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
 * `(require, module, module.exports, abort, Atomics.load)`. `body` already holds its checkpoints; the whole script
 * must hold exactly `manifest.checkpoints` of them.
 */
export function wrapScript(manifest, body) {
  const json = JSON.stringify(manifest);
  const text = `// LingXia View module; ${json}
(function (require, module, exports, __lx_abort, __lx_load) {"use strict"; {const host = globalThis.__lingxiaViewHost, required = ${json}; if (!host || host.viewAbi !== required.viewAbi || !Number.isInteger(host.maxField) || host.maxField < required.minField || !Array.isArray(host.features) || required.requiredFeatures.some(name => !host.features.includes(name))) throw Error('VIEW_COMPAT: this View bundle requires a compatible native host (ABI ' + required.viewAbi + ', field ' + required.minField + ', ' + required.requiredFeatures.join(', ') + ')');}
${body}${body.endsWith('\n') ? '' : '\n'}})
`;
  const found = countCheckpoints(text);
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
