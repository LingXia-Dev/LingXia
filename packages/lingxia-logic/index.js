// Inside an lxplugin bundle, `__lx_scope__` binds the plugin's isolated `lx` parameter;
// in a host lxapp bundle, `globalThis.lx` is the host's own `lx`.
export const lx = typeof __lx_scope__ !== "undefined" ? __lx_scope__ : globalThis.lx;
export function requirePlugin(alias) {
  return globalThis.requirePlugin(alias);
}
export { packageText } from "./package-text.js";
export { format } from "./format.js";
export * from "@lingxia/types/page";
export * from "@lingxia/types/error";
