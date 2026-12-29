// What `lingxia build` emits for `native.invoke(...)` from `@lingxia/native`.
globalThis.echo = {
  say: (text) => __lingxiaNative.invoke("echo.say", { text }),
  said: () => __lingxiaNative.invoke("echo.said"),
  // Leaves the channel open, and reachable: only the end of this Logic closes it.
  chat: async (text) => {
    const channel = await __lingxiaNative.channel("echo.chat");
    globalThis.chatting = channel;
    channel.send({ text });
    return new Promise((resolve) => channel.onData(resolve));
  },
};
App({});
