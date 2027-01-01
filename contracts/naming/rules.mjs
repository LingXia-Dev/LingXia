// The naming rules View and Liuli share: word lists, the shapes a name or value takes, and every
// exception with why. Two checkers read it: `contracts/view/check-style.mjs` over the View contract
// (`api.json`) and `packages/liuli/scripts/check-prop-names.mjs` over Liuli's TypeScript.
// The rules themselves are written out in docs/internal/naming.md.

// British spellings a name, a value or a public doc must not use. Explicit words only: -ise is not a pattern.
const britishStems = {
  colour: 'color', centre: 'center', behaviour: 'behavior', grey: 'gray', favourite: 'favorite', honour: 'honor',
  neighbour: 'neighbor', flavour: 'flavor', labour: 'labor', rumour: 'rumor', humour: 'humor', armour: 'armor',
  harbour: 'harbor', vapour: 'vapor', odour: 'odor', analogue: 'analog',
  programme: 'program', licence: 'license', defence: 'defense', offence: 'offense', metre: 'meter', litre: 'liter',
  fibre: 'fiber', theatre: 'theater', calibre: 'caliber', sombre: 'somber', artefact: 'artifact', aluminium: 'aluminum',
  cheque: 'check', tyre: 'tire', mould: 'mold', storey: 'story', jewellery: 'jewelry',
  ageing: 'aging', manoeuvre: 'maneuver', enrol: 'enroll', fulfil: 'fulfill', instalment: 'installment', practise: 'practice',
  sceptic: 'skeptic', plough: 'plow', aeroplane: 'airplane', kerb: 'curb', cosy: 'cozy', whilst: 'while', amongst: 'among',
};
const britishInflected = {
  cancelled: 'canceled', cancelling: 'canceling', labelled: 'labeled', labelling: 'labeling', modelled: 'modeled',
  modelling: 'modeling', travelled: 'traveled', travelling: 'traveling', signalled: 'signaled', signalling: 'signaling',
  totalled: 'totaled', totalling: 'totaling', levelled: 'leveled', levelling: 'leveling', channelled: 'channeled',
  marshalled: 'marshaled', tunnelling: 'tunneling', focussed: 'focused', focussing: 'focusing', dialling: 'dialing',
  fuelled: 'fueled', grey: 'gray', greyed: 'grayed', greys: 'grays', analyse: 'analyze', analysed: 'analyzed',
  analysing: 'analyzing', paralyse: 'paralyze', centred: 'centered', centres: 'centers',
  centring: 'centering', coloured: 'colored', colouring: 'coloring', colours: 'colors', colourful: 'colorful',
  behaviours: 'behaviors', favourites: 'favorites', honoured: 'honored', neighbours: 'neighbors', neighbouring: 'neighboring',
  enrolment: 'enrollment', fulfilment: 'fulfillment', metres: 'meters', licences: 'licenses',
};
const iseVerbs = ['organ', 'recogn', 'initial', 'normal', 'optim', 'minim', 'maxim', 'summar', 'custom', 'priorit', 'synchron',
  'serial', 'deserial', 'visual', 'util', 'emphas', 'final', 'author', 'apolog', 'categor', 'memor', 'standard', 'special',
  'real', 'local', 'capital', 'character', 'symbol', 'token', 'sanit', 'stabil', 'personal', 'random', 'virtual', 'material',
  'central', 'general', 'internal', 'external', 'modern', 'polar', 'harmon', 'critic', 'theor', 'fantas', 'equal', 'neutral',
  'item', 'global', 'linear', 'factor', 'parameter', 'mobil', 'immobil', 'public'];
export const british = new Map([...Object.entries(britishStems), ...Object.entries(britishInflected)]);
for (const stem of iseVerbs)
  for (const [gb, us] of [['ise', 'ize'], ['ised', 'ized'], ['ises', 'izes'], ['ising', 'izing'], ['isation', 'ization'], ['isations', 'izations'], ['iser', 'izer']])
    british.set(`${stem}${gb}`, `${stem}${us}`);
for (const [gb, us] of Object.entries(britishStems)) if (!british.has(`${gb}s`)) british.set(`${gb}s`, `${us}s`);
// Whole words only, so a unit's prefixed forms are words of their own.
for (const prefix of ['kilo', 'centi', 'milli', 'micro', 'nano'])
  for (const [gb, us] of [['metre', 'meter'], ['metres', 'meters'], ['litre', 'liter'], ['litres', 'liters']]) british.set(`${prefix}${gb}`, `${prefix}${us}`);

/** A name, value or sentence split into lower-case words: camelCase, kebab, snake and punctuation. */
export const words = text => text.replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2').split(/[\s_\-./:,;()'"`!?[\]{}<>|=+*]+/).filter(Boolean).map(word => word.toLowerCase());
export const britishIn = text => words(text).filter(word => british.has(word));
export const wordsFrom = (text, table) => words(text).filter(word => table.has(word));

// One word per concept: the word to use instead.
export const concepts = new Map([['choose', 'select'], ['chooses', 'selects'], ['choosing', 'selecting'], ['chose', 'selected'], ['chosen', 'selected']]);
// Abbreviations, with the word to write. Allowed: min, max, ref, src, id, ms, the size scale, `ops` and
// `doc` (owner 2026-12-08), and the web's own words: `nav` (the <nav> element), `params` (URLSearchParams),
// `info` (a tone).
export const abbreviations = new Map([
  ['attr', 'attribute'], ['attrs', 'attributes'], ['msg', 'message'], ['msgs', 'messages'], ['btn', 'button'], ['idx', 'index'],
  ['num', 'number'], ['val', 'value'], ['vals', 'values'], ['img', 'image'], ['opts', 'options'], ['opt', 'option'], ['ctx', 'context'],
  ['err', 'error'], ['evt', 'event'], ['elem', 'element'], ['prev', 'previous'], ['cur', 'current'], ['curr', 'current'],
  ['desc', 'description'], ['len', 'length'], ['pos', 'position'], ['str', 'string'], ['obj', 'object'], ['arr', 'array'],
  ['tmp', 'temporary'], ['cnt', 'count'], ['col', 'column'], ['cols', 'columns'], ['config', 'configuration'], ['auth', 'authorization'],
  ['init', 'initial'], ['dir', 'direction'], ['ts', 'timestamp'], ['res', 'result'],
  ['req', 'request'], ['cb', 'callback'], ['fn', 'function'], ['bg', 'background'], ['btns', 'buttons'],
]);

// A number named for time: a duration, delay or timeout, which ends in Ms when it is in milliseconds.
export const timeName = /^(?:time|delta|duration|delay|timeout|interval|wait|debounce|throttle)$|(?:Delay|After|Duration|Timeout|Interval|Time|Wait|Debounce|Throttle)$/;
// Time that keeps the web's name, by `Owner.name` or bare name.
export const webTwins = new Map([
  ['timeStamp', 'the DOM event field, in ms'],
  ['Video.currentTime', 'HTMLMediaElement, in seconds'],
  ['VideoTimeEvent.currentTime', 'HTMLMediaElement, in seconds'],
  ['Video.duration', 'HTMLMediaElement, in seconds'],
  ['VideoMetadata.duration', 'HTMLMediaElement, in seconds'],
  ['LoadedMetadataEvent.duration', 'HTMLMediaElement, in seconds'],
  ['AudioBuffer.duration', 'the Web Audio API, in seconds'],
  ['AudioContext.currentTime', 'the Web Audio API, in seconds'],
]);

// Instants in epoch ms: a time, not a duration, so no Ms suffix. By `Owner.name`.
export const instants = new Map([
  ['LogEntry.time', 'when the line was logged, in epoch ms'],
]);

// An exported constant value (a list such as `DIGIT_KEYS`, a number, a string) is UPPER_SNAKE; a
// namespace of functions (`format`, `performance`) is camelCase.
export const constantName = /^[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)*$/;
export const constantType = /^(?:readonly .+\[\]|readonly \[.*\]|number|string|boolean|"[^"]*"|-?\d[\d.]*)$/;

// A multi-word string value is kebab-case; a code is UPPER_SNAKE.
export const kebab = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$|^[A-Z0-9_]+$/;
// String values copied verbatim from elsewhere, by `Owner.field` or type name.
export const copiedLiterals = new Map([
  ['VectorGradient.units', "SVG's gradientUnits values"],
  ['VideoErrorReason', 'the camelCase ids of the lx error registry, shared with Logic'],
  ['ImageErrorReason', 'the camelCase ids of the lx error registry, shared with Logic'],
  ['WebViewErrorReason', 'the camelCase ids of the lx error registry, shared with Logic'],
  ['SystemColor', "CSS's system color keywords"],
  ['NamedColor', "CSS's named colors"],
  ['Color', "CSS's color keywords, currentColor and transparent, beside the roles"],
]);

// A resource's `status`, the lifecycle of a load, a stream or a connection, takes these words.
export const statuses = new Set(['idle', 'pending', 'streaming', 'done', 'failed', 'canceled', 'connecting', 'connected', 'active', 'paused', 'closed']);
// A `status` that is not a resource lifecycle, by `Owner.status`: a domain's own states.
export const statusDomains = new Map([
  ['AvatarProps.status', "a person's presence (online, away, busy, offline)"],
  ['ComposerDictation.status', 'whether dictation is idle, listening or recognizing speech'],
  ['MessageBubbleProps.status', "a sent message's delivery (sending, sent, failed)"],
  ['MessageToolCallState.status', "an agent tool call's approval and run (waiting for approval, running, denied)"],
  ['JinshuToolResult.status', 'the result an agent tool returns to the model (ok, pending-review, error)'],
  ['Suggestion.status', 'whether a suggestion still applies to the document (pending, outdated)'],
  ['ApplyOpsResult.status', 'what came of ops on a document (applied, unchanged, refused)'],
  ['SaveAllResult.status', 'whether closing the app now loses anything (safe, would-lose)'],
  ['JinshuEditorSaving.saveStatus', "a document's save state (saved, dirty, saving, conflict, failed)"],
  ['JinshuPageState.saveStatus', "a document's save state (saved, dirty, saving, conflict, failed)"],
  ['JinshuPageState.status', "whether a page's document is there to show (loading, ready, missing, failed)"],
  ['JinshuSourceState.saveStatus', "a document's save state (saved, dirty, saving, conflict, failed)"],
  ['SaveAnswer.status', "what the app's store answers to a save (saved, conflict, missing, failed)"],
  ['SaveAsAnswer.status', "what the app's own Save As answers (saved, canceled, failed)"],
  ['SaveResult.status', 'how one save ended (saved, conflict, missing, failed, refused)'],
  ['WouldDropResult.status', 'that a save was refused, as lines of the file would be lost (refused)'],
  ['SaveAsResult.status', 'how one copy ended (saved, canceled, failed, refused)'],
  ['RefreshResult.status', 'what a look at the store found (unchanged, reloaded, conflict, missing, failed)'],
  ['EditResult.status', 'what came of an edit (applied, unchanged, refused)'],
  ['AgentEditResult.status', "what came of an agent's edit (applied, suggested, unchanged, refused)"],
  ['StreamResult.status', "what came of an agent's writing (applied, suggested, unchanged, refused)"],
  ['AgentUndoResult.status', "what came of an agent's undo (applied, withdrawn, unchanged, refused)"],
  ['AnswerResult.status', "what came of the person's answer (settled, canceled, refused, failed, none-waiting)"],
  ['SaveRequestResult.status', "what came of an agent's request to save (saved, waiting, refused, failed)"],
  ['MoveDraftResult.status', 'what came of moving a draft to another key (moved, unchanged, refused, failed)'],
  ['RemoveResult.status', 'what came of deleting a document (removed, refused, failed)'],
  ['HuapingPageState.saveStatus', "a drawing's save state (saved, dirty, saving, conflict, failed)"],
  ['HuapingPageState.status', "whether a page's drawing is there to show (loading, ready, missing, failed)"],
  ['HuapingSourceState.saveStatus', "a drawing's save state (saved, dirty, saving, conflict, failed)"],
  ['HuapingToolResult.status', 'the result an agent tool returns to the model (ok, pending-review, error)'],
]);

// The shared vocabularies: by the union's name or the prop's.
export const vocabularies = {
  size: new Set(['xs', 'sm', 'md', 'lg', 'xl', 'full']),
  tone: new Set(['neutral', 'info', 'success', 'warning', 'danger', 'accent', 'positive', 'negative']),
  width: new Set(['fill', 'content', 'full']),
};

// Directions are start/end. A sequence moves previous/next (PageTurnEvent) and a stepper
// increment/decrement (AdjustEvent); these name a physical direction on purpose.
export const physical = new Map([
  ['SwipeEvent.direction', 'a swipe is a motion on the glass; `inline` gives it as start/end'],
  ['SketchPlace.place.side', 'which side of an element on the paper of a drawing, which has no reading direction'],
  ['SketchEnd.side', 'the side of an element, on the paper of a drawing, that an arrow is attached to'],
  ['Sketch.align(to)', 'edges on the paper of a drawing, which has no reading direction'],
  ['Edges.left', "a box's physical sides, as the system's safe-area insets and CSS's inset give them"],
  ['Edges.right', "a box's physical sides, as the system's safe-area insets and CSS's inset give them"],
]);

// `can<X>` booleans: a fact the platform or component reports, never a switch.
export const facts = new Map([
  ['Env.canDock', 'the window can dock to a screen edge'],
  ['Video.canSeek', 'the player accepts seeks'],
  ['canUndo', 'there is a step to undo'],
  ['prop canUndo', 'there is a step to undo'],
  ['canRedo', 'there is a step to redo'],
  ['prop canRedo', 'there is a step to redo'],
  ['canCopy', 'there is something to copy'],
  ['prop canCopy', 'there is something to copy'],
  ['hasMore', 'the source has rows beyond those loaded'],
]);

// Parameters named `kind`, which otherwise names only a data discriminant.
export const kindParameters = new Map([
  ['haptics', "Logic's `lx.device.haptics(kind)` and its `HapticKind`, which View re-exports; the name never appears at a call site"],
]);

// Names copied from a web standard that the name rules would otherwise read as ours, by `Owner.name`.
export const webNames = new Map([
  ['VectorGradient.from', "CSS conic-gradient's `from <angle>`"],
]);

// Event names that keep a native event's spelling, which is past tense or -ing.
export const eventTense = new Map([
  ['onPlaying', "HTMLMediaElement's playing event"],
  ['onWaiting', "HTMLMediaElement's waiting event"],
  ['onSeeked', "HTMLMediaElement's seeked event"],
  ['onEnded', "HTMLMediaElement's ended event"],
  ['onBlocked', "the <webview> element's own event, passed through"],
]);

// An event's number that names a place in a list ends in Index; these bare words say a place without
// saying which kind. Elsewhere they are offsets and coordinates (a text op's `from`), not list places.
export const placeWords = new Set(['from', 'to', 'at', 'position', 'place']);

/** Rule checks both checkers apply to one public name. Each returns [rule, message] pairs. */
// Event names are bare present tense. Irregular pasts end in neither -ed nor -ing; these nouns do.
const irregularPast = new Set(['shown', 'sent', 'done', 'seen', 'hidden', 'begun', 'drawn', 'given', 'known', 'taken', 'thrown',
  'written', 'chosen', 'broken', 'frozen', 'made', 'held', 'found', 'lost', 'gone', 'won', 'shut', 'stuck', 'struck']);
const tenseNouns = new Set(['thing', 'ring', 'ping', 'string', 'spring', 'king', 'wing', 'swing', 'feed', 'need', 'seed', 'speed', 'bed', 'shed', 'embed', 'red', 'heading', 'setting']);
export const pastOrProgressive = name => {
  const last = words(name).pop() ?? '';
  return irregularPast.has(last) || (/(?:ed|ing)$/.test(last) && !tenseNouns.has(last));
};

export function nameFindings(name, { number = false, owner = '' } = {}) {
  const out = [];
  for (const word of new Set(wordsFrom(name, abbreviations))) out.push(['abbreviation', `${word} → ${abbreviations.get(word)}`]);
  for (const word of new Set(wordsFrom(name, concepts))) out.push(['concept', `${word} → ${concepts.get(word)}`]);
  const bound = name.match(/^([a-z]\w*?)(Min|Max|Minimum|Maximum)$/);
  if (bound) out.push(['bounds', `${name} → ${bound[2].slice(0, 3).toLowerCase()}${bound[1][0].toUpperCase()}${bound[1].slice(1)}`]);
  if (name === 'testId') out.push(['test-id', 'testId → data-testid']);
  if (/[a-z](?:IDs?|URLs?|HTML|JSON|API|UI)(?:[A-Z]|$)/.test(name)) out.push(['id-casing', `${name}: write Id and Url`]);
  if (number && /(?:Event|\.on[A-Z]\w*)$/.test(owner) && placeWords.has(name)) out.push(['index-name', `${name} → ${name}Index`]);
  if (number && /^total[A-Z]\w*s$/.test(name)) out.push(['count', `${name} → ${name[5].toLowerCase()}${name.slice(6, -1)}Count`]);
  if (words(name).some(word => word === 'left' || word === 'right') && !physical.has(owner ? `${owner}.${name}` : name))
    out.push(['direction', `${name}: start/end, not left/right`]);
  return out;
}

// Types copied from a web standard: their members keep its names, literals and argument order.
export const standardTypes = new Map([
  ...['CanvasCompositeOperation', 'CanvasContext', 'CanvasGradient', 'CanvasMatrix', 'CanvasPathMethods', 'CanvasPattern', 'ImageData', 'Path2D', 'TextMetrics']
    .map(name => [name, 'the Canvas 2D API']),
  ...['ArrowChord', 'PlainArrowKey', 'EdgeKeyName', 'EditingKeyName', 'EditorKeyName', 'KeyChordName', 'KeyCommandKey', 'KeyCommandName', 'KeyLetter', 'KeyDigit', 'RemoteKeyName', 'MediaKeyName'].map(name => [name, "KeyboardEvent's key names"]),
  ['HeldKeyName', "KeyboardEvent.code names a physical key"],
  ['HeldKeyEvent', "KeyboardEvent.code names the physical key in key"],
  ...['AudioContext', 'AudioContextState', 'AudioNode', 'AudioParam', 'AudioBuffer', 'AudioScheduledSourceNode', 'AudioBufferSourceNode',
    'OscillatorNode', 'GainNode', 'StereoPannerNode', 'PannerNode', 'BiquadFilterNode', 'BiquadFilterType', 'DynamicsCompressorNode',
    'AudioDestinationNode', 'AudioListener'].map(name => [name, 'the Web Audio API']),
  ...['fetch', 'RequestInit'].map(name => [name, 'the Fetch standard']),
  ...['ImageBitmapOptions', 'ImageBitmapSource', 'OffscreenCanvas', 'setTimeout', 'setInterval', 'clearTimeout', 'clearInterval',
    'requestAnimationFrame', 'cancelAnimationFrame'].map(name => [name, 'the HTML standard']),
  ['BackgroundGradient', "CSS's gradient syntax"],
  ['VectorPath', "SVG's path data"],
]);
// Types that are a file format's own, by `package.Type`: their members and values stay as its files write them.
const sceneFormat = 'the open scene format Huaping reads and writes';
export const formatTypes = new Map(
  ['Arrowhead', 'ElementBase', 'Style', 'ImageElement', 'DrawingFile']
    .map(name => [`huaping.${name}`, sceneFormat]));
// Props and fields copied from HTML and ARIA, which keep their names and values; every `aria-*` too.
export const ariaName = /^aria-/;
export const standardProps = new Map([
  ['role', 'the ARIA role'],
  ['dir', "HTML's dir attribute"],
  ['type', "HTML's input type"],
  ['inputMode', "HTML's inputmode"],
  ['autoComplete', "HTML's autocomplete"],
  ['enterKeyHint', "HTML's enterkeyhint"],
  ['autoCapitalize', "HTML's autocapitalize"],
  ['closedBy', "HTML's dialog closedby"],
  ['heldKeys', "KeyboardEvent.code names the physical keys an editor takes"],
  ['keys', "KeyboardEvent's key names an editor takes"],
]);
export const isStandardProp = name => ariaName.test(name) || standardProps.has(name);

// Handlers whose event type is shared by several names, by handler.
export const sharedEvents = new Map([
  ['onFocus', ['FocusChangeEvent', 'focus and blur carry one shape']],
  ['onBlur', ['FocusChangeEvent', 'focus and blur carry one shape']],
  ['onPlay', ['VideoEvent', "the media events that carry nothing but the video's state"]],
  ['onPlaying', ['VideoEvent', "the media events that carry nothing but the video's state"]],
  ['onWaiting', ['VideoEvent', "the media events that carry nothing but the video's state"]],
  ['onEnded', ['VideoEvent', "the media events that carry nothing but the video's state"]],
  ['onTimeUpdate', ['VideoTimeEvent', 'the media events that carry the playback time']],
  ['onSeeked', ['VideoTimeEvent', 'the media events that carry the playback time']],
  ['onPointer', ['PointerInputEvent', "the web's PointerEvent has another shape"]],
  ['onUndo', ['EditorCommandEvent', 'the commands of a text field carry one shape']],
  ['onRedo', ['EditorCommandEvent', 'the commands of a text field carry one shape']],
  ['onCopy', ['EditorCommandEvent', 'the commands of a text field carry one shape']],
  ['onCut', ['EditorCommandEvent', 'the commands of a text field carry one shape']],
  ['onSelectAll', ['EditorCommandEvent', 'the commands of a text field carry one shape']],
  ['onWheel', ['WheelInputEvent', "the web's WheelEvent has another shape"]],
]);

// A text field keeps its value first so a cell setter can hear it directly.
export const textChangeParameters = 'value: string, event: TextChangeEvent';

// Handlers that return a value, against rules 2 and 3: the type they return, and why.
export const handlerResults = new Map([
  ['onContext', ['CanvasContextResult', "rules 2 and 3: runs once per context and returns that context's disposer, as an effect does"]],
]);

// A boolean says what is, not what to do: these verb prefixes make it an instruction.
export const booleanVerb = /^(?:show|hide|enable|disable|allow|with|use|is|should)[A-Z0-9]/;

// has<Part> shows or leaves out a part the component draws; each name with the part. Undotted names are
// Liuli's, `prop <name>` keys the View's.
export const hasParts = new Map([
  ['hasAgentActivity', "JinshuView's marks on the agent's edits"],
  ['hasArea', "LineChart's fill under the line"],
  ['hasAvatarSpace', "MessageBubble's gutter where an avatar goes"],
  ['hasBackground', "the paper behind drawingToSvg's picture"],
  ['hasButtons', "Carousel's previous and next buttons"],
  ['hasCancel', "Dialog's cancel button"],
  ['hasChevron', "Item's trailing chevron"],
  ['hasClear', "a text or picker field's clear button"],
  ['hasCloseButton', "a dialog's, popover's or picker's close button"],
  ['hasCodeCopyButton', "the copy button on a rendered code block"],
  ['hasCopyButton', "Code's copy button"],
  ['hasCount', "TextArea's character count"],
  ['hasEndDot', "the dot on a line's last point"],
  ['hasEndLabel', "LineChart's value label at the line's end"],
  ['hasExport', "HuapingEditor's commands to export the drawing and to copy it as a picture"],
  ['hasFind', "JinshuView's find bar"],
  ['hasHours', "Timer's hours field"],
  ['hasLineGuides', "TreeList's indent guides"],
  ['hasLineNumbers', "Code's line numbers"],
  ['hasRequiredMark', "Field's required mark"],
  ['hasScale', "LineChart's value axis"],
  ['hasSearch', "a list picker's search box"],
  ['hasSelectAll', "a multi-choice list's select-all row"],
  ['hasSpotlight', "Tour's dimmed spotlight around the step"],
  ['hasSteppers', "NumberInput's step buttons"],
  ['hasTime', "DateInput's time-of-day field"],
  ['hasTimestamps', "LogStream's time column"],
  ['hasTitle', "JinshuView's document title"],
  ['hasToolbar', "LogStream's toolbar"],
  ['hasTooltip', "IconButton's tooltip"],
  ['hasSave', 'the source has a `save`'],
  ['hasSaveAs', 'the source has a `saveAs`'],
  ['hasUndo', "an editor's Undo and Redo buttons"],
  ['hasUpdateHighlights', "JinshuView's highlight on blocks that just changed"],
  ['hasStylePanel', "HuapingEditor's style panel"],
  ['hasValueBubble', "Slider's value bubble over the thumb"],
  ['hasWeekNumbers', "Calendar's week-number column"],
  ['hasZoom', "Lightbox's zoom controls"],
  ['hasZoomBar', "HuapingView's zoom and fit buttons"],
]);

// Liuli booleans that default to true outside has<Part>/default<X>, by `Owner.name`.
export const defaultTrue = new Map([
  ['DialogProps.modal', 'rule 1: a dialog blocks the page unless asked not to'],
  ['MenuCheckboxData.keepOpen', 'rule 1: a checkable menu row stays open to show its change'],
  ['MenuRadioData.keepOpen', 'rule 1: a checkable menu row stays open to show its change'],
  ['JinshuEditorProps.confirmLeave', 'rule 1: a safeguard, on unless turned off'],
  ['HuapingEditorProps.confirmLeave', 'rule 1: a safeguard, on unless turned off'],
  ['GestureOptions.enabled', 'rule 1: switches the whole hook'],
  ['PanZoomOptions.pan', 'rule 1: switches one gesture'],
]);

// Values outside the shared size/tone/width words, each a different axis the prop also has to say.
export const vocabularyExceptions = new Map([
  ['IconProps.size', '`inline` follows the surrounding text line'],
  ['ChartProps.size', '`content` hugs a plot that has its own height, the width word'],
  ['SkeletonProps.textSize', 'a text style from the type scale (body, title), not the size scale'],
  ['ListDetailProps.contentWidth', 'a reading measure (prose, wide), not stretch or hug'],
  ['JinshuViewProps.contentWidth', 'a reading measure (prose), as ListDetail\'s contentWidth'],
  ['SparklineProps.tone', '`series` takes the chart series color, as in a chart'],
  ['SpinnerProps.tone', '`on-media` says it sits on a photo or video'],
  ['PageControlProps.tone', '`on-media` says it sits on a photo or video'],
  ['CalloutBlock.tone', '`tip` is the Markdown alert type the stored block round-trips'],
]);

// initial<X> names that are one-off targets; a starting state is default<X>.
export const initialTargets = new Map([['initialFocus', 'where focus lands once, as the surface opens']]);

// Files that list CSS's named colors, which spell grey both ways; the word is allowed there only.
export const cssColorLists = new Map([
  ['packages/lingxia-view/src/style/css-color.js', 'the CSS named-color table'],
  ['packages/lingxia-view/src/generated/authoring.d.ts', 'NamedColor, generated from the CSS named colors'],
  ['contracts/view/colors.json', 'the CSS named colors the contract generates from'],
]);
