// Every case of the platform modules beside this file, from the lxapp's Logic:
//   lxdev app eval --timeout-ms 20000 "$(cat matrix.js)"
const call = async (route, text) => {
  try {
    return await __lingxiaNative.invoke(route, { text });
  } catch (e) {
    return { code: e.code, message: e.message };
  }
};
const results = {};
for (const text of ['hi', '', 'throw', 'bad', 'later']) {
  results[text || '(empty)'] = await call('echo.shout', text);
}
// Within a second: a dropped reply is E_INTERNAL on Apple and Windows, E_TIMEOUT elsewhere.
for (const text of ['drop', 'never']) {
  results[text] = await call('echo.hurry', text);
}
results.again = await call('echo.shout', 'again');
results['echo.say'] = await call('echo.say', 'plain');
return results;
