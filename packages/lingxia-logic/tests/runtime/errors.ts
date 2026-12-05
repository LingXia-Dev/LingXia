import { definePage, isLxError, LxError, type, type ErrorOf } from "@lingxia/logic";

// A page declares its app codes; actions, streams and channel handlers throw them.
const page = definePage({
  errors: type<{ E_OUT_OF_STOCK: { sku: string }; E_CLOSED: undefined }>(),
  actions: {
    buy(sku: string) {
      if (sku === "") throw new LxError("closed", { code: "E_CLOSED" });
      throw new LxError("out of stock", { code: "E_OUT_OF_STOCK", data: { sku } });
    },
    async *watch() {
      yield 1;
      throw new LxError("gone", { code: "E_OUT_OF_STOCK", data: { sku: "tea" } });
    },
  },
});

declare const failure: ErrorOf<typeof page>;
if (isLxError(failure, "E_OUT_OF_STOCK")) {
  const sku: string = failure.data.sku;
  void sku;
}
if (isLxError(failure, "E_CLOSED")) {
  const none: undefined = failure.data;
  void none;
}
// Framework codes stay in the union.
if (isLxError(failure, "E_NOT_FOUND")) {
  const code: "E_NOT_FOUND" = failure.code;
  void code;
}
if (failure.code === "E_OUT_OF_STOCK") {
  const sku: string = failure.data.sku;
  void sku;
}
// @ts-expect-error E_OUT_OF_STOKC is not a code this page fails with
void isLxError(failure, "E_OUT_OF_STOKC");

definePage({
  // @ts-expect-error an error key is E_ and upper snake case
  errors: type<{ outOfStock: { sku: string } }>(),
  actions: {},
});
