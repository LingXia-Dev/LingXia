/**
 * `@lingxia/test/runner`: what runs tests and renders their results — lxdev
 * drives it through the runtime's global controller, and this package's own
 * tests import it. A suite rarely needs it: `rawAutomation()` for setup a
 * run needs before any test; `trackPublicSurface` and the `LX_*` surface
 * inventory for a conformance suite.
 */
export { run, list, reset, rawAutomation, trackPublicSurface, skipTestFiles } from "./runtime.js";
export { renderJUnit } from "./junit.js";
export { PUBLIC_CAPABILITIES } from "./inventory.js";
export type { Capability, CapabilityLayer } from "./inventory.js";
export {
  LX_REQUIRED_RUNTIME_SHAPE_NAMES,
  LX_RETURNED_OBJECT_SURFACES,
  LX_RUNTIME_SURFACES,
} from "./catalogue.js";
export {
  VERSION,
  PACKAGE_NAME,
  DEFAULT_ACTION_TIMEOUT_MS,
  DEFAULT_TEST_TIMEOUT_MS,
} from "./version.js";
export type { LingxiaTestController } from "./host-types.js";
