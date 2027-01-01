# Naming: one rule set for View and Liuli

Every public name an app writes or reads, in the View contract and in Liuli, follows these rules.
Two checkers enforce them over different inputs: `contracts/view/check-style.mjs` reads the View
contract (`api.json`, the generated declarations), and `packages/liuli/scripts/check-prop-names.mjs`
reads Liuli's TypeScript. Both take their word lists and every listed exception, each with its
reason, from `contracts/naming/rules.mjs`. An exception goes there with a reason, or it is not one;
an exception that no longer matches a name fails the check. Naming findings are never baselined:
`check-style.mjs --write` refuses them. `node --test contracts/naming/rules.test.mjs` tests the shared
rules; `contracts/view/check-style.test.mjs` and `packages/liuli/scripts/check-prop-names.test.mjs`
plant violations of each rule and require every one caught.

1. **Booleans** are a bare adjective or participle (`disabled`, `open`), saying what is, never what
   to do: no verb prefix (`show`, `hide`, `enable`, `allow`, `with`, `use`). `has<Part>` shows or
   leaves out a part the component draws, from a reviewed list; `default<X>` is an uncontrolled
   starting value; `can<X>` and `has<X>` state a listed fact (`Env.canDock`, `hasMore`); `is`/`should`
   appear only on members copied from a web standard. An optional boolean documents its `@default`,
   which is `false` unless the name is `has<Part>`, `default<X>`, or a listed exception.
2. **Handlers**: `on<Prop>Change(value)`, `onChange`, `onChangeEnd` and `onSelect` take the value;
   every other `on<X>` takes one named value or one `<X>Event` that has `timeStamp`, never an inline
   object; further context goes in a trailing `details` object.
   A text field passes `TextChangeEvent` after the value so a cell setter can still take it directly. All return `void` and are in the
   present tense. A callback's parameter is named for the value (`open`, not `isOpen`); no boolean
   parameter comes after the first, as a flag goes in an options object. `onSelect(value)` is one choice; `onSelectionChange(event)` is an editor's text selection.
3. **A callback the element waits on** is `<x>Action` (`scrollEdgeAction`, `loadMoreAction`): one
   parameter, returning `void | Promise<unknown>`. The suffix is reserved for such callbacks; the
   plural `actions` is a slot of buttons, not the suffix.
4. **Quantities**: a limit is `min<X>`/`max<X>`, never `<x>Min`; a duration in milliseconds ends in
   `Ms` (media time in seconds and `timeStamp` keep the web's names, and an epoch instant is not a
   duration); an angle in degrees ends in `Deg`; a length is in px; an event's number naming a place in a list ends in `Index`
   (`ReorderEvent.fromIndex`); how many is `count` or `<noun>Count`.
5. **String values** are kebab-case. Values copied from a standard (HTML, ARIA, CSS, SVG, Canvas, key
   names) and the types of a file format (`formatTypes`) stay as written; an error reason is the camelCase id of the lx error registry; a code is
   UPPER_SNAKE. A resource's `status` (a load, a stream, a connection, a sensor) takes the shared status words;
   a domain's own states (presence, delivery) are listed exceptions.
6. **Vocabularies**: sizes `xs`–`xl` and `full`; tones and widths from the shared lists; `kind` names
   only a data discriminant, never a prop or a parameter. Directions are `start`/`end`; a sequence
   moves `previous`/`next` (`PageTurnEvent`) and a stepper `increment`/`decrement` (`AdjustEvent`); a
   physical direction is a listed exception (`SwipeEvent.direction`).
7. **Words**: American English in names, values, public docs, messages, examples and comments, in
   every text file of View and Liuli (an editor shows doc comments on hover); CSS's `grey` stays only
   in the files that list CSS's named colors; acronyms are words (`Id`, `Url`, `Html`); the test id is `data-testid`; no abbreviations
   beyond min, max, ref, src, id, ms, the size scale, `ops` and `doc`, and the web's own `nav`, `params`
   and `info`; collections are `items`, `options`, `values`; one word per concept (`select`,
   not `choose`).
8. **Slots and functions**: `render<Part>(data)`, `format<X>`, `get<X>`; `label` and `<part>Label`
   are strings, or a function of what they describe returning one; `children` is the main slot;
   `<x>Content` and `<x>End` are slots typed as a child. A part the app supplies is a slot, and
   passing it is the switch: no `has<Part>` beside it. An exported constant value (a list, number or
   string: `DIGIT_KEYS`) is UPPER_SNAKE; a namespace of functions (`format`, `performance`) is
   camelCase.
9. **Liuli's shape**: each union a prop takes is exported as `<Component><Prop>`; every type a public
   prop names is exported, and internal state and context types are not; `initial<X>` names only a
   one-off target (`initialFocus`), a starting state being `default<X>`; one name keeps one default
   across Liuli unless the component's doc says "Unlike …"; a `?: never` arm of a union names a prop
   another arm has.

Exceptions no checker sees, with why:

- `PinchEvent` has `panX`/`panY` while `WheelInputEvent` has `deltaX`/`deltaY`: `delta*` is the web
  wheel event's field, and `pan*` is the gesture's own translation, beside its `scale`.
