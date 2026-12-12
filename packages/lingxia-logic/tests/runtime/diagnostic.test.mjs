import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

test("lx used in Logic without the import is a type error naming the import", () => {
  const file = fileURLToPath(new URL("./missing-import.ts", import.meta.url));
  const program = ts.createProgram([file], {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true, noEmit: true, skipLibCheck: true, types: ["@lingxia/logic/globals"],
  });
  const messages = ts.getPreEmitDiagnostics(program, program.getSourceFile(file))
    .map(diagnostic => ts.flattenDiagnosticMessageText(diagnostic.messageText, "\n"));
  assert.equal(messages.length, 1, messages.join("\n"));
  assert.match(messages[0], /import \{ lx \} from '@lingxia\/logic'/);
});

test("a View program does not see lx at all", () => {
  const file = fileURLToPath(new URL("./missing-import.ts", import.meta.url));
  const program = ts.createProgram([file], {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true, noEmit: true, skipLibCheck: true, types: [],
  });
  const messages = ts.getPreEmitDiagnostics(program, program.getSourceFile(file)).map(d => d.code);
  assert.deepEqual(messages, [2304], "Cannot find name 'lx'");
});

test("definePage mistakes report direct LingXia type errors without 'No overload matches this call'", () => {
  const virtualFile = fileURLToPath(new URL("./__define-page-diag__.ts", import.meta.url));
  const cases = [
    ["import { definePage } from '@lingxia/logic'; definePage({ setup: () => ({ save() {} }) });", /not a lifecycle hook/],
    ["import { definePage } from '@lingxia/logic'; definePage({ setup: () => ({}), actions: { ping() {} } });", /give setup or actions, not both/],
    ["import { definePage } from '@lingxia/logic'; definePage({ actions: async () => ({ go() {} }) });", /actions\(page\) is synchronous/],
  ];
  const options = {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true, noEmit: true, skipLibCheck: true, types: [],
  };
  for (const [source, expected] of cases) {
    const baseHost = ts.createCompilerHost(options);
    const origGetSourceFile = baseHost.getSourceFile.bind(baseHost);
    baseHost.getSourceFile = (name, languageVersion, onError, shouldCreate) =>
      name === virtualFile ? ts.createSourceFile(name, source, languageVersion) : origGetSourceFile(name, languageVersion, onError, shouldCreate);
    baseHost.fileExists = (orig => name => name === virtualFile || orig(name))(baseHost.fileExists.bind(baseHost));
    baseHost.readFile = (orig => name => name === virtualFile ? source : orig(name))(baseHost.readFile.bind(baseHost));
    const program = ts.createProgram([virtualFile], options, baseHost);
    const messages = ts.getPreEmitDiagnostics(program, program.getSourceFile(virtualFile))
      .map(d => ts.flattenDiagnosticMessageText(d.messageText, "\n"));
    assert.ok(messages.length >= 1, source);
    for (const msg of messages) assert.doesNotMatch(msg, /No overload matches this call/);
    assert.ok(messages.some(msg => expected.test(msg)), messages.join("\n"));
  }
});

