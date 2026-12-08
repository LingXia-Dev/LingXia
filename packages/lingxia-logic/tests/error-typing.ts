import { isLxError, LxError, type AppErrorCode, type LxReasonOf } from "../src/index.js";

declare const caught: unknown;

function branchesOnCodes(): string {
  if (isLxError(caught) && caught.code === "E_NOT_SUPPORTED") return caught.message;
  // @ts-expect-error numeric codes are gone
  if (isLxError(caught) && caught.code === 1002) return "";
  if (isLxError(caught, "E_NOT_FOUND")) {
    const code: "E_NOT_FOUND" = caught.code;
    return code;
  }
  // An app's own code narrows too.
  if (isLxError(caught, "OUT_OF_STOCK")) {
    const code: "OUT_OF_STOCK" = caught.code;
    return code;
  }
  return "";
}

// A framework code's reason is one it carries; the name is one of three.
declare const denial: LxError<"E_PERMISSION_DENIED">;
const known: LxReasonOf<"E_PERMISSION_DENIED"> = "notControlApp";
// @ts-expect-error stackFull comes with E_INVALID_STATE
const misplaced: LxReasonOf<"E_PERMISSION_DENIED"> = "stackFull";
const name: "LxError" | "AbortError" | "TimeoutError" = denial.name;
void [known, misplaced, name];

// App codes are upper snake case outside the framework's prefixes.
const appCode: AppErrorCode<"OUT_OF_STOCK"> = "OUT_OF_STOCK";
type IsNever<T> = [T] extends [never] ? true : false;
const notApp: [IsNever<AppErrorCode<"E_OUT_OF_STOCK">>, IsNever<AppErrorCode<"VIEW_X">>, IsNever<AppErrorCode<"BRIDGE_X">>, IsNever<AppErrorCode<"outOfStock">>] =
  [true, true, true, true];
void [appCode, notApp];

// A typed error takes only its own codes, and the match types `data`.
declare const typed: LxError<"OUT_OF_STOCK", { sku: string }> | LxError<"E_TIMEOUT">;
if (isLxError(typed, "OUT_OF_STOCK")) {
  const sku: string | undefined = typed.data?.sku;
  void sku;
}
// @ts-expect-error OUT_OF_STOKC is not a code this error carries
void isLxError(typed, "OUT_OF_STOKC");

// A mock builds its rejection as the host does: the code is required, the rest optional.
const denied = new LxError("no photos", { code: "E_PERMISSION_DENIED", reason: "photosPermissionDenied" });
void isLxError(denied, "E_PERMISSION_DENIED");
// @ts-expect-error an LxError without a code cannot be branched on
void new LxError("x");
// @ts-expect-error E_ codes are the framework's
void new LxError("x", { code: "E_OUT_OF_STOCK" });
// @ts-expect-error VIEW_ codes are the View's
void new LxError("x", { code: "VIEW_BROKEN" });
// @ts-expect-error a code is upper snake case
void new LxError("x", { code: "out_of_stock" });

// An app throws its own code with typed data.
const outOfStock = new LxError("out of stock", { code: "OUT_OF_STOCK", data: { sku: "tea" } });
const thrownCode: "OUT_OF_STOCK" = outOfStock.code;
const thrownSku: string | undefined = outOfStock.data?.sku;
void [thrownCode, thrownSku];

export type ErrorTypingGate = [typeof branchesOnCodes];
