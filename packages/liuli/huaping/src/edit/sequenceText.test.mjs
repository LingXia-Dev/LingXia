import { test } from 'node:test';
import assert from 'node:assert/strict';
import { globalPoints, pointAt } from '../geometry/binding.ts';
import { boundsOf, contains, cornersOf, grown, holds, overlaps } from '../geometry/box.ts';
import { crossings, isTransparent } from '../geometry/outline.ts';
import { roughMeter, saysItsWords } from '../geometry/text.ts';
import { parseDrawing } from '../schema/parse.ts';
import { DEFAULT_STYLE } from './create.ts';
import { movedElements, pickedWith } from './edit.ts';
import { flowIn } from './flowText.ts';
import { sequenceIn, sequenceOf } from './sequenceText.ts';

const read = (...lines) => sequenceIn(['sequenceDiagram', ...lines].join('\n'));
const messages = sequence => sequence.steps.filter(({ kind }) => kind === 'message');
const kinds = sequence => sequence.steps.map(({ kind }) => kind);

/** Draws it and checks what holds for every drawing: words in full view, nothing over anything, arrows on what they belong to. */
function drawing(source, style = {}, meter = roughMeter) {
  const sequence = sequenceIn(source);
  assert.ok(sequence, source);
  const elements = sequenceOf(sequence, [315.25, -80.5], { ...DEFAULT_STYLE, ...style }, meter);
  const { problems, drawing } = parseDrawing({ elements });
  assert.deepEqual(problems, []);
  assert.deepEqual(drawing.elements, elements);
  const byId = id => elements.find(e => e.id === id);
  const texts = elements.filter(e => e.type === 'text');
  const arrows = elements.filter(e => e.type === 'arrow');
  const lifelines = elements.filter(e => e.type === 'line' && e.height > e.width);
  assert.equal(arrows.length, messages(sequence).length);
  assert.equal(lifelines.length, sequence.people.length);
  for (const [i, text] of texts.entries()) {
    const own = byId(text.containerId);
    assert.ok(saysItsWords(text), text.originalText);
    if (own && own.type !== 'arrow') assert.ok(contains(grown(own, 0.01), text), text.originalText);
    for (const other of texts.slice(i + 1)) assert.ok(!overlaps(text, other), `${text.originalText} / ${other.originalText}`);
    for (const other of elements.slice(elements.indexOf(text) + 1)) {
      if (['line', 'arrow', 'text'].includes(other.type) || isTransparent(other.backgroundColor)) continue;
      assert.ok(!overlaps(text, other), `${text.originalText} is under something`);
    }
    for (const line of [...arrows, ...lifelines]) {
      const isCovered = own && own.type !== 'arrow' && !isTransparent(own.backgroundColor) && elements.indexOf(line) < elements.indexOf(own);
      if (line === own || isCovered) continue;
      const run = globalPoints(line);
      for (let j = 1; j < run.length; j++) assert.equal(crossings(cornersOf(text), run[j - 1], run[j]).length, 0, `a line through ${text.originalText}`);
    }
  }
  for (const arrow of arrows) {
    const run = globalPoints(arrow);
    for (const [binding, tip] of [[arrow.startBinding, run[0]], [arrow.endBinding, run.at(-1)]]) {
      const on = byId(binding.elementId);
      assert.ok(on.boundElements.some(({ id }) => id === arrow.id));
      const [x, y] = pointAt(on, binding.fixedPoint);
      assert.ok(Math.hypot(x - tip[0], y - tip[1]) < 0.01);
      assert.ok(holds(grown(boundsOf(on), 1), tip));
    }
    const words = texts.find(({ containerId }) => containerId === arrow.id);
    // The words leave some of the arrow to be seen at both ends.
    if (words && run.length === 2) assert.ok(words.x > Math.min(run[0][0], run[1][0]) + 15 && words.x + words.width < Math.max(run[0][0], run[1][0]) - 15, words.originalText);
  }
  const named = words => byId(texts.find(e => e.originalText === words)?.containerId);
  return { sequence, elements, texts, arrows, lifelines, named, byId };
}

const LOGIN = `sequenceDiagram
    participant U as User
    participant B as Browser
    participant S as Auth Server
    participant D as Database
    U->>B: Enter email and password
    B->>+S: POST /api/login {email, password}
    S->>+D: SELECT * FROM users WHERE email = ?
    D-->>-S: User row (id, password_hash, locked_until)
    S->>S: Compare the password with its hash
    alt Credentials are valid
        S->>D: INSERT INTO sessions
        S-->>B: 200 OK + Set-Cookie: session=...
        B-->>U: Redirect to the dashboard
    else Wrong password
        S-->>B: 401 Unauthorized
        B-->>U: "Email or password is incorrect"
    else Too many attempts
        S-->>-B: 429 Too Many Requests (retry after 15 minutes)
    end
    Note over U,B: The cookie is HttpOnly, Secure and SameSite=Lax`;

const PAYMENT = `sequenceDiagram
    autonumber
    actor 用户
    participant App as 手机客户端
    participant 网关 as API 网关
    participant 订单 as 订单服务
    participant MQ as 消息队列
    participant 库存 as 库存服务
    用户->>App: 提交订单
    App->>+网关: POST /orders（携带用户令牌和幂等键）
    网关->>+订单: 创建订单
    订单->>订单: 校验参数并计算优惠金额，生成订单号
    订单-)MQ: 发送“订单已创建”消息
    订单-->>-网关: 订单号
    网关-->>-App: 201 Created
    par 扣减库存
        MQ-)库存: 消费消息
        loop 失败时重试，最多三次，每次间隔时间加倍
            库存->>库存: 扣减库存
        end
    and 通知用户
        MQ--)App: 推送“订单已创建”，请用户在三十分钟之内完成支付
        App-->>用户: 显示通知
    end
    Note right of 库存: 库存不足时发送补偿消息，<br/>由订单服务取消订单
    Note left of 用户: 可以随时查看
    opt 用户取消
        用户-xApp: 取消订单
    end`;

const NESTED = `sequenceDiagram
    box Aqua Front
    participant A
    participant B
    end
    box Back
    participant C
    actor D
    end
    rect rgb(200, 220, 255)
    A->>+B: a
    B->>+B: b
    B->>+C: c
    critical Hold the lock
      C->>D: d
      break when it is taken
        D-->>A: A long answer that goes all the way back past everybody else in the diagram
      end
    option Timeout
      loop
        loop Every second until it answers
          D->>D: Look
        end
      end
    end
    C-->>-B: e
    B-->>-B: f
    B-->>-A: g
    end`;

test('logins, payments and nested blocks are laid out with nothing in the way of anything, in each size and lettering', () => {
  for (const source of [LOGIN, PAYMENT, NESTED])
    for (const style of [{}, { fontSize: 16, fontFamily: 'sans' }, { fontSize: 36, fontFamily: 'code', strokeWidth: 4, backgroundColor: '#a5d8ff' }, { elbowed: true, rounded: true, strokeStyle: 'dotted', fillStyle: 'hachure', startArrowhead: 'diamond' }])
      drawing(source, style);
});

test('participants keep the order they come in, with the names they are given', () => {
  const { people } = read('participant W as Web<br/>app', 'actor 用户', 'W->>API Gateway: hi', 'API Gateway->>front-end: hi', 'create participant N as New one', 'W->>N: go', 'destroy N', 'participant front-end as Page', 'participant Q@{ "type": "queue", "alias": "Jobs" }', 'participant P@{ "type": "actor" } as Person');
  assert.deepEqual(people.map(({ id, text, isActor }) => [id, text, isActor]), [
    ['W', 'Web\napp', false], ['用户', '用户', true], ['API Gateway', 'API Gateway', false], ['front-end', 'Page', false], ['N', 'New one', false], ['Q', 'Jobs', false], ['P', 'Person', true],
  ]);
});

test('each arrow has its line and its heads', () => {
  const heads = { '->': [false, null, null], '-->': [true, null, null], '->>': [false, null, 'triangle'], '-->>': [true, null, 'triangle'], '-x': [false, null, 'bar'], '--x': [true, null, 'bar'], '-)': [false, null, 'arrow'], '--)': [true, null, 'arrow'], '<<->>': [false, 'triangle', 'triangle'], '<<-->>': [true, 'triangle', 'triangle'] };
  for (const [arrow, [isDashed, start, end]] of Object.entries(heads)) {
    for (const line of [`A${arrow}B: ok`, `A ${arrow} B : ok`]) assert.deepEqual(messages(read(line)), [{ kind: 'message', from: 'A', to: 'B', text: 'ok', isDashed, start, end }], line);
    const { arrows: [line] } = drawing(`sequenceDiagram\nA${arrow}B: ok`);
    assert.deepEqual([line.strokeStyle, line.startArrowhead, line.endArrowhead], [isDashed ? 'dashed' : 'solid', start, end]);
  }
  assert.deepEqual(messages(read('A->>B', 'load-xml->>B: x: y')).map(({ from, text }) => [from, text]), [['A', ''], ['load-xml', 'x: y']]);
});

test('activations run from the message that starts them to the one that ends them, one beside another when nested', () => {
  const { elements, named, byId } = drawing('sequenceDiagram\nA->>+B: ask\nB->>B: think\nactivate B\nB-->>A: part\ndeactivate B\nB-->>-A: whole\nA->>C: go\nactivate C\nC->>A: open to the end');
  const bars = elements.filter(e => e.type === 'rectangle' && e.width === 12);
  assert.equal(bars.length, 3);
  const [outer, inner, last] = bars;
  const y = words => globalPoints(named(words)).at(-1)[1];
  assert.ok(Math.abs(outer.y - y('ask')) < 0.1 && Math.abs(outer.y + outer.height - y('whole')) < 0.1);
  assert.ok(Math.abs(inner.y - y('think')) < 0.1 && Math.abs(inner.y + inner.height - y('part')) < 0.1);
  assert.ok(inner.x > outer.x && inner.x < outer.x + outer.width);
  assert.equal(byId(named('part').startBinding.elementId), inner);
  assert.equal(byId(named('ask').endBinding.elementId), outer);
  assert.ok(last.y + last.height > y('open to the end'));
  assert.deepEqual(kinds(read('A->>B: x', 'deactivate B', 'B-->>-A: y')), ['message', 'deactivate', 'message', 'deactivate']);
});

test('notes stand beside a lifeline or over several', () => {
  const { named, lifelines: [a, b, c] } = drawing('sequenceDiagram\nparticipant A\nparticipant B\nparticipant C\nNote left of B: left\nnote RIGHT OF B: right\nNote over B: on it\nNote over C,A: over all\nNote over A, B : two; and more');
  const across = words => [named(words).x, named(words).x + named(words).width];
  assert.ok(across('left')[1] < b.x && across('left')[0] > a.x);
  assert.ok(across('right')[0] > b.x && across('right')[1] < c.x);
  assert.ok(across('on it')[0] < b.x && across('on it')[1] > b.x);
  assert.ok(across('over all')[0] < a.x && across('over all')[1] > c.x);
  assert.ok(across('two; and more')[1] < c.x);
  assert.equal(named('left').backgroundColor, '#ffdf6b');
});

test('a fragment holds what is in it, says its kind and condition, and has a dashed line at each part', () => {
  for (const [kind, part] of [['alt', 'else'], ['par', 'and'], ['critical', 'option']]) {
    const { elements, named } = drawing(`sequenceDiagram\nA->>B: before\n${kind} first\nA->>B: in\n${part} second\nB->>C: also\n${part}\nC->>C: last\nend\nA->>B: after`);
    const tab = named(`${kind} [first]`);
    const [group] = tab.groupIds;
    const area = elements.find(e => e.type === 'rectangle' && isTransparent(e.backgroundColor) && e.groupIds[0] === group);
    const inside = words => contains(area, boundsOf(named(words)));
    assert.deepEqual(['in', 'also', 'last', 'before', 'after'].map(inside), [true, true, true, false, false]);
    const lines = elements.filter(e => e.type === 'line' && e.groupIds[0] === group);
    assert.deepEqual(lines.map(e => [e.strokeStyle, e.y > area.y, e.y < area.y + area.height]), [['dashed', true, true], ['dashed', true, true]]);
    assert.deepEqual([named('[second]').y, named(part).y], lines.map(({ y }) => y));
  }
  for (const kind of ['loop', 'opt', 'break']) assert.ok(drawing(`sequenceDiagram\n${kind} why\nA->>B: x\nend`).named(`${kind} [why]`));
  assert.ok(drawing('sequenceDiagram\nA->>B: x\nloop\nend').named('loop'));
});

test('colored grounds and boxes lie under everything, pale enough to read on', () => {
  const { elements, named, sequence } = drawing('sequenceDiagram\nbox Aqua Team one\nparticipant A\nend\nparticipant M\nbox rgb(33,66,99)\nparticipant B\nend\nbox Others\nparticipant C\nend\nbox transparent Plain\nparticipant D\nend\nrect rgba(0, 0, 255, .1)\nrect rgb(20, 20, 60)\nA->>B: x\nend\nend');
  assert.deepEqual(sequence.boxes.map(({ text, fill }) => [text, fill]), [['Team one', '#00ffff'], ['', '#214263'], ['Others', '#f1f3f5'], ['Plain', 'transparent']]);
  const box = named('Team one');
  assert.ok(contains(box, named('A')) && !overlaps(box, named('M')));
  const fills = elements.filter(e => e.type === 'rectangle' && e.strokeColor === 'transparent' && !isTransparent(e.backgroundColor)).map(e => e.backgroundColor);
  assert.deepEqual(fills, ['#00ffff', '#21426333', '#f1f3f5', '#0000ff1a', '#14143c33']);
  assert.deepEqual(read('A->>C: x', 'box Team', 'participant A', 'participant B', 'end').people.map(({ id }) => id), ['A', 'B', 'C']);
});

test('numbers, a title, comments, semicolons and character references', () => {
  const sequence = read('%% first', 'title: Two <br/> lines', 'A->>B: one %% aside', 'autonumber', 'A->>B: 50%% off; B-->>A: two', 'A->>B: save; then go; end of it', 'autonumber 10 5', 'A->>B', 'A->>B: #35;1 &lt;b&gt; #59; "a', 'autonumber off', 'A->>B: wrap: last;', 'accDescr {', 'A->>B: hidden', '}', 'accTitle: hidden', 'link A: Page @ https://example.invalid', 'Details->>B: open');
  assert.equal(sequence.title, 'Two \n lines');
  assert.deepEqual(messages(sequence).map(({ text }) => text), ['one %% aside', '1. 50%% off', '2. two', '3. save; then go; end of it', '10', '15. #1 <b> ; "a', 'last', 'open']);
  const { texts, elements } = drawing('sequenceDiagram\ntitle A name much longer than the drawing itself, which has to go on several lines above it, however long it is, and does so\nA->>B: x');
  const title = texts.find(({ containerId }) => !containerId);
  assert.ok(title.text.includes('\n') && elements.every(e => e === title || boundsOf(e).y > title.y + title.height));
});

test('a fence, front matter and a directive before it are as with a flowchart, and other diagrams stay words', () => {
  const body = 'sequenceDiagram\r\nA->>B: hi\r\n';
  for (const text of [`\`\`\`text\n${body}\`\`\``, `---\ntitle: x\n---\n${body}`, `%%{init: {"theme": "dark"}}%%\n\n${body}`, `  ${body}`, body.replace('\r\n', ';\r\n')]) {
    assert.equal(sequenceIn(text)?.steps.length, 1, text);
    assert.equal(flowIn(text), null);
  }
  for (const text of ['graph TD\nA --> B', 'classDiagram\nA <|-- B', 'stateDiagram-v2\n[*] --> A', 'erDiagram\nA ||--o{ B : has', 'gantt\ntitle A', 'pie\n"a" : 1', 'sequenceDiagrams\nA->>B: x']) assert.equal(sequenceIn(text), null, text);
});

test('a keyword can be a name, and with something in it that would be lost the words stay words', () => {
  assert.deepEqual(messages(read('participant Loop', 'Loop->>End: a', 'Note Service->>Loop: b', 'Option A->>Loop: c')).map(({ from, to }) => [from, to]), [['Loop', 'End'], ['Note Service', 'Loop'], ['Option A', 'Loop']]);
  for (const other of ['only when finance says so', 'A->>B->>C: y', 'A-|\\B: half', 'A->>()B: circle', 'A()->>B: circle', 'activate nobody']) assert.equal(read('A->>B: x', other, 'B->>A: y', 'A->>B: z'), null, other);
  assert.equal(read('A->>B: x', 'this is', 'just prose'), null);
});

test('broken words stay words', () => {
  for (const lines of [
    [], [''], ['prose'], ['A->>B: x', 'loop'], ['alt a', 'A->>B: x'], ['A->>B: x', 'end'], ['A->>B: x', 'else no'], ['loop a', 'A->>B: x', 'else b', 'end'], ['par a', 'A->>B: x', 'option b', 'end'],
    ['loop a', 'box b', 'participant A', 'end', 'end'], ['A->>B: #99999999;'], [`A->>B: ${'x'.repeat(3000)}`], ['A->>B: \0'], ['rect rgb(1,2,3)', 'A->>B: x'],
  ]) assert.equal(read(...lines), null, String(lines).slice(0, 60));
  for (const text of [null, undefined, {}, 7, '', 'sequenceDiagram', '```\nsequenceDiagram\nA->>B: x', '---\nsequenceDiagram\nA->>B: x']) assert.equal(sequenceIn(text), null);
});

test('hostile words end at the limits', () => {
  const many = (count, line) => Array.from({ length: count }, (_, i) => line(i));
  assert.equal(read(...many(5000, i => `A->>B: ${i}`)), null);
  assert.equal(read(...many(101, i => `participant p${i}`)), null);
  assert.equal(read(...many(21, () => 'loop x'), 'A->>B: x', ...many(21, () => 'end')), null);
  for (const part of ['%% \u2028', ' ', '-', '->', 'A->>', ';', '@{', 'alias ', '#a', '<br', 'Note over ', '"', '\t%%', 'as as ']) {
    for (const before of ['', 'A->>B: ', 'participant ', 'Note over A', 'rect rgb(', 'autonumber ', 'accDescr']) {
      const text = `sequenceDiagram\n${before}${part.repeat(Math.floor(200000 / part.length))}`;
      const sequence = sequenceIn(text);
      if (sequence) assert.ok(Array.isArray(sequenceOf(sequence, [0, 0], DEFAULT_STYLE, roughMeter)));
    }
  }
});

test('the largest one takes bounded measuring, and its lifelines are short enough to be kept', () => {
  const people = Array.from({ length: 100 }, (_, i) => `p${i}`);
  const lines = Array.from({ length: 590 }, (_, i) => `p${(i * 37) % 100}->>+p${(i * 61 + 3) % 100}: Send the request number ${i} with all that it needs to be answered in time`);
  let calls = 0;
  const count = (...args) => {
    assert.ok(++calls < 300000);
    return roughMeter(...args);
  };
  const sequence = read(...people.map(id => `participant ${id}`), ...lines);
  for (const fontSize of [20, 200]) {
    calls = 0;
    const elements = sequenceOf(sequence, [0, 0], { ...DEFAULT_STYLE, fontSize }, count);
    const { drawing, problems } = parseDrawing({ elements });
    assert.deepEqual(problems, []);
    assert.equal(drawing.elements.length, elements.length);
    assert.equal(elements.filter(e => e.type === 'arrow').length, 590);
  }
});

test('nesting to the limit is drawn whole', () => {
  drawing(['sequenceDiagram', ...Array.from({ length: 20 }, (_, i) => `loop level ${i}`), 'A->>B: deep', ...Array.from({ length: 20 }, () => 'end')].join('\n'));
});

test('a participant takes its lifeline, bars, notes and message ends along, and a message is picked by itself', () => {
  const { elements, named, lifelines, byId } = drawing('sequenceDiagram\nA->>+B: ask\nB->>B: think\nNote right of B: busy\nB-->>-A: done\nNote over A,B: both\nA->>C: go');
  const picked = pickedWith(elements, named('B').id);
  assert.ok([named('busy').id, lifelines[1].id].every(id => picked.includes(id)) && !picked.includes(named('both').id));
  assert.deepEqual(pickedWith(elements, named('ask').id), [named('ask').id]);
  const moved = movedElements(elements, picked, 90, 0);
  const after = element => moved.find(({ id }) => id === element.id);
  const run = element => globalPoints(element).map(point => point.map(Math.round));
  const by = (words, from, to) => run(named(words)).map(([x, y], i, all) => [x + (i === 0 ? from : i === all.length - 1 ? to : 90), y]);
  assert.deepEqual(run(after(named('ask'))), by('ask', 0, 90));
  assert.deepEqual(run(after(named('think'))), by('think', 90, 90));
  assert.deepEqual(run(after(named('go'))), run(named('go')));
  const words = elements.find(({ originalText }) => originalText === 'think');
  assert.ok(Math.abs(after(words).x - words.x - 90) < 0.01);
  assert.ok(byId(named('go').endBinding.elementId).groupIds.length);
});
