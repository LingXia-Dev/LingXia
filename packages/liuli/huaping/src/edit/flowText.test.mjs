import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bindingGap, globalPoints } from '../geometry/binding.ts';
import { centerOf, contains, cornersOf, overlaps } from '../geometry/box.ts';
import { crossings, nearestOnRun, outlineOf } from '../geometry/outline.ts';
import { labelRoom, roughMeter, saysItsWords } from '../geometry/text.ts';
import { parseDrawing } from '../schema/parse.ts';
import { DEFAULT_STYLE } from './create.ts';
import { movedElements } from './edit.ts';
import { flowIn, flowOf } from './flowText.ts';

function drawing(source, style = {}, meter = roughMeter) {
  const flow = flowIn(source);
  assert.ok(flow, source);
  const elements = flowOf(flow, [315.25, -80.5], { ...DEFAULT_STYLE, ...style }, meter);
  const { problems, drawing } = parseDrawing({ elements });
  assert.deepEqual(problems, []);
  assert.deepEqual(drawing.elements, elements);
  const byId = id => elements.find(e => e.id === id);
  const labels = elements.filter(e => e.type === 'text');
  const named = words => byId(labels.find(e => e.originalText === words)?.containerId);
  const arrows = elements.filter(e => e.type === 'arrow');
  const shapes = elements.filter(e => ['rectangle', 'diamond', 'ellipse'].includes(e.type));
  const frames = elements.filter(e => e.type === 'frame');
  assert.equal(shapes.length, flow.nodes.length);
  assert.equal(arrows.length, flow.links.length);
  assert.equal(frames.length, flow.groups.length);
  for (const [i, shape] of shapes.entries()) {
    assert.ok(labels.some(text => text.containerId === shape.id));
    for (const other of shapes.slice(i + 1)) assert.ok(!overlaps(shape, other));
    for (const frame of frames) {
      let inside = false;
      for (let id = shape.frameId; id; id = byId(id).frameId) if (id === frame.id) inside = true;
      assert.ok(inside ? contains(frame, shape) : !overlaps(frame, shape), frame.name);
    }
  }
  const captions = [];
  for (const text of labels) {
    const on = byId(text.containerId);
    assert.ok(on && saysItsWords(text));
    assert.equal(text.frameId, on.frameId);
    const room = labelRoom(on, text);
    assert.ok(text.width <= room.width + 0.01 && text.height <= room.height + 0.01, text.originalText);
    if (on.type === 'arrow') {
      for (const other of [...shapes, ...captions]) assert.ok(!overlaps(text, other), text.originalText);
      captions.push(text);
    } else assert.ok(contains(on, text));
  }
  for (const arrow of arrows) {
    const run = globalPoints(arrow);
    const ends = [byId(arrow.startBinding.elementId), byId(arrow.endBinding.elementId)];
    for (const [i, on] of ends.entries()) {
      assert.ok(on.boundElements.some(e => e.id === arrow.id));
      const tip = i ? run.at(-1) : run[0];
      assert.ok(nearestOnRun(tip, outlineOf(on, bindingGap(on)), true).distance < 0.01);
    }
    for (const shape of shapes) {
      if (ends.includes(shape)) continue;
      for (let i = 1; i < run.length; i++) assert.equal(crossings(cornersOf(shape), run[i - 1], run[i]).length, 0);
    }
  }
  return { elements, named, arrows, shapes, frames };
}

test('a fenced login flow keeps decisions, captions and connections when a shape moves', () => {
  const source = [
    '```text', '---', 'title: Login', '---', '%% Entry', 'flowchart TD',
    'A([Sign in]) --> B{Credentials<br>valid?}', 'B -->|Yes| C[Welcome] %% session',
    'B -- No --> D[Try again]; D -.-> A', '```',
  ].join('\r\n');
  const { elements, named } = drawing(source);
  const login = named('Sign in');
  const decision = named('Credentials\nvalid?');
  const yes = named('Yes');
  assert.ok(login.roundness);
  assert.equal(decision.type, 'diamond');
  assert.ok(login.y < decision.y);
  assert.equal(yes.startBinding.elementId, decision.id);
  assert.equal(yes.endBinding.elementId, named('Welcome').id);
  const moved = movedElements(elements, [decision.id], 60, -30);
  const after = moved.find(e => e.id === yes.id);
  assert.notDeepEqual(globalPoints(after)[0], globalPoints(yes)[0]);
  assert.equal(after.startBinding.elementId, decision.id);
});

test('nested pipeline stages keep their own jobs and can be linked before their declaration', () => {
  const { named, frames, arrows } = drawing(`flowchart LR
    push((Push)) --> build
    subgraph build [Build & test]
      fetch[Check out] --> compile[Compile]
      subgraph checks [Checks]
        unit[Unit] & lint[Lint] --> report[(Report)]
      end
      compile --> unit & lint
    end
    subgraph ship ["Deploy [prod]"]
      sign[Sign] ==> publish([Publish])
    end
    build -->|passed| ship
    fetch -. logs .-> publish
    report --> sign`);
  const [build, checks, ship] = frames;
  assert.deepEqual(frames.map(f => f.name), ['Build & test', 'Checks', 'Deploy [prod]']);
  assert.equal(checks.frameId, build.id);
  assert.ok(contains(build, checks));
  assert.equal(named('Unit').frameId, checks.id);
  assert.equal(named('Sign').frameId, ship.id);
  assert.ok(named('Push').x < build.x && build.x + build.width < ship.x);
  assert.ok(arrows.some(a => a.endBinding.elementId === build.id));
  assert.equal(named('passed').startBinding.elementId, build.id);
  assert.equal(named('passed').endBinding.elementId, ship.id);
});

test('return paths, shortcuts, parallel links and a retry loop have distinct routes', () => {
  for (const dir of ['TB', 'BT', 'LR', 'RL']) {
    const { named } = drawing(`graph ${dir}
      a[Queue] --> b{Ready?} --> c([Start]) --> d((Done))
      d -->|reset| a
      a -. bypass .-> d
      b -->|retry later| b
      c -->|cached| d
      d -->|repeat| c`, { elbowed: true });
    const run = words => globalPoints(named(words));
    assert.ok(run('reset').length > 2 && run('bypass').length > 2);
    assert.notDeepEqual(run('cached'), run('repeat').reverse());
    assert.notDeepEqual(run('retry later')[0], run('retry later').at(-1));
    const axis = dir === 'LR' || dir === 'RL' ? 0 : 1;
    const delta = centerOf(named('Done'))[axis] - centerOf(named('Queue'))[axis];
    assert.ok(dir === 'RL' || dir === 'BT' ? delta < 0 : delta > 0);
  }
});

test('each step of a chain connects all its inputs and outputs', () => {
  const { named, arrows } = drawing('graph; Web & App --> API & Cache --> Store');
  const on = name => named(name).id;
  const destinations = name => arrows.filter(a => a.startBinding.elementId === on(name)).map(a => a.endBinding.elementId);
  for (const name of ['Web', 'App']) assert.deepEqual(destinations(name), [on('API'), on('Cache')]);
  for (const name of ['API', 'Cache']) assert.deepEqual(destinations(name), [on('Store')]);
  const x = name => centerOf(named(name))[0];
  assert.equal(x('Store'), (x('API') + x('Cache')) / 2);
});

test('a short box beside a tall one can still be reached from the other side', () => {
  const notes = ['Read the full release notes', ...Array.from({ length: 18 }, (_, i) => 'Change ' + i)].join('<br>');
  const { named } = drawing(`flowchart TD; a --> b & c[${notes}] & d`);
  assert.ok(named('b').x < named(notes.replaceAll('<br>', '\n')).x);
});

test('parallel captions stay separate beside another branch', () => {
  const { named } = drawing(`graph TD
    A -->|first attempt| B
    A -->|next attempt| B
    C -->|last attempt| D`);
  assert.notDeepEqual(globalPoints(named('first attempt')), globalPoints(named('next attempt')));
});

test('a link from a frame to its own decision stops outside the words', () => {
  const { frames, named } = drawing(`graph TD
    subgraph gate [Review]
      check{Have all the required<br>reviews been completed<br>and approved?}
    end
    gate -->|review| check`);
  assert.equal(named('review').startBinding.elementId, frames[0].id);
});

test('quoted brackets, punctuation, entities and Chinese words survive wrapping', () => {
  const long = '请确认您已阅读并同意服务条款与隐私政策，然后再继续操作';
  const { named } = drawing(`graph TD
    开始["查找 [id]; (默认) %% #quot;用户#quot;"] -->|"a | b"| 条款{${long}}
    条款 -- 同意 --> 结束((完成<br />#128512;))
    结束 --> msg[1 #60; 2 &amp; 3 #62; 2]`, { fontFamily: 'sans', fontSize: 28 });
  assert.equal(named('查找 [id]; (默认) %% "用户"').type, 'rectangle');
  assert.equal(named('a | b').type, 'arrow');
  assert.equal(named(long).type, 'diamond');
  assert.equal(named('完成\n😀').type, 'ellipse');
  assert.ok(named('1 < 2 & 3 > 2'));
});

test('the different node outlines keep their words and corners', () => {
  const { named } = drawing(String.raw`graph LR
    a[box] --> b(round) --> c([pill]) --> d[[routine]] --> e[(db)]
    e --> f((circle)) --> g(((double))) --> h>flag] --> i{choose} --> j{{hex}}
    j --> k[/input/] --> l[\output\] --> m[/more\] --> n[\less/]`);
  for (const text of ['box', 'routine', 'db', 'flag', 'hex', 'input', 'output', 'more', 'less']) {
    assert.equal(named(text).type, 'rectangle');
    assert.equal(named(text).roundness, null);
  }
  for (const text of ['round', 'pill']) assert.ok(named(text).roundness);
  for (const text of ['circle', 'double']) assert.equal(named(text).type, 'ellipse');
  assert.equal(named('choose').type, 'diamond');
});

test('longer links, dots, weights, headless and marked ends', () => {
  const { arrows, named } = drawing(`graph TD
    A ----> B ----- C -...-> D -.- E ====> F ==== G --o H --x I <----> J
    J == finish ===> K`, { strokeWidth: 1, startArrowhead: 'diamond' });
  const [plain, line, dashed, dotted, bold, heavy, circle, cross, both] = arrows;
  assert.equal(plain.startArrowhead, null);
  for (const a of [line, dotted, heavy]) assert.equal(a.endArrowhead, null);
  for (const a of [dashed, dotted]) assert.equal(a.strokeStyle, 'dashed');
  for (const a of [bold, heavy, named('finish')]) assert.ok(a.strokeWidth > plain.strokeWidth);
  assert.equal(circle.endArrowhead, 'circle');
  assert.equal(cross.endArrowhead, 'bar');
  assert.ok(both.startArrowhead && both.endArrowhead);
});

test('late declarations style the existing node, with explicit colors winning', () => {
  const { named, elements, shapes } = drawing(`graph TD; A:::ok --> B --> C
    A[Accepted]; class B,C ok
    classDef ok fill:#222,stroke:#123456,color:#abc,stroke-width:4px;
    style C fill:#ffcc33,stroke:red,color:#123; linkStyle 0 stroke:#fff;
    click A "https://example.invalid" "Help"`);
  assert.equal(shapes.length, 3);
  for (const word of ['Accepted', 'B', 'C']) assert.equal(named(word).strokeColor, '#123456');
  assert.equal(named('Accepted').backgroundColor, '#222');
  assert.equal(named('C').backgroundColor, '#ffcc33');
  assert.equal(elements.find(e => e.originalText === 'Accepted').strokeColor, '#abc');
  assert.equal(elements.find(e => e.originalText === 'C').strokeColor, '#123');
});

test('other words, partial charts and unsupported statements leave the paste alone', () => {
  for (const text of [
    '', null, {}, 'hello', 'graph paper', 'flowchart TD', 'graph ZZ; A --> B', 'sequenceDiagram\nA->>B: hello',
    'pie\ntitle Sales', 'graph TD\nA --> B\nthis is prose', 'graph TD; A --> B; ???', 'graph; A --> B; C -->',
    'graph; A - B', 'graph; A & --> B', 'graph; A -->|bad B', 'graph; A[cut', 'graph; A([cut]', 'graph; A["cut]',
    'graph; A["x" tail]', 'graph; A --> B; end', 'graph; subgraph s [Title]; A --> B', 'graph; A --> B; classDef',
    'graph; A --> B; C@{ shape: rect }', 'graph; A --> B; A:::', 'graph; A[bad\0label]', 'graph; A[#99999999;]',
    'graph; A; style A fill:', '```\ngraph TD\nA --> B', '---\ntitle: Missing end\ngraph; A', 'graph; A --> B\n```',
    'graph; A[' + '('.repeat(20000), 'graph; A -- ' + '-'.repeat(100000), 'graph; ' + 'A-->'.repeat(200000),
  ]) assert.equal(flowIn(text), null, String(text).slice(0, 60));
});

test('a full chain takes bounded measuring work, and expansion stops at the chart limits', () => {
  const ids = Array.from({ length: 300 }, (_, i) => 'job' + i);
  const chain = 'graph TD; ' + ids.join(' --> ');
  let calls = 0;
  const elements = flowOf(flowIn(chain), [0, 0], DEFAULT_STYLE, (...args) => {
    assert.ok(++calls < 10000);
    return roughMeter(...args);
  });
  assert.equal(elements.filter(e => e.type === 'arrow').length, ids.length - 1);
  assert.deepEqual(parseDrawing({ elements }).drawing.elements, elements);
  assert.equal(flowIn(chain + ' --> last'), null);
  const batch = 'graph; ' + ids.slice(0, 20).join(' & ') + ' --> ' + ids.slice(20, 50).join(' & ');
  assert.equal(flowIn(batch).links.length, 600);
  assert.equal(flowIn(batch + '; one --> two'), null);
  assert.equal(flowIn('graph; ' + ids.join('&') + '-->' + ids.join('&')), null);
});

test('the return arrow on a long horizontal pipeline survives reopening', () => {
  const jobs = Array.from({ length: 300 }, (_, i) => `j${i}[Run tests for job number ${i}]`);
  const chart = flowIn('graph LR; ' + jobs.join(' --> ') + ' --> j0');
  const elements = flowOf(chart, [0, 0], DEFAULT_STYLE, roughMeter);
  const { drawing, problems } = parseDrawing({ elements });
  assert.deepEqual(problems, []);
  assert.deepEqual(drawing.elements, elements);
  assert.equal(drawing.elements.filter(e => e.type === 'arrow').length, jobs.length);
});
