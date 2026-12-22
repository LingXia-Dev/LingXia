// What `lingxia build` emits for `native.invoke(...)` from `@lingxia/native`.
globalThis.echo = {
  say: (text) => __lingxiaNative.invoke("echo.say", { text }),
  said: () => __lingxiaNative.invoke("echo.said"),
};
App({});
