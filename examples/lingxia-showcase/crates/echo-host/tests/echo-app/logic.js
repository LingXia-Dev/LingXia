// What `lingxia build` emits for `native.invoke(...)` from `@lingxia/native`.
globalThis.echo = {
  say: (text) => __lingxiaNative.invoke("echo.say", { text }),
  said: () => __lingxiaNative.invoke("echo.said"),
  // Leaves the channel open.
  chat: async (text) => {
    const channel = await __lingxiaNative.channel("echo.chat");
    channel.send({ text });
    return new Promise((resolve) => channel.onData(resolve));
  },
};
App({});
