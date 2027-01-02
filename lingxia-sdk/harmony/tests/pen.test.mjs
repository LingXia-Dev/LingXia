import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const read = name => readFile(new URL(`../lingxia/src/main/ets/lxapp/${name}.ets`, import.meta.url), 'utf8');
const container = await read('LxAppContainer');
const navigation = await read('LxAppNavigation');
const part = (source, start, end) => source.slice(source.indexOf(start), source.indexOf(end, source.indexOf(start)));
const source = `
const TouchType = { Down: 0, Move: 1, Up: 2, Cancel: 3 }, SourceTool = { Pen: 1 };
const RefreshStatus = { Drag: 1, OverDrag: 2 }, HitTestMode = { Default: 0 };
const vp2px = n => n;
${part(container, 'const PULL_TRIGGER_VP', '// A refresh that ends')}
${part(navigation, 'const EDGE_BACK_SYSTEM_ZONE_VP', '/**')}
export const core = { keeps: false, holds: false };
const getCurrentLxapp = () => ({ appid: 'app' });
const LxAppContainer = { gpuScrollsRightAt: () => core.keeps || core.holds, gpuHoldsTouches: () => core.holds };
const gpuPageCanScrollVertically = () => core.keeps;
export class Pull {
  pullRefreshEnabled = true;
  isRefreshing = false;
  currentWebTag = 'page';
  gpuPages = new Map([['page', {token: 1, origin: [0, 0]}]]);
  pullOffsetVp = 0;
  refreshes = 0;
  noteRefreshShown() {}
  handlePullToRefresh() { this.refreshes++; }
  ${part(container, '  private notePullTouch(', '  /**')}
  bind(refresh) {
    refresh${part(container, '    .onTouchIntercept(', '    // The strip a pull opens')}
  }
}
export class Edge {
  backs = 0;
  edgeBackSwipeHeld = false;
  sheetAppId() { return ''; }
  handleSystemBackPress() { this.backs++; return true; }
  ${part(navigation, '  private resetEdgeBackSwipe()', '  private handleEdgeBackSwipeTouch(')}
  ${part(navigation, '  private handleEdgeBackSwipeTouch(', '  // Bubbles up')}
}
`;
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
});
const { Pull, Edge, core } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

function event(type, x, sourceTool, count = 1) {
  const point = { id: 1, windowX: x, windowY: 50 };
  return { type, sourceTool, touches: Array(count).fill(point), changedTouches: [point], stopPropagation() {} };
}

test('an armed pull stays cancelled through release, then a lone pen can refresh', () => {
  const pull = new Pull();
  const refresh = {};
  for (const name of ['onTouchIntercept', 'onRefreshing', 'pullDownRatio', 'refreshOffset', 'pullToRefresh',
    'onOffsetChange', 'onStateChange']) {
    refresh[name] = value => { refresh[name + 'Value'] = value; return refresh; };
  }
  pull.bind(refresh);
  refresh.onTouchInterceptValue(event(0, 20, 0));
  refresh.onStateChangeValue(2);
  refresh.onOffsetChangeValue(100);
  pull.bind(refresh);
  assert.equal(refresh.pullToRefreshValue, true);
  refresh.onTouchInterceptValue(event(0, 40, 1, 2));
  pull.bind(refresh);
  assert.equal(refresh.pullDownRatioValue, 0);
  assert.equal(refresh.pullToRefreshValue, false);
  refresh.onStateChangeValue(0);
  pull.isRefreshing = true;
  refresh.onRefreshingValue();
  assert.equal(pull.isRefreshing, false);
  assert.equal(pull.refreshes, 0);

  refresh.onTouchInterceptValue(event(0, 20, 1));
  refresh.onOffsetChangeValue(100);
  pull.bind(refresh);
  assert.equal(refresh.pullToRefreshValue, true);
  refresh.onRefreshingValue();
  assert.equal(pull.refreshes, 1);

  refresh.onTouchInterceptValue(event(0, 20, 1));
  core.keeps = true;
  refresh.onOffsetChangeValue(90);
  core.keeps = false;
  pull.bind(refresh);
  assert.equal(refresh.pullToRefreshValue, false);
  refresh.onRefreshingValue();
  assert.equal(pull.refreshes, 1);
});

test('edge back yields to a scroller under the finger except from the very edge', () => {
  for (const [x, backs] of [[5, 1], [25, 0]]) {
    const edge = new Edge();
    edge.handleEdgeBackSwipeTouch(event(0, x, 0));
    core.keeps = true;
    edge.handleEdgeBackSwipeTouch(event(1, x + 24, 0));
    core.keeps = false;
    edge.handleEdgeBackSwipeTouch(event(1, x + 30, 0));
    assert.equal(edge.backs, backs, `from ${x}`);
  }
});

test('edge back yields to a pinch or a pen beside a hand, from the very edge too', () => {
  for (const x of [5, 25]) {
    for (const begunBefore of [true, false]) {
      const edge = new Edge();
      core.holds = begunBefore;
      edge.handleEdgeBackSwipeTouch(event(0, x, 0));
      core.holds = true;
      edge.handleEdgeBackSwipeTouch(event(1, x + 24, 0));
      core.holds = false;
      edge.handleEdgeBackSwipeTouch(event(1, x + 30, 0));
      assert.equal(edge.backs, 0);
      edge.handleEdgeBackSwipeTouch(event(0, x, 1));
      edge.handleEdgeBackSwipeTouch(event(1, x + 24, 1));
      assert.equal(edge.backs, 1);
    }
  }
});
