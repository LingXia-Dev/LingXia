// Plants one violation per naming rule in a copy of the View contract and checks each is caught,
// and that the real contract has none.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const script = join(root, 'contracts/view/check-style.mjs');
const realApi = join(root, 'packages/lingxia-view/api.json');
const realDeclarations = join(root, 'packages/lingxia-view/src/generated/authoring.d.ts');

const check = (api, extraDeclarations = '') => {
  const dir = mkdtempSync(join(tmpdir(), 'check-style-'));
  try {
    writeFileSync(join(dir, 'api.json'), JSON.stringify(api));
    writeFileSync(join(dir, 'authoring.d.ts'), readFileSync(realDeclarations, 'utf8') + extraDeclarations);
    return JSON.parse(execFileSync(process.execPath, [script, '--api', join(dir, 'api.json'), '--declarations', join(dir, 'authoring.d.ts')], { encoding: 'utf8' }));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
};
const prop = (name, type, doc = 'A planted prop.') => ({ name, kind: 'prop', summary: doc, variants: [{ type, required: false, doc, elements: ['view'] }] });
const field = (name, type, description = '') => ({ name, type, required: false, summary: description, description });

test('every planted naming violation is caught', () => {
  const api = JSON.parse(readFileSync(realApi, 'utf8'));
  api.props.push(
    prop('onPicked', '(event: PickedEvent) => void'),
    prop('testId', 'string'),
    prop('side', '"left" | "end"'),
    prop('size', 'PlantedSize'),
    prop('loadStatus', '"loading" | "done"'),
    prop('kind', '"primary" | "plain"'),
    prop('showIcon', 'boolean'),
    prop('saveAction', 'string'),
    prop('closeLabel', 'number'),
    prop('rowsMaximum', 'number'),
    prop('imageURL', 'string'),
    prop('btnTone', '"neutral"'),
    prop('onShown', '(event: ShownEvent) => void'),
    prop('leftContent', 'Child'),
    prop('footerContent', 'number'),
    prop('autoPlay', 'Bind<boolean>'),
    prop('showAll', 'Bind<boolean>'),
    prop('hasWings', 'boolean'),
    prop('mode', 'PlantedMixed'),
    prop('align', 'PlantedBritish'),
  );
  api.types.push(
    { name: 'PlantedEvent', summary: 'A planted event.', description: 'The colour of it.', fields: [
      field('from', 'number'), field('holdTime', 'number'), field('onDone', '(a: number, b: number) => number'),
      field('onFinished', '(event: PlantedEvent) => void'), field('mode', '"fastMode" | "slow"'), field('totalItems', 'number'),
    ] },
    { name: 'PlantedThing', summary: 'A planted type.', description: '', fields: [
      field('type', '"fooBar" | "left"'), field('onClose', 'PlantedHandler'), field('onEnding', 'PlantedHandler'),
    ] },
  );
  api.members.push({ path: 'pick', kind: 'function', summary: 'Picks.', description: '', signatures: [{ parameters: [{ name: 'how', type: '"bestFit"', required: true }], returns: 'void' }] });
  api.members.push({ path: 'digitKeys', kind: 'property', summary: 'The digits.', description: '', type: 'readonly string[]' });
  const parameter = (name, type) => ({ name, type, required: true });
  api.members.push({ path: 'plant', kind: 'function', summary: 'Plants.', description: '', signatures: [{ parameters: [
    parameter('delay', 'number'), parameter('side', '"left" | "right"'), parameter('size', '"huge"'), parameter('status', '"loading"'),
    parameter('showAll', 'boolean'), parameter('options', '{ holdTime?: number; tone?: "loud" }'), parameter('kind', 'string'),
  ], returns: '"fooBar"' }] });
  const extra = '\nexport type PlantedSize = "huge" | "sm";\nexport type PlantedMixed = "fooBar" | number;\nexport type PlantedBritish = "centre" | "end";\nexport type PlantedHandler = (a: number, b: number) => number;\n';
  const found = new Set(check(api, extra).map(finding => finding.split(' ')[0] + ' ' + finding.split(' ').slice(1).join(' ').split(':')[0]));
  const expected = [
    'event-tense prop onPicked', 'test-id prop testId', 'direction prop side', 'vocabulary prop size', 'status-values prop loadStatus',
    'kind-name prop kind', 'boolean-name prop showIcon', 'handler-shape prop saveAction', 'label-string prop closeLabel',
    'bounds prop rowsMaximum', 'id-casing prop imageURL', 'abbreviation prop btnTone', 'index-name PlantedEvent.from',
    'ms-suffix PlantedEvent.holdTime', 'handler-shape PlantedEvent.onDone', 'event-tense PlantedEvent.onFinished',
    'literal-case PlantedEvent.mode', 'count PlantedEvent.totalItems', 'american PlantedEvent', 'literal-case pick(how)',
    'event-tense prop onShown', 'direction prop leftContent', 'content-slot prop footerContent', 'boolean-name prop showAll',
    'boolean-name prop hasWings', 'literal-case prop mode', 'american prop align', 'literal-case PlantedThing.type',
    'direction PlantedThing.type', 'handler-shape PlantedThing.onClose', 'event-tense PlantedThing.onEnding',
    'ms-suffix plant(delay)', 'direction plant(side)', 'vocabulary plant(size)', 'status-values plant(status)',
    'boolean-name plant(showAll)', 'ms-suffix plant(options).holdTime', 'vocabulary plant(options).tone', 'kind-name plant',
    'literal-case plant()', 'constant-case digitKeys',
  ];
  const missed = expected.filter(each => !found.has(each));
  assert.deepEqual(missed, [], `not caught:\n${missed.join('\n')}\nfound:\n${[...found].join('\n')}`);
});

test('the real contract breaks no naming rule', () => {
  const findings = check(JSON.parse(readFileSync(realApi, 'utf8')));
  assert.deepEqual(findings.filter(finding => !/^(?:summary|env-required) /.test(finding)), []);
});
