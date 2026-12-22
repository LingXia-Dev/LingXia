import { definePage, isLxError, LxError, type, type ErrorOf } from "@lingxia/logic";

// A page declares its app codes; actions, streams and channel handlers throw them.
const page = definePage({
  errors: type<{ OUT_OF_STOCK: { sku: string }; CLOSED: undefined }>(),
  actions: {
    buy(sku: string) {
      if (sku === "") throw new LxError("closed", { code: "CLOSED" });
      throw new LxError("out of stock", { code: "OUT_OF_STOCK", data: { sku } });
    },
    async *watch() {
      yield 1;
      throw new LxError("gone", { code: "OUT_OF_STOCK", data: { sku: "tea" } });
    },
  },
});

declare const failure: ErrorOf<typeof page>;
if (isLxError(failure, "OUT_OF_STOCK")) {
  const sku: string = failure.data.sku;
  void sku;
}
if (isLxError(failure, "CLOSED")) {
  const none: undefined = failure.data;
  void none;
}
// Framework codes stay in the union.
if (isLxError(failure, "E_NOT_FOUND")) {
  const code: "E_NOT_FOUND" = failure.code;
  void code;
}
if (failure.code === "OUT_OF_STOCK") {
  const sku: string = failure.data.sku;
  void sku;
}
// @ts-expect-error OUT_OF_STOKC is not a code this page fails with
void isLxError(failure, "OUT_OF_STOKC");

definePage({
  // @ts-expect-error an error key is upper snake case
  errors: type<{ outOfStock: { sku: string } }>(),
  actions: {},
});
definePage({
  // @ts-expect-error E_ codes are the framework's
  errors: type<{ E_OUT_OF_STOCK: { sku: string } }>(),
  actions: {},
});
