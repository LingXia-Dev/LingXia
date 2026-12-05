// Entry of the `<script>` build (`@lingxia/webview/global`): the same page API as
// the module. The host already booted the bridge, so the build swaps
// `./bridge/index.js` for its side-effect-free parts.
export { pageReady, getView, subscribeView } from "./page.js";
export { holdLeaveGuard } from "./bridge/index.js";
export { getEnv, subscribeEnv } from "./runtime/index.js";
export { attachCanvas } from "./canvas/index.js";
