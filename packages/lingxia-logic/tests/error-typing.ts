import { isLxError, LxError } from "../src/index.js";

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
  if (isLxError(caught, "E_OUT_OF_STOCK")) {
    const code: "E_OUT_OF_STOCK" = caught.code;
    return code;
  }
  // @ts-expect-error the code argument has the code shape
  if (isLxError(caught, "NOT_FOUND")) return "";
  return "";
}

// A typed error takes only its own codes, and the match types `data`.
declare const typed: LxError<"E_OUT_OF_STOCK", { sku: string }> | LxError<"E_TIMEOUT">;
if (isLxError(typed, "E_OUT_OF_STOCK")) {
  const sku: string | undefined = typed.data?.sku;
  void sku;
}
// @ts-expect-error E_OUT_OF_STOKC is not a code this error carries
void isLxError(typed, "E_OUT_OF_STOKC");

// A mock builds its rejection as the host does: the code is required, the rest optional.
const denied = new LxError("no photos", { code: "E_PERMISSION_DENIED", reason: "photoPermissionDenied" });
void (denied instanceof LxError && denied.code === "E_PERMISSION_DENIED");
// @ts-expect-error an LxError without a code cannot be branched on
void new LxError("x");
// @ts-expect-error a code is E_ and upper snake case
void new LxError("x", { code: "E_out_of_stock" });

// An app throws its own code with typed data.
const outOfStock = new LxError("out of stock", { code: "E_OUT_OF_STOCK", data: { sku: "tea" } });
const thrownCode: "E_OUT_OF_STOCK" = outOfStock.code;
const thrownSku: string | undefined = outOfStock.data?.sku;
void [thrownCode, thrownSku];

export type ErrorTypingGate = [typeof branchesOnCodes];
