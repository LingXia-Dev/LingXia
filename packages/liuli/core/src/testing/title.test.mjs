import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from './harness.mjs';

const isTight = node => (node.props.letterSpacing ?? 0) < 0;

test('a title is tighter unless it holds Chinese, Japanese, Korean or Arabic-script letters, whatever the page\'s language', async () => {
  const titles = [['Team goals', true], ['Цели', true], ['יעדים', true], ['128.4', true], ['Café 2', true], ['目标', false], ['Q3 目标', false], ['カナ', false], ['ひらがな', false], ['목표', false], ['الأهداف', false], ['اہداف', false]];
  for (const language of ['en-US', 'zh-CN']) {
    const screen = await renderPage(`
      import { Markdown } from '@liulidesign/core/Markdown';
      import { Section } from '@liulidesign/core/Section';
      export function render() {
        return <page>{${JSON.stringify(titles.map(([title]) => title))}.map(title => (
          <Section key={title} title={title}><Markdown source={'# ' + title} /></Section>
        ))}</page>;
      }`, { env: { language } });
    const headings = screen.queryAll(node => node.props.role === 'heading');
    assert.deepEqual(headings.map(isTight), titles.flatMap(([, wanted]) => [wanted, wanted]), language);
  }
});

test('a heading of runs is spaced by all its text, and an app\'s own tracking stays', async () => {
  const screen = await renderPage(`
    import { Markdown } from '@liulidesign/core/Markdown';
    export function render() {
      return <page>
        <Markdown source={'# Plan **计划** A'} />
        <Markdown source={'# Plan **B** A'} />
        <text className="tracking-tight" data-testid="own">计划</text>
      </page>;
    }`, { env: { language: 'zh-CN' } });
  assert.deepEqual(screen.queryAll(node => node.props.role === 'heading').map(isTight), [false, true]);
  assert.equal(isTight(screen.getByTestId('own')), true);
});
