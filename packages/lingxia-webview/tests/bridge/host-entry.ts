// Bundled for test-host.mjs: Node cannot resolve the module build's
// extensionless imports.
export { getHost, subscribeHost } from '../../src/bridge/host';
export { textDirection } from '../../src/bridge/runtime-env';
export { registerCatalogues, t } from '../../src/bridge/i18n';
