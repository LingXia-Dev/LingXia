import { isLxError, type ActionOutcome, type LxError } from '../../src/index.js';
import type { LxError as LogicLxError, LxErrorCode } from '@lingxia/logic/error';

// Logic's class reaches a page as this shape, and the shape carries every field Logic's does.
declare const thrown: LogicLxError;
export const fromLogic: LxError<LxErrorCode> = thrown;
declare const shown: LxError<LxErrorCode>;
export const toLogicFields: Pick<LogicLxError, 'code' | 'message' | 'reason' | 'data'> = shown;

declare const caught: unknown;
if (isLxError(caught, 'E_NOT_FOUND')) {
  const code: 'E_NOT_FOUND' = caught.code;
  const message: string = caught.message;
  void code; void message;
}
if (isLxError(caught)) {
  // @ts-expect-error without a code argument, `code` stays a string
  const code: 'E_NOT_FOUND' = caught.code;
  void code;
}

declare const outcome: ActionOutcome<number>;
if (!outcome.ok) void (outcome.error satisfies LxError);
