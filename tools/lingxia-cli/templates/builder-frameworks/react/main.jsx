import { mountPage } from "@lingxia/webview/react/entry";
/* {{APP_IMPORT}} */
/* {{PAGE_BRIDGE_IMPORT}} */

mountPage(App, { waitForState: /* {{WAIT_FOR_STATE}} */, /* {{MESSAGES}} */ });
