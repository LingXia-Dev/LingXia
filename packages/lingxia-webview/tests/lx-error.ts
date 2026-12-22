// A WebView page's LxError is the shape Logic's class arrives as, and the one a GPU page sees.
import type { LxError } from '../dist/bridge/index.js';
import type { LxError as LogicLxError, LxErrorCode } from '@lingxia/logic/error';
import type { LxError as ViewLxError } from '@lingxia/view';

declare const thrown: LogicLxError;
export const fromLogic: LxError<LxErrorCode> = thrown;
declare const shown: LxError<LxErrorCode>;
export const toLogicFields: Pick<LogicLxError, 'name' | 'code' | 'message' | 'reason' | 'data'> = shown;

declare const webview: LxError;
declare const view: ViewLxError;
export const toView: ViewLxError = webview;
export const fromView: LxError = view;
