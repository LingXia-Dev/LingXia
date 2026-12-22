import assert from "node:assert/strict";
import { isLxError, LxError, LX_ERROR_CODES } from "../dist/error.js";

// A host rejection is an Error with a string `code`; the guard reads its shape, not its class.
const rejection = (code, message = "failed", data) => Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
for (const code of LX_ERROR_CODES) assert.equal(isLxError(rejection(code)), true, code);
assert.equal(isLxError(rejection("E_SOMETHING_NEWER")), true, "a code this package predates is still an lx error");
assert.equal(isLxError({ code: "E_NOT_FOUND", message: "plain object from another engine" }), true);
// A View's transport failure and an app's own code are lx errors too.
for (const code of ["BRIDGE_NOT_READY", "OUT_OF_STOCK", "HTTP2"]) assert.equal(isLxError({ code, message: "m" }), true, code);
for (const input of [null, undefined, "E_ABORT", {}, new Error("x"), { code: 1000, message: "m" }, { code: "E_ABORT" }, { code: "e_abort", message: "m" }, { code: "E_", message: "m" }, { code: "OUT__OF", message: "m" }, { code: "ENOENT_", message: "m" }]) {
  assert.equal(isLxError(input), false, JSON.stringify(input));
}
const frozen = Object.freeze(rejection("E_IO"));
assert.equal(isLxError(frozen), true, "the guard does not modify the caught value");

// Built by a mock: the fields are set, and every instance passes the guard.
const built = new LxError("no photos", { code: "E_PERMISSION_DENIED", reason: "photoPermissionDenied", data: { n: 1 }, cause: "c" });
assert.deepEqual([built.code, built.reason, built.data.n, built.cause, built.message], ["E_PERMISSION_DENIED", "photoPermissionDenied", 1, "c", "no photos"]);
assert.equal(isLxError(built), true);
assert.equal(isLxError(built, "E_PERMISSION_DENIED"), true, "the code argument narrows to that code");
assert.equal(isLxError(built, "E_NOT_FOUND"), false);
assert.equal("reason" in new LxError("x", { code: "E_IO" }), false, "an absent field stays absent");
assert.equal(isLxError(new LxError("as the host builds it")), true, "an instance is an lx error before its fields are set");
assert.equal(built.name, "LxError");

// A code outside the grammar is refused at the `new`, which TS alone cannot do.
assert.equal(new LxError("x", { code: "OUT_OF_STOCK" }).code, "OUT_OF_STOCK");
for (const code of ["E_OUT_OF_STOCK", "VIEW_BROKEN", "BRIDGE_X", "out_of_stock", "OUT__OF", undefined]) {
  assert.throws(() => new LxError("x", { code }), (e) => e instanceof LxError && e.code === "E_INVALID_ARG" && e.data.path === "code", String(code));
}
console.log("lx error guard passed.");
