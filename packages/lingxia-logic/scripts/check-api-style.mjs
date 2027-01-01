// House style over the Logic API catalogue. Each finding names its rule; the baseline lists the
// findings that predate the rule, and an entry that no longer fires must be removed from it.
// `--write` regenerates the baseline; the default checks against it.
// `--only rule,…` checks just those rules.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { catalogue } from "./catalogue.mjs";

const packageDir = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const baselinePath = resolve(packageDir, "typegen/api-style-baseline.json");
const write = process.argv.includes("--write");
const onlyArg = process.argv.find(arg => arg.startsWith("--only="));
const only = onlyArg ? new Set(onlyArg.slice("--only=".length).split(",")) : null;

const rules = {
  "no-get-read": "a read, and a type, is named for what it returns, without a `get` prefix",
  "subscription-shape": "`watch*` and `on<Event>` return their unsubscribe and take `options?: SignalOptions` last",
  "field-name": "a boolean is a bare adjective (`connected`), not `is…`; one name per concept: `path` (not `uri`, `filePath`, `tempFilePath`, `outputPath`), `icon` (not `iconPath`), `size` (not `fileSize`, `sizeBytes`, `currentSize`), `…Ms` / `…At` (not `…Seconds`, `…Time`, a bare `duration`, `timeout`, `delay` or `interval`), `type` for MIME (not `mimeType`, `fileType`), `message` (not `body`, `content`), `tone` (not a `style` literal), `appId` (not `appid`), `version` (not `targetVersion`), and none of the mini-program names (`count`, `redDot`, `formData`, `statusCode`, `scene`, `referrerInfo`, `isHighAccuracy`, `coordinateSystem`, `rotate`, `showMenu`, `mask`)",
  "status-values": "a string `status` field is only `ok` or `canceled`; an HTTP `status` number is exempt",
  "readonly-array-param": "an array parameter is `readonly`",
  "required-member": "an API member is never optional; a missing capability rejects `E_NOT_SUPPORTED`",
  "summary": "every member and every option or result field has a one-sentence summary",
  "error-code": "a `@throws` code is a member of `LX_ERROR_CODES` in src/error.ts, and never `E_INTERNAL`: that is a framework bug, not a contract",
  "tags": "an error code, a `lx.supports` key or a default named in prose is written as `@throws {E_…}`, `@supports key` or `@default value`",
  "doc-length": "a member's doc is at most 12 lines; details go on its option and result fields",
  "jargon": "a summary says what the member does, without its own path or internal terms",
  "argument-shape": "a member takes `(subject?, options?)`: at most one positional subject (a callback for `watch`/`on<Event>`), then one `options` or `patch` object last; no boolean flag argument",
  "literal-case": "a string literal is camelCase; HTTP methods, MIME-like paths and the Web `BarcodeDetector` format names (`qr_code`) are exempt",
  "readonly-array-field": "an array field of an option or result type is `readonly`",
  "url-type": "a `url` parameter or option field accepts `string | URL`; a `url` a result reports is a `string`, as `Response.url` is",
  "supports-key": "a member that can reject `E_NOT_SUPPORTED` names its `@supports` key, and every key is one `lx.supports` answers (crates/lingxia-logic/src/features.json)",
  "throws": "a member returning a Promise or a task names what it rejects with as `@throws {E_…}`, or says it never rejects",
  "type-summary": "every named type has a one-sentence summary",
  "namespace-example": "every top-level `lx` namespace has an `@example` on one of its calls",
  "spelling": "American spelling in the published declarations: `canceled`, `canceling` (not `cancelled`, `cancelling`)",
  "readonly-array-return": "an array a call returns is `readonly`",
  "supports-root": "a `@supports` key's root is the namespace of the member it guards (`lx.control.tray.update` → `control.…`), unless the member is in the designed exception list",
  "live-shape": "a value that changes is a `Live<T>`: no `current` or `get` beside an `onChange`, and an `on<Event>` neither fires once nor replays (that is a Promise or a `Live`)",
  "handle-return": "a call whose result needs a listener or a cancel before it finishes returns the handle or `Task` at once, not a Promise of one",
  "sync-void": "a method returning `void` is a fire-and-forget call on the allowlist; anything the host decides returns a Promise",
  "tag-vocabulary": "tags are `@throws {E_…} when`, `@default value`, `@platform <iOS|Android|HarmonyOS|macOS|Windows>[, …]: text` (one tag per platform group), `@permission name`, `@supports key`, `@example` with a fenced block, `@param`, `@see` or `@deprecated`",
};

const { members, types } = catalogue();
// The whole authored surface (page API, `App`, error helpers), for summaries only.
const full = catalogue({ entries: true, authored: true });
const featureKeys = new Set(JSON.parse(readFileSync(resolve(packageDir, "../../crates/lingxia-logic/src/features.json"), "utf8")).map(entry => entry.key));
const findings = [];
const find = (rule, path) => findings.push(`${rule} ${path}`);
const proseDefault = /(^|[.;:(]\s*)Default\b|\(default\b|\bdefaults? (to|is)\b|\bby default\b/m;
const jargon = /^`?lx\.[\w.]+\(|\b(Rong|js_api|LogicRoute|native-assigned|appservice|bizCode|generation-scoped|event bus)\b/;
// Drop every `readonly` array or tuple first, so a nested mutable one still shows.
function withoutReadonly(type) {
  let out = "";
  for (let i = 0; i < type.length;) {
    if (!type.startsWith("readonly ", i)) { out += type[i++]; continue; }
    let j = i + 9;
    const open = type[j];
    if ("({[".includes(open)) {
      const close = { "(": ")", "{": "}", "[": "]" }[open];
      for (let depth = 0; j < type.length; j++) {
        if (type[j] === open) depth++;
        else if (type[j] === close && --depth === 0) { j++; break; }
      }
    } else {
      while (j < type.length && /[\w.<>]/.test(type[j])) j++;
    }
    while (type.startsWith("[]", j)) j += 2;
    i = j;
  }
  return out;
}
// A conditional type (`[T] extends [JsonData<T>] ? …`) is a type-level guard, and `DeepReadonly` makes
// its argument readonly whatever it spells: neither is an array a caller hands over.
// `Uint8Array<…>` is a typed array, not an `Array<…>`.
const isMutableArray = type => !/ extends |^DeepReadonly</.test(type) && /\[\]|(?<![\w$])Array<|^\[|[|(] *\[/.test(withoutReadonly(type));
const isBareUrl = type => type === "string" || type === "string | undefined";
const PLATFORM = "(?:iOS|Android|HarmonyOS|macOS|Windows)";
const platformTag = new RegExp(`^${PLATFORM}(?:, ${PLATFORM})*(?: [^:]+)?: \\S`);
const secondPlatform = new RegExp(`[.;] ${PLATFORM}(?:, ${PLATFORM})*: `);
const tagShape = {
  throws: text => /^\{E_[A-Z_]+\}\s+\S/.test(text),
  default: text => text.length > 0,
  platform: text => platformTag.test(text) && !secondPlatform.test(text),
  permission: text => /^[a-z][\w.-]*/.test(text),
  supports: text => /^[a-z][\w.]*$/.test(text),
  example: text => text.includes("```"),
  param: () => true,
  see: text => text.length > 0,
  deprecated: () => true,
};
// The error helpers and the automation code list name codes because codes are their subject; an
// entry point's doc carries its worked example.
const namesCodes = new Set(["LxError", "LxError.name", "isLxError", "AUTOMATION_ERROR_CODES"]);
const longDoc = new Set(["LxError", "definePage"]);
// An automation driver's `E_NOT_SUPPORTED` is a page or a build that cannot do the call, which no
// `lx.supports` key names.
const inAutomation = item => (item.source?.file ?? "").startsWith("src/automation/");
// `appIncompatible` is the target package refused by this runtime, not a host capability.
const hostLacks = tag => tag.name === "throws" && /^\{?E_NOT_SUPPORTED\b/.test(tag.text.trim()) && !/'appIncompatible'/.test(tag.text);
function checkDoc(path, item) {
  const jsdoc = item.jsdoc ?? [];
  for (const tag of jsdoc) {
    const shape = tagShape[tag.name];
    if (!shape || !shape(tag.text.trim())) find("tag-vocabulary", `${path}:@${tag.name}`);
  }
  const keys = jsdoc.filter(tag => tag.name === "supports").map(tag => tag.text.trim());
  if (jsdoc.some(hostLacks) && !keys.length && !inAutomation(item)) find("supports-key", path);
  for (const key of keys) if (!featureKeys.has(key)) find("supports-key", `${path}:${key}`);
  if (/\bE_[A-Z_]+/.test(item.doc) && !item.tags.includes("throws") && !namesCodes.has(path)) find("tags", path);
  if (/lx\.supports\(/.test(item.doc) && !item.tags.includes("supports")) find("tags", path);
  if (proseDefault.test(item.doc) && !item.tags.includes("default")) find("tags", path);
  if (jargon.test(item.summary)) find("jargon", path);
}
// `(subject?, options?)`: the trailing `options`/`patch` object is the options slot, every other
// parameter a subject. An overload whose only parameter is `never` exists to reject a call.
const optionsSlot = parameter => parameter.name === "options" || parameter.name === "patch";
function shapeOf(signature) {
  const parameters = signature.parameters;
  if (parameters.length === 1 && parameters[0].type === "never") return null;
  const last = parameters.at(-1);
  const options = last && optionsSlot(last) ? last : undefined;
  const subjects = options ? parameters.slice(0, -1) : parameters;
  const fits = subjects.length <= 1 && !parameters.some(p => p.type === "boolean")
    && !subjects.some(optionsSlot);
  return { fits };
}

const staleFieldName = new RegExp("^(" + [
  "uri", "filePath", "tempFilePath", "outputPath", "iconPath", "fileSize", "sizeBytes", "currentSize", "limitSize",
  "duration", "timeout", "delay", "interval", "mimeType", "fileType", "body", "content", "appid", "targetVersion",
  "count", "redDot", "formData", "statusCode", "scene", "referrerInfo", "isHighAccuracy", "coordinateSystem",
  "rotate", "showMenu", "mask",
].join("|") + ")$|Seconds$|[a-z]Time$");

// Brands and exclusivity guards (`page?: never`) are not fields a person reads.
const isGuard = field => field.name.startsWith("__@") || field.type === "undefined" || field.type === "never";

// A key's root is the namespace it guards; these members are guarded by a key from elsewhere,
// because the capability they need belongs to another subject.
const supportsRootExceptions = new Map([
  // The notification permission exists only where the host posts notifications: one fact, one key.
  ["lx.device.permission.get", "host.notification"],
  ["lx.device.permission.request", "host.notification"],
]);
// The fire-and-forget calls, each settled in Logic or with nobody left to hear a result.
const syncVoid = new Set([
  // A pulse with nothing to wait for; a device without a vibrator throws at once.
  "lx.device.haptics",
  // The product exits or the lxapp restarts: no caller is left to hear a result.
  "lx.control.exit", "lx.app.update.apply",
  // A request to the window system, which reports neither raising nor declining.
  "lx.control.activate",
  // A flag in this process: the built-in update flow stands aside.
  "lx.control.update.claim",
]);
// Helpers whose shape is the one a reader expects of them.
const argumentShapeExceptions = new Set([
  // A type guard: the value under test, then the code to narrow to.
  "isLxError",
  // Timers read as `setTimeout` does: the delay, then the callback.
  "page.after", "page.every",
  // A combinator: its sources, then the function of their values.
  "derive",
  // The trailing rest is a type guard that resolves to `[options?]`.
  "defineStore",
  // A file write reads as the platform's: the path, then the payload.
  "lx.fs.write",
  // An immutable update takes the file, the place and the replacement.
  "lx.control.preferences.theme.withColor",
]);
// Reading the joined network asks the OS and may need a permission, which a `Live` cannot hold.
const liveShapeExceptions = new Set(["WifiApi"]);
// Calls that resolve a handle: the host says which kind it is, or the page's instance id
// exists only once it is open; the flow's outcome is a field, so nothing races the open.
// The handshake must finish before the socket can send. Its signal covers opening.
const handleReturnExceptions = new Set(["lx.network.webSocket", "lx.control.workspace.openDeclared", "automation().plugin.openNative"]);
const settlesAsync = returns => /^Promise<|^\w*Task\b/.test(returns);
// A request's or response's `body` keeps its Web name on a type that projects one; beside
// `json` it is a mocked response's payload.
const fetchTwin = fields => fields.some(field => ["method", "status", "json"].includes(field.name));
// Fields that repeat a View contract record field for field, so the two read alike.
const viewTwinFields = new Set([
  // The View's `FrameStats.inputToPresent`, which `measureFrames` resolves on the page.
  "PageFramePacing.inputToPresent.count",
  // Theme file keys also name the corresponding classes.
  "ThemeFile.duration", "ThemeSettings.duration",
]);

function checkMember(member) {
  const name = member.path.split(".").pop();
  // An `App` hook is a callback the app supplies, and a class prototype repeats its interface.
  if (member.path.includes(".prototype.")) return;
  const hook = member.path.startsWith("App.");
  if (!member.summary) find("summary", member.path);
  checkDoc(member.path, member);
  // Overloads are documented one by one, so each is held to the limit on its own.
  const written = member.signatures?.length > 1 ? member.signatures : [member];
  if (!longDoc.has(member.path) && written.some(doc => doc.doc.split("\n").length + doc.tags.length > 12)) find("doc-length", member.path);
  // Outside `lx` an optional value is data (`page.opener` when nothing opened the page).
  if (member.optional && !hook && (member.path.startsWith("lx.") || member.kind === "method")) find("required-member", member.path);
  const keys = (member.jsdoc ?? []).filter(tag => tag.name === "supports").map(tag => tag.text.trim());
  const namespace = member.path.startsWith("lx.") ? member.path.split(".")[1] : null;
  for (const key of namespace ? keys : []) {
    const allowed = supportsRootExceptions.get(member.path);
    if (key.split(".")[0] !== namespace && !(allowed && key.startsWith(allowed))) find("supports-root", `${member.path}:${key}`);
  }
  if (member.kind !== "method") return;
  const settles = member.signatures.some(signature => settlesAsync(signature.returns));
  if (settles && !member.tags.includes("throws") && !/\bNever rejects\b/.test(member.doc)) find("throws", member.path);
  // Each overload is its own contract: one that settles names what it rejects with.
  if (member.signatures.length > 1) {
    member.signatures.forEach((signature, index) => {
      if (settlesAsync(signature.returns) && !signature.tags.includes("throws") && !/\bNever rejects\b/.test(signature.doc)) {
        find("throws", `${member.path}#${index + 1}`);
      }
    });
  }
  if (/^get[A-Z]/.test(name)) find("no-get-read", member.path);
  if (!argumentShapeExceptions.has(member.path) && member.signatures.some(signature => shapeOf(signature)?.fits === false)) find("argument-shape", member.path);
  if (/^(watch\w*|on[A-Z]\w*)$/.test(name) && !hook) {
    const shaped = member.signatures.every(signature =>
      signature.returns === "() => void" && /SignalOptions/.test(signature.parameters.at(-1)?.type ?? ""));
    if (!shaped) find("subscription-shape", member.path);
  }
  if (/^on[A-Z]/.test(name) && !hook && /\b(once|replays?|replayed|the current value)\b/i.test(member.doc)) find("live-shape", member.path);
  if (!handleReturnExceptions.has(member.path) && member.signatures.some(signature =>
    signature.resolves.some(field => /^on[A-Z]/.test(field) || field === "cancel" || field === "close"))) find("handle-return", member.path);
  if (member.path.startsWith("lx.") && member.signatures.some(signature => signature.returns === "void") &&
    !/^(watch\w*|on[A-Z]\w*)$/.test(name) && !syncVoid.has(member.path)) find("sync-void", member.path);
  for (const signature of member.signatures) {
    if (isMutableArray(signature.returns.replace(/^Promise<(.*)>$/, "$1"))) find("readonly-array-return", member.path);
    for (const parameter of signature.parameters) {
      if (isMutableArray(parameter.type))
        find("readonly-array-param", `${member.path}(${parameter.name})`);
      if (parameter.name === "url" && isBareUrl(parameter.type)) find("url-type", `${member.path}(${parameter.name})`);
    }
  }
}
function checkFields(type, fields) {
  const names = new Set(fields.map(field => field.name));
  // `current`/`get` beside `onChange` is a value that changes, written the long way.
  if (names.has("onChange") && (names.has("current") || names.has("get")) && !liveShapeExceptions.has(type)) find("live-shape", type);
  for (const field of fields) {
    if (isGuard(field)) continue;
    const path = `${type}.${field.name}`;
    if (!field.summary) find("summary", path);
    checkDoc(path, field);
    const webName = (field.name === "body" && fetchTwin(fields)) || viewTwinFields.has(path);
    const method = /^\(.*\) => /.test(field.type);
    if (!method && ((staleFieldName.test(field.name) && !webName) || /^is[A-Z]/.test(field.name) || (field.name === "style" && /^"/.test(field.type)))) find("field-name", path);
    if (!method && isMutableArray(field.type)) find("readonly-array-field", path);
    if (field.name === "url" && isBareUrl(field.type) && full.inputs.has(type)) find("url-type", path);
    if (field.name === "status" && field.type !== "number") {
      const values = [...field.type.matchAll(/"([^"]+)"/g)].map(([, value]) => value);
      if (values.some(value => value !== "ok" && value !== "canceled")) find("status-values", path);
    }
  }
}

// The same rules over `lx` and the rest of the authored surface: the page API, stores, plugins
// and the automation drivers.
const known = new Set(members.map(member => member.path));
for (const member of members) checkMember(member);
for (const member of full.members) if (!known.has(member.path)) { known.add(member.path); checkMember(member); }
for (const [type, fields] of types) checkFields(type, fields);
for (const [type, fields] of full.types) if (!types.has(type)) checkFields(type, fields);
const named = [...full.typeInfo].filter(([name]) => !/[.(]/.test(name)).concat([...full.aliases]);
for (const [name, info] of named) {
  if (!info.summary) find("type-summary", name);
  if (/^Get[A-Z]/.test(name)) find("no-get-read", name);
  if (jargon.test(info.doc ?? "")) find("jargon", name);
}
for (const namespace of members.filter(member => member.path.split(".").length === 2)) {
  const under = members.filter(member => member.path === namespace.path || member.path.startsWith(`${namespace.path}.`));
  if (!under.some(member => member.tags.includes("example"))) find("namespace-example", namespace.path);
}

// A `@throws` code must be one `LxErrorCode` names, or `e.code === …` on it would not type-check.
const declaredCodes = new Set(readFileSync(resolve(packageDir, "src/error.ts"), "utf8").match(/LX_ERROR_CODES = \[([^]*?)\]/)[1].match(/E_[A-Z_]+/g));
// The automation drivers add their own codes for test tooling.
const automationCodes = new Set(readFileSync(resolve(packageDir, "src/automation/index.ts"), "utf8").match(/AUTOMATION_ERROR_CODES = \[([^]*?)\] as const/)[1].match(/E_[A-Z_]+/g));
for (const file of ["src/generated/logic.ts", "src/page.ts", "src/index.ts", "src/store.ts", "src/plugin.ts", "src/automation/index.ts"]) {
  for (const [, code] of readFileSync(resolve(packageDir, file), "utf8").matchAll(/@throws \{(E_[A-Z_]+)\}/g)) {
    const allowed = file.includes("automation") ? automationCodes.has(code) || declaredCodes.has(code) : declaredCodes.has(code);
    if (!allowed || code === "E_INTERNAL") find("error-code", `${file}:${code}`);
  }
}

for (const file of ["src/generated/logic.ts", "src/page.ts", "src/index.ts", "src/error.ts", "src/mocks.ts"]) {
  for (const [word] of readFileSync(resolve(packageDir, file), "utf8").matchAll(/\w*cancell(?:ed|ing)\w*/gi)) {
    find("spelling", `${file}:${word}`);
  }
}

// Literals are read from the declarations, where a union alias such as `HostOs` is spelled out.
// `BarcodeDetector` names its formats in snake case, and a Web twin keeps them.
// Theme file keys and role names keep the View contract's spelling.
const themeRoles = new Set(JSON.parse(readFileSync(resolve(packageDir, "../../contracts/view/schema.json"), "utf8")).roles.map(role => role.name));
const barcodeFormat = /^(aztec|code_128|code_39|code_93|codabar|data_matrix|ean_13|ean_8|itf|pdf417|qr_code|upc_a|upc_e|unknown)$/;
let themeType = false;
for (const line of readFileSync(resolve(packageDir, "src/generated/logic.ts"), "utf8").split("\n")) {
  if (line.startsWith("export ")) themeType = /^export (type|interface) Theme/.test(line);
  if (/^\s*(\*|\/\/|\/\*)/.test(line) || /Brand\]:/.test(line) || /^\s*import\b|\bfrom '/.test(line)) continue;
  for (const [, literal] of line.matchAll(/'([^'\s]+)'/g)) {
    if (themeType && (literal === "text-size" || themeRoles.has(literal) || (literal === "*" && line.trimStart().startsWith("'*'?:")))) continue;
    if (/^[A-Z]+$/.test(literal) || /^[a-z0-9]+([A-Z][a-z0-9]*)*$/.test(literal) || barcodeFormat.test(literal)) continue;
    if (/:\/\/|\$\{|\//.test(literal) || /^[a-z][\w.]*\.\w/.test(literal)) continue;
    find("literal-case", `logic.ts:'${literal}'`);
  }
}

const current = [...new Set(findings)].filter(finding => !only || only.has(finding.split(" ")[0])).sort();
if (write) {
  const byRule = Object.fromEntries(Object.keys(rules).map(rule => [rule, current.filter(f => f.startsWith(`${rule} `)).map(f => f.slice(rule.length + 1))]));
  writeFileSync(baselinePath, `${JSON.stringify(byRule, null, 2)}\n`);
  console.log(`wrote ${baselinePath} (${current.length} findings)`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, "utf8"));
const allowed = new Set(Object.entries(baseline).filter(([rule]) => !only || only.has(rule)).flatMap(([rule, paths]) => paths.map(path => `${rule} ${path}`)));
const fresh = current.filter(finding => !allowed.has(finding));
const stale = [...allowed].filter(finding => !current.includes(finding));
let failed = false;
if (fresh.length) {
  failed = true;
  console.error(`API style: ${fresh.length} new finding(s):`);
  for (const finding of fresh) {
    const [rule, path] = finding.split(" ");
    console.error(`  ${path}: ${rule}: ${rules[rule]}`);
  }
}
if (stale.length) {
  failed = true;
  console.error(`API style: fixed, so remove from typegen/api-style-baseline.json:\n  ${stale.join("\n  ")}`);
}
if (failed) process.exit(1);
const covered = members.length + [...types.values()].flat().filter(field => !isGuard(field)).length;
console.log(`API style: ${members.length} members, ${types.size} option and result types; ${current.length} baseline findings (${current.filter(f => f.startsWith("summary ")).length} without a summary of ${covered}).`);
