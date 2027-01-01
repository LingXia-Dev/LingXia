import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';

const require = createRequire(new URL('../lxapp/package.json', import.meta.url));
const { render } = await import(pathToFileURL(require.resolve('@lingxia/view/testing')));
const page = fileURLToPath(new URL('../lxapp/pages/record/index.tsx', import.meta.url));

test('Cloud explains the direct connection and clears the key on provider change', async () => {
  const screen = await render(page, {
    data: { language:'zh', supported:true, installed:true, levels:Array(40).fill(0),
      durationMs:0, size:0, text:'', partial:'', results:[] },
    actions: { start(){}, stop(){}, cancel(){}, language(){} },
  });
  const choose = async name => {
    screen.click(screen.getByRole('radio', {name}));
    await screen.settle();
  };
  await choose('Cloud');
  assert.ok(screen.getByText(/LingXia does not collect or store/));
  screen.click(screen.getByTestId('speech-key'));
  await screen.settle();
  const input = () => screen.getByTestId('speech-code');
  screen.fill(input(), 'fixture');
  await screen.settle();
  assert.equal(input().value,'fixture');
  await choose('Qwen');
  assert.equal(input().value,'');
});

test('uninstalled language options include Cantonese, traditional Chinese and Japanese', async () => {
  const selected = [];
  const screen = await render(page, {
    data: { language:'en', supported:true, installed:false, downloadBytes:33400935,
      levels:Array(40).fill(0), durationMs:0, size:0, text:'', partial:'', results:[] },
    actions: { start(){}, stop(){}, install(){}, language({language}){ selected.push(language); } },
  });
  for (const [query, value] of [['Cantonese','yue'],['繁體','zh-Hant'],['日语','ja'],['vi','vi']]) {
    screen.click(screen.getByTestId('speech-language'));
    screen.fill(screen.getByTestId('speech-language-search'), query);
    screen.click(screen.getByTestId('speech-language-' + value));
    await screen.settle();
  }
  assert.deepEqual(selected, ['yue','zh-Hant','ja','vi']);
});

const setup = { language:'zh', supported:true, installed:false, downloadBytes:33400935,
  levels:Array(40).fill(0), durationMs:0, size:0, text:'', partial:'', results:[] };

test('a missing model is the whole page, and the settings sheet downloads it with its progress', async () => {
  const calls = [];
  const actions = { start(){}, stop(){}, cancel(){}, language(){},
    install(){ calls.push('install'); }, cancelDownload(){ calls.push('cancel'); } };
  const screen = await render(page, { data: setup, actions });
  assert.equal(screen.queryByTestId('record-start'), null);
  screen.click(screen.getByTestId('record-settings'));
  await screen.settle();
  screen.click(screen.getByTestId('speech-sheet-install'));
  await screen.settle();
  assert.deepEqual(calls, ['install']);

  // The sheet stays open while the download it started runs.
  screen.rerender({ data: {...setup, downloading:true, progress:42} });
  await screen.settle();
  assert.equal(screen.getByTestId('speech-sheet-install-progress').value, 42);
  assert.equal(screen.queryByTestId('record-start'), null);
  screen.click(screen.getByTestId('speech-sheet-install-cancel'));
  await screen.settle();
  assert.deepEqual(calls, ['install','cancel']);
});

test('Recorder plays the clip back and never asks for a server or a model', async () => {
  const calls = [];
  const screen = await render(page, {
    data: { ...setup, size:32044, clipRate:16000, durationMs:1000,
      audio:{ playback:'paused', positionMs:0, durationMs:1000 } },
    actions: { start(input){ calls.push(input); }, stop(){}, cancel(){}, language(){}, play(){ calls.push('play'); }, pause(){} },
  });
  screen.click(screen.getByRole('radio', {name:'Recorder'}));
  await screen.settle();
  assert.equal(screen.queryByTestId('speech-model-setup'), null);
  screen.click(screen.getByTestId('record-player-play'));
  screen.click(screen.getByTestId('record-start'));
  await screen.settle();
  assert.equal(calls[0], 'play');
  assert.equal(calls[1].rate, 16000);
  assert.equal(calls[1].asr, undefined);
});
