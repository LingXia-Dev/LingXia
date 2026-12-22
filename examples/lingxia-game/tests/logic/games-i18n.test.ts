import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { URL } from 'node:url';
import { render } from '@lingxia/view/testing';

function catalogue(language: string): Record<string, { defaultMessage: string }> {
  return JSON.parse(readFileSync(new URL('../../i18n/' + language + '.json', import.meta.url), 'utf8'));
}

test('both catalogues cover every game and its results', () => {
  const en = catalogue('en-US'), zh = catalogue('zh-CN');
  assert.deepEqual(Object.keys(en).sort(), Object.keys(zh).sort());
  for (const key of Object.keys(en)) {
    assert.ok(en[key].defaultMessage.length && zh[key].defaultMessage.length, key);
    assert.doesNotMatch(en[key].defaultMessage, /\p{Script=Han}/u, key);
  }
});

for (const language of ['en-US', 'zh-CN']) {
  test(language + ' game titles, instructions and sound control', async () => {
    const messages = catalogue(language);
    const env = { language, viewport: { width: 320, height: 640 }, capsule: { x: 225, y: 6, width: 87, height: 32 } };
    const home = await render('pages/home/index.tsx', { env, data: { scores: { pond: 0, rides: 0, marble: 0 } } });
    for (const game of ['marble', 'pond', 'coaster', 'planet']) {
      assert.equal(home.getByTestId('home-' + game).name, messages[game + '.title'].defaultMessage);
    }
    const planet = await render('pages/planet/index.tsx', { env, data: { forest: '' }, actions: { games() {}, save() {} } });
    assert.equal(planet.getByTestId('planet').name, messages['planet.hint'].defaultMessage);
    const sky = () => planet.getByTestId('planet-sky');
    assert.equal(sky().name, messages['planet.night'].defaultMessage);
    planet.click(sky());
    assert.equal(sky().name, messages['planet.day'].defaultMessage);
    const board = await render('pages/marble/index.tsx', { env, data: { best: 0 }, actions: { games() {}, record() {} } });
    assert.equal(board.getByTestId('marble').name, messages['marble.hint'].defaultMessage);
    const sound = () => board.getByTestId('marble-sound');
    assert.equal(sound().name, messages['marble.mute'].defaultMessage);
    board.click(sound());
    assert.equal(sound().name, messages['marble.unmute'].defaultMessage);
  });
}
