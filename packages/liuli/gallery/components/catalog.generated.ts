// Generated from the doc file by scripts/generate.mjs; do not edit.

import type { ConfiguredPageName } from '@lingxia/logic';
import type { IconName } from '@liulidesign/core/Icon';

export interface GalleryEntry { name: string; page: ConfiguredPageName; category: string; summary: string; keywords: string[] }
export interface GalleryCategory { id: string; title: string; icon: IconName; description: string; page: ConfiguredPageName; count: number }

export const entries: GalleryEntry[] = [
  {
    "name": "Color",
    "page": "color",
    "category": "foundations",
    "summary": "The theme's color roles and what each is for",
    "keywords": []
  },
  {
    "name": "Typography",
    "page": "typography",
    "category": "foundations",
    "summary": "Six type sizes, their line heights and weights",
    "keywords": []
  },
  {
    "name": "Shape & spacing",
    "page": "shape-and-spacing",
    "category": "foundations",
    "summary": "Corner radii, control heights, spacing steps and focus shapes",
    "keywords": []
  },
  {
    "name": "Elevation",
    "page": "elevation",
    "category": "foundations",
    "summary": "Flat, resting, raised and modal surfaces",
    "keywords": []
  },
  {
    "name": "Liquid Glass",
    "page": "liquid-glass",
    "category": "foundations",
    "summary": "Glass for floating controls, toolbars and menus",
    "keywords": []
  },
  {
    "name": "Motion",
    "page": "motion",
    "category": "foundations",
    "summary": "How things enter, move and respond, and reduced motion",
    "keywords": []
  },
  {
    "name": "Gestures",
    "page": "gestures",
    "category": "foundations",
    "summary": "Taps, holds, swipes and pinch zoom on a surface, each with a control that does the same",
    "keywords": []
  },
  {
    "name": "Playground",
    "page": "playground",
    "category": "foundations",
    "summary": "Set a component's props and see it redrawn, with the code to copy",
    "keywords": []
  },
  {
    "name": "Button",
    "page": "button",
    "category": "actions",
    "summary": "Runs an action when pressed, with variants, sizes and a loading state",
    "keywords": [
      "button",
      "action",
      "submit",
      "cta",
      "primary",
      "destructive",
      "loading",
      "press",
      "tap"
    ]
  },
  {
    "name": "ToggleButton",
    "page": "toggle-button",
    "category": "actions",
    "summary": "A button that turns one option on or off and stays down while on",
    "keywords": [
      "toggle button",
      "toggle",
      "pressed",
      "filter",
      "chip",
      "on off",
      "option",
      "button"
    ]
  },
  {
    "name": "IconButton",
    "page": "icon-button",
    "category": "actions",
    "summary": "A button that shows only an icon, with a name that is always read",
    "keywords": [
      "icon button",
      "toolbar button",
      "action icon",
      "square button",
      "close button",
      "more button"
    ]
  },
  {
    "name": "ButtonGroup",
    "page": "button-group",
    "category": "actions",
    "summary": "Buttons that belong together, apart or joined edge to edge, as one keyboard stop",
    "keywords": [
      "button group",
      "toolbar",
      "action group",
      "attached buttons",
      "split actions",
      "button bar"
    ]
  },
  {
    "name": "CopyButton",
    "page": "copy-button",
    "category": "actions",
    "summary": "A button that puts text on the clipboard, for pasting in another app",
    "keywords": [
      "copy",
      "clipboard",
      "copy button",
      "copy to clipboard",
      "copy link",
      "share link",
      "paste"
    ]
  },
  {
    "name": "TextInput",
    "page": "text-input",
    "category": "inputs",
    "summary": "Single-line text field with label, help text, status and an optional clear button",
    "keywords": [
      "text input",
      "text field",
      "input",
      "textbox",
      "email",
      "password",
      "search",
      "form"
    ]
  },
  {
    "name": "TextArea",
    "page": "text-area",
    "category": "inputs",
    "summary": "Multi-line text field that grows with its text, with label, help text and status",
    "keywords": [
      "textarea",
      "text area",
      "multiline",
      "multi-line",
      "note",
      "comment",
      "reply",
      "message",
      "description",
      "form"
    ]
  },
  {
    "name": "DateInput",
    "page": "date-input",
    "category": "inputs",
    "summary": "A labeled date field that opens a month picker, with an optional time of day",
    "keywords": [
      "date input",
      "date time",
      "datetime",
      "reminder",
      "appointment",
      "date picker",
      "calendar",
      "day",
      "due date",
      "birthday",
      "form",
      "field"
    ]
  },
  {
    "name": "TimeInput",
    "page": "time-input",
    "category": "inputs",
    "summary": "A labeled time field that opens an hour and minute picker",
    "keywords": [
      "time input",
      "time picker",
      "clock",
      "hour",
      "minute",
      "reminder",
      "alarm",
      "form",
      "field"
    ]
  },
  {
    "name": "Slider",
    "page": "slider",
    "category": "inputs",
    "summary": "A value picked along a track, with its label and the value in words",
    "keywords": [
      "slider",
      "range",
      "scrubber",
      "volume",
      "seek",
      "position",
      "track",
      "thumb"
    ]
  },
  {
    "name": "Field",
    "page": "field",
    "category": "inputs",
    "summary": "Label, help text and validation status around one form control",
    "keywords": [
      "field",
      "form",
      "label",
      "help text",
      "error",
      "validation",
      "required"
    ]
  },
  {
    "name": "SearchField",
    "page": "search-field",
    "category": "inputs",
    "summary": "A field for searching what is on the page, with a clear button and a line that says what was found",
    "keywords": [
      "search",
      "search field",
      "search box",
      "filter",
      "find",
      "query",
      "magnifier",
      "query builder",
      "faceted search",
      "advanced search",
      "structured search"
    ]
  },
  {
    "name": "NumberInput",
    "page": "number-input",
    "category": "inputs",
    "summary": "A number typed or nudged by steps, kept between a minimum and a maximum",
    "keywords": [
      "number",
      "number input",
      "stepper",
      "quantity",
      "counter",
      "spinbutton",
      "amount",
      "numeric"
    ]
  },
  {
    "name": "Calendar",
    "page": "calendar",
    "category": "inputs",
    "summary": "A month of days in the page, to choose one day or a span",
    "keywords": [
      "calendar",
      "date picker",
      "date range",
      "month",
      "day picker",
      "range picker",
      "schedule"
    ]
  },
  {
    "name": "DateRangeInput",
    "page": "date-range-input",
    "category": "inputs",
    "summary": "A span of days in a form: a field that opens a calendar",
    "keywords": [
      "date range",
      "presets",
      "quick ranges",
      "last 7 days",
      "date range picker",
      "period",
      "stay",
      "from to",
      "range input",
      "calendar field"
    ]
  },
  {
    "name": "FormLayout",
    "page": "form-layout",
    "category": "inputs",
    "summary": "A form's fields at one rhythm: a column on a phone, two where there is room",
    "keywords": [
      "form",
      "form layout",
      "fields",
      "two column form",
      "form grid",
      "form actions"
    ]
  },
  {
    "name": "FileInput",
    "page": "file-input",
    "category": "inputs",
    "summary": "Files the user chose, and a way to choose more",
    "keywords": [
      "file",
      "upload",
      "attachment",
      "picker",
      "document",
      "dropzone",
      "browse"
    ]
  },
  {
    "name": "Composer",
    "page": "composer",
    "category": "inputs",
    "summary": "Where a message is written and sent",
    "keywords": [
      "composer",
      "message input",
      "chat input",
      "reply",
      "send",
      "comment box",
      "slash command",
      "mention",
      "prompt"
    ]
  },
  {
    "name": "ListInput",
    "page": "list-input",
    "category": "inputs",
    "summary": "A field of rows the user adds and removes",
    "keywords": [
      "list",
      "repeat",
      "rows",
      "add",
      "remove",
      "array",
      "multiple",
      "field"
    ]
  },
  {
    "name": "InputGroup",
    "page": "input-group",
    "category": "inputs",
    "summary": "A field joined edge to edge with fixed text, a select or a button, as one control",
    "keywords": [
      "input group",
      "input addon",
      "prefix",
      "suffix",
      "unit",
      "currency",
      "joined field",
      "attached input",
      "field with button"
    ]
  },
  {
    "name": "Tokenizer",
    "page": "tokenizer",
    "category": "inputs",
    "summary": "Typed entries that become tokens",
    "keywords": [
      "tokenizer",
      "tags",
      "chips",
      "token input",
      "recipients",
      "emails",
      "keywords",
      "free text",
      "multiple"
    ]
  },
  {
    "name": "Checkbox",
    "page": "checkbox",
    "category": "selection",
    "summary": "One on/off choice with a label, help text and status",
    "keywords": [
      "checkbox",
      "check",
      "tick",
      "opt in",
      "agree",
      "terms",
      "toggle",
      "boolean"
    ]
  },
  {
    "name": "RadioGroup",
    "page": "radio-group",
    "category": "selection",
    "summary": "One choice from a short list, every option in view",
    "keywords": [
      "radio",
      "radio group",
      "radio button",
      "option",
      "choice",
      "plan",
      "pick one",
      "single select"
    ]
  },
  {
    "name": "Switch",
    "page": "switch",
    "category": "selection",
    "summary": "A setting that turns on or off the moment it flips",
    "keywords": [
      "switch",
      "toggle",
      "on off",
      "setting",
      "preference",
      "enable",
      "disable"
    ]
  },
  {
    "name": "Select",
    "page": "select",
    "category": "selection",
    "summary": "One choice from a list that opens on demand",
    "keywords": [
      "select",
      "dropdown",
      "picker",
      "combo box",
      "choose",
      "options",
      "menu",
      "single select"
    ]
  },
  {
    "name": "SegmentedControl",
    "page": "segmented-control",
    "category": "selection",
    "summary": "One value from a few, as a row of segments with a thumb on the chosen one",
    "keywords": [
      "segmented control",
      "segments",
      "radio",
      "choice",
      "switcher",
      "units",
      "mode",
      "picker"
    ]
  },
  {
    "name": "Combobox",
    "page": "combobox",
    "category": "selection",
    "summary": "One choice from a long list, found by typing: in the field itself with a keyboard, in a sheet with a finger",
    "keywords": [
      "combobox",
      "autocomplete",
      "typeahead",
      "searchable select",
      "picker",
      "filter",
      "search select",
      "lookup"
    ]
  },
  {
    "name": "CheckboxList",
    "page": "checkbox-list",
    "category": "selection",
    "summary": "Several on/off choices under one question, any number of which can be chosen",
    "keywords": [
      "checkbox list",
      "checkbox group",
      "multiple choice",
      "multi select",
      "options",
      "checklist"
    ]
  },
  {
    "name": "Token",
    "page": "token",
    "category": "selection",
    "summary": "One chosen thing as a pill",
    "keywords": [
      "token",
      "chip",
      "tag",
      "pill",
      "filter",
      "recipient",
      "removable"
    ]
  },
  {
    "name": "MultiSelect",
    "page": "multi-select",
    "category": "selection",
    "summary": "Several choices from a list, shown as tokens",
    "keywords": [
      "multi select",
      "multiselect",
      "tokenizer",
      "tags",
      "chips",
      "multiple",
      "picker"
    ]
  },
  {
    "name": "TransferList",
    "page": "transfer-list",
    "category": "selection",
    "summary": "Two lists, available and chosen, with checked items moved between them",
    "keywords": [
      "transfer list",
      "dual list",
      "shuttle",
      "picklist",
      "move items",
      "assign",
      "members",
      "columns"
    ]
  },
  {
    "name": "Tabs",
    "page": "tabs",
    "category": "navigation",
    "summary": "A row of tabs over one panel",
    "keywords": [
      "tabs",
      "tab bar",
      "switcher",
      "sections",
      "pages",
      "panels"
    ]
  },
  {
    "name": "NavList",
    "page": "nav-list",
    "category": "navigation",
    "summary": "A sidebar's list of places, in sections that open and close, with the current one marked",
    "keywords": [
      "nav list",
      "navigation list",
      "sidebar",
      "side bar",
      "source list",
      "outline",
      "menu",
      "table of contents",
      "tree"
    ]
  },
  {
    "name": "Breadcrumb",
    "page": "breadcrumb",
    "category": "navigation",
    "summary": "Where a page sits: the levels above it, each a way back up",
    "keywords": [
      "breadcrumb",
      "breadcrumbs",
      "path",
      "trail",
      "hierarchy",
      "location",
      "back"
    ]
  },
  {
    "name": "Pagination",
    "page": "pagination",
    "category": "navigation",
    "summary": "Moves through a long set a page at a time",
    "keywords": [
      "pagination",
      "pager",
      "pages",
      "page numbers",
      "next page",
      "previous page",
      "paging"
    ]
  },
  {
    "name": "Stepper",
    "page": "stepper",
    "category": "navigation",
    "summary": "Where someone is in a task with a known number of steps",
    "keywords": [
      "stepper",
      "steps",
      "wizard",
      "progress steps",
      "multi-step",
      "checkout",
      "onboarding"
    ]
  },
  {
    "name": "Link",
    "page": "link",
    "category": "navigation",
    "summary": "A link among the words of a sentence",
    "keywords": [
      "link",
      "anchor",
      "hyperlink",
      "inline",
      "text"
    ]
  },
  {
    "name": "PageControl",
    "page": "page-control",
    "category": "navigation",
    "summary": "Dots for which page of a few is in view",
    "keywords": [
      "page control",
      "dots",
      "pager",
      "indicator",
      "carousel",
      "pagination"
    ]
  },
  {
    "name": "TreeList",
    "page": "tree-list",
    "category": "navigation",
    "summary": "Things inside things, opened in place",
    "keywords": [
      "tree",
      "tree view",
      "outline",
      "folders",
      "hierarchy",
      "nested",
      "file tree"
    ]
  },
  {
    "name": "TopBar",
    "page": "top-bar",
    "category": "navigation",
    "summary": "A page's own header row: a way back, its title, a control at the middle, its actions at the end",
    "keywords": [
      "top bar",
      "header",
      "navigation bar",
      "toolbar",
      "app bar",
      "page title",
      "actions"
    ]
  },
  {
    "name": "Outline",
    "page": "outline",
    "category": "navigation",
    "summary": "A page's headings as a contents list that moves the reader and shows each section's progress",
    "keywords": [
      "outline",
      "table of contents",
      "toc",
      "contents",
      "headings",
      "on this page",
      "sections",
      "progress"
    ]
  },
  {
    "name": "Badge",
    "page": "badge",
    "category": "feedback",
    "summary": "A short status or category label in a tinted pill",
    "keywords": [
      "badge",
      "tag",
      "label",
      "pill",
      "chip",
      "status",
      "lozenge",
      "tone",
      "hue",
      "category",
      "color"
    ]
  },
  {
    "name": "Progress",
    "page": "progress",
    "category": "feedback",
    "summary": "How much of a task is done, as a bar or a ring, or a spinner while the amount is unknown",
    "keywords": [
      "progress",
      "progressbar",
      "progress bar",
      "ring",
      "circular",
      "radial",
      "loading",
      "spinner",
      "busy",
      "upload",
      "download",
      "meter",
      "indeterminate"
    ]
  },
  {
    "name": "Banner",
    "page": "banner",
    "category": "feedback",
    "summary": "A message in the page about the page or the account, that stays until resolved",
    "keywords": [
      "banner",
      "alert",
      "callout",
      "notice",
      "message",
      "status",
      "warning",
      "error",
      "inline"
    ]
  },
  {
    "name": "EmptyState",
    "page": "empty-state",
    "category": "feedback",
    "summary": "What a page or list shows when it has nothing in it yet, and the way forward",
    "keywords": [
      "empty state",
      "empty",
      "blank slate",
      "no results",
      "nothing here",
      "zero state",
      "first run",
      "placeholder"
    ]
  },
  {
    "name": "Skeleton",
    "page": "skeleton",
    "category": "feedback",
    "summary": "Quiet shapes that stand in for content while it loads",
    "keywords": [
      "skeleton",
      "placeholder",
      "loading",
      "shimmer",
      "ghost",
      "content loader",
      "busy"
    ]
  },
  {
    "name": "Toast",
    "page": "toast",
    "category": "feedback",
    "summary": "A short message about something that just happened, over the bottom of the screen",
    "keywords": [
      "toast",
      "snackbar",
      "notification",
      "undo",
      "message",
      "confirmation",
      "feedback",
      "status"
    ]
  },
  {
    "name": "StatusDot",
    "page": "status-dot",
    "category": "feedback",
    "summary": "How something stands, as a dot and a word",
    "keywords": [
      "status",
      "dot",
      "indicator",
      "presence",
      "state",
      "health"
    ]
  },
  {
    "name": "Dialog",
    "page": "dialog",
    "category": "overlays",
    "summary": "A modal panel: centered, on a side edge, or a sheet on the bottom edge",
    "keywords": [
      "dialog",
      "infinite scroll",
      "virtualized list",
      "modal",
      "confirm",
      "alert",
      "popup",
      "overlay",
      "prompt",
      "drawer",
      "side sheet",
      "side panel",
      "slide over",
      "off-canvas",
      "bottom sheet",
      "sheet",
      "detents"
    ]
  },
  {
    "name": "Menu",
    "page": "menu",
    "category": "overlays",
    "summary": "A short menu of actions, opened from a trigger or asked for on a thing",
    "keywords": [
      "menu",
      "dropdown",
      "dropdown menu",
      "more",
      "overflow",
      "kebab",
      "actions",
      "popover",
      "context menu",
      "right click",
      "secondary click",
      "long press"
    ]
  },
  {
    "name": "Tooltip",
    "page": "tooltip",
    "category": "overlays",
    "summary": "A short hint naming its trigger, shown on hover, focus or a long press",
    "keywords": [
      "tooltip",
      "hint",
      "hover",
      "label",
      "icon button",
      "title"
    ]
  },
  {
    "name": "InfoTip",
    "page": "info-tip",
    "category": "overlays",
    "summary": "An info button that opens a short note about what is beside it",
    "keywords": [
      "infotip",
      "toggletip",
      "tooltip",
      "info",
      "help",
      "hint",
      "explain",
      "popover",
      "note"
    ]
  },
  {
    "name": "ActionSheet",
    "page": "action-sheet",
    "category": "overlays",
    "summary": "A short list of actions about one thing, with Cancel apart from them",
    "keywords": [
      "action sheet",
      "actions",
      "choice",
      "sheet",
      "menu",
      "modal",
      "overlay",
      "destructive"
    ]
  },
  {
    "name": "Popover",
    "page": "popover",
    "category": "overlays",
    "summary": "A panel of content beside its trigger, opened by a press or shown on interest",
    "keywords": [
      "popover",
      "popup",
      "panel",
      "flyout",
      "options",
      "share",
      "overlay",
      "anchored",
      "hover card",
      "preview",
      "peek",
      "profile card",
      "definition"
    ]
  },
  {
    "name": "CommandPalette",
    "page": "command-palette",
    "category": "overlays",
    "summary": "Type to find a command or a place, and run it",
    "keywords": [
      "command palette",
      "command menu",
      "quick open",
      "search",
      "launcher",
      "spotlight"
    ]
  },
  {
    "name": "Tour",
    "page": "tour",
    "category": "overlays",
    "summary": "A few callouts, one at a time, each pointing at something",
    "keywords": [
      "tour",
      "onboarding",
      "walkthrough",
      "coach mark",
      "guide",
      "callout",
      "spotlight"
    ]
  },
  {
    "name": "Card",
    "page": "card",
    "category": "content",
    "summary": "A surface that groups related content, or one pressable choice",
    "keywords": [
      "card",
      "panel",
      "tile",
      "surface",
      "container",
      "box",
      "clickable card",
      "option card",
      "choice"
    ]
  },
  {
    "name": "Item",
    "page": "item",
    "category": "content",
    "summary": "One row of a list: a label, a second line, and content at either end",
    "keywords": [
      "item",
      "row",
      "list",
      "cell",
      "list item",
      "settings row",
      "table row",
      "navigation row"
    ]
  },
  {
    "name": "Details",
    "page": "details",
    "category": "content",
    "summary": "A summary row that shows and hides the content under it",
    "keywords": [
      "details",
      "disclosure",
      "accordion",
      "expand",
      "collapse",
      "faq",
      "show more",
      "summary"
    ]
  },
  {
    "name": "Avatar",
    "page": "avatar",
    "category": "content",
    "summary": "A person or team as a circle: their picture, or their initials",
    "keywords": [
      "avatar",
      "profile picture",
      "photo",
      "initials",
      "user",
      "person",
      "member",
      "facepile"
    ]
  },
  {
    "name": "Icon",
    "page": "icon",
    "category": "content",
    "summary": "An icon by what it means, from a set an app or theme can replace",
    "keywords": [
      "icon",
      "glyph",
      "symbol",
      "pictogram",
      "lucide",
      "icon set",
      "vector"
    ]
  },
  {
    "name": "Table",
    "page": "table",
    "category": "content",
    "summary": "Records in rows and fields in columns, under headings that stay in view",
    "keywords": [
      "table",
      "data table",
      "grid",
      "rows",
      "columns",
      "records",
      "spreadsheet",
      "data display"
    ]
  },
  {
    "name": "Markdown",
    "page": "markdown",
    "category": "content",
    "summary": "Markdown text drawn as Liuli type: a message, a note, a help page",
    "keywords": [
      "markdown",
      "rich text",
      "prose",
      "formatted text",
      "viewer",
      "message",
      "article",
      "help text"
    ]
  },
  {
    "name": "MetadataList",
    "page": "metadata-list",
    "category": "content",
    "summary": "What is known about one thing, as labels and their values",
    "keywords": [
      "metadata",
      "key value",
      "details",
      "description list",
      "properties",
      "facts",
      "definition list"
    ]
  },
  {
    "name": "Section",
    "page": "section",
    "category": "content",
    "summary": "A titled part of a page: a heading, then its content",
    "keywords": [
      "section",
      "heading",
      "group",
      "page section",
      "header",
      "titled block"
    ]
  },
  {
    "name": "Divider",
    "page": "divider",
    "category": "content",
    "summary": "A hairline between two things that belong apart",
    "keywords": [
      "divider",
      "separator",
      "rule",
      "line",
      "hairline",
      "hr"
    ]
  },
  {
    "name": "Kbd",
    "page": "kbd",
    "category": "content",
    "summary": "A keyboard shortcut, drawn as key caps",
    "keywords": [
      "kbd",
      "keyboard",
      "shortcut",
      "key",
      "hotkey",
      "accelerator"
    ]
  },
  {
    "name": "Timer",
    "page": "timer",
    "category": "content",
    "summary": "A length of time in steady digits",
    "keywords": [
      "timer",
      "countdown",
      "stopwatch",
      "duration",
      "elapsed",
      "clock"
    ]
  },
  {
    "name": "Code",
    "page": "code",
    "category": "content",
    "summary": "Code as it was written, in a sentence or as a block",
    "keywords": [
      "code",
      "code block",
      "snippet",
      "monospace",
      "pre",
      "terminal",
      "command"
    ]
  },
  {
    "name": "Timestamp",
    "page": "timestamp",
    "category": "content",
    "summary": "When something happened, in the words people use",
    "keywords": [
      "timestamp",
      "time",
      "date",
      "relative time",
      "ago",
      "when"
    ]
  },
  {
    "name": "MessageBubble",
    "page": "message-bubble",
    "category": "content",
    "summary": "One message of a conversation",
    "keywords": [
      "message",
      "bubble",
      "chat",
      "conversation",
      "comment",
      "reply",
      "reasoning",
      "thinking",
      "assistant",
      "tool",
      "tool call",
      "step",
      "approval",
      "agent"
    ]
  },
  {
    "name": "ListDetail",
    "page": "list-detail",
    "category": "content",
    "summary": "A list and the detail of the row chosen in it: side by side on a wide screen, one over the other on a phone",
    "keywords": [
      "list detail",
      "master detail",
      "two pane",
      "split view",
      "sidebar layout",
      "workspace",
      "adaptive",
      "foldable"
    ]
  },
  {
    "name": "Split",
    "page": "split",
    "category": "content",
    "summary": "The main content and a companion beside it: side by side on a wide screen, one above the other on a half-open fold, stacked or in a sheet on a phone",
    "keywords": [
      "split",
      "companion pane",
      "supporting pane",
      "aside",
      "tabletop",
      "foldable",
      "bottom sheet",
      "adaptive"
    ]
  },
  {
    "name": "Schedule",
    "page": "schedule",
    "category": "content",
    "summary": "A day, a week or a month of events, placed by their time",
    "keywords": [
      "schedule",
      "calendar",
      "agenda",
      "events",
      "week view",
      "day view",
      "month view",
      "timetable",
      "bookings"
    ]
  },
  {
    "name": "QRCode",
    "page": "qrcode",
    "category": "content",
    "summary": "A code a phone camera reads",
    "keywords": [
      "qr",
      "qr code",
      "barcode",
      "scan",
      "share",
      "pair",
      "join",
      "logo"
    ]
  },
  {
    "name": "OverflowList",
    "page": "overflow-list",
    "category": "content",
    "summary": "A line of items that keeps to one row, folding what does not fit into one element",
    "keywords": [
      "overflow list",
      "overflow",
      "more menu",
      "collapse",
      "plus n",
      "truncate list",
      "priority plus",
      "toolbar overflow",
      "tags"
    ]
  },
  {
    "name": "Citation",
    "page": "citation",
    "category": "content",
    "summary": "Where an answer's claims come from",
    "keywords": [
      "citation",
      "source",
      "reference",
      "footnote",
      "grounding",
      "cite",
      "assistant",
      "answer",
      "link"
    ]
  },
  {
    "name": "JumpToLatest",
    "page": "jump-to-latest",
    "category": "content",
    "summary": "Back to the newest message",
    "keywords": [
      "scroll to bottom",
      "jump to latest",
      "follow latest",
      "new messages",
      "conversation",
      "chat",
      "log",
      "follow",
      "streaming",
      "unread"
    ]
  },
  {
    "name": "LogStream",
    "page": "log-stream",
    "category": "content",
    "summary": "A live log that follows new lines, filters by level and searches",
    "keywords": [
      "log",
      "logs",
      "console",
      "terminal output",
      "build output",
      "tail",
      "follow",
      "ansi",
      "stream"
    ]
  },
  {
    "name": "CommentThread",
    "page": "comment-thread",
    "category": "content",
    "summary": "A discussion on one thing, its replies, and resolving it",
    "keywords": [
      "comments",
      "thread",
      "reply",
      "resolve",
      "annotation",
      "pin",
      "feedback",
      "review",
      "discussion"
    ]
  },
  {
    "name": "Stat",
    "page": "stat",
    "category": "charts",
    "summary": "One figure with its label, how it changed, and an optional small chart",
    "keywords": [
      "stat",
      "statistic",
      "metric",
      "kpi",
      "figure",
      "number",
      "delta",
      "change",
      "trend",
      "dashboard",
      "tile"
    ]
  },
  {
    "name": "Sparkline",
    "page": "sparkline",
    "category": "charts",
    "summary": "A small chart without axes: the shape of a series as a line, an area or bars",
    "keywords": [
      "sparkline",
      "trend",
      "mini chart",
      "inline chart",
      "line",
      "area",
      "bar",
      "series",
      "history"
    ]
  },
  {
    "name": "BarChart",
    "page": "bar-chart",
    "category": "charts",
    "summary": "Amounts by category, as bars on a zero line, with selection and grouped series",
    "keywords": [
      "bar chart",
      "column chart",
      "bars",
      "histogram",
      "categories",
      "compare",
      "grouped bars",
      "chart",
      "graph",
      "combo chart",
      "combination chart",
      "bar and line",
      "dual axis",
      "two axes",
      "pareto"
    ]
  },
  {
    "name": "LineChart",
    "page": "line-chart",
    "category": "charts",
    "summary": "A number over time, as a line that fits its data or an area from zero, for up to five series",
    "keywords": [
      "line chart",
      "area chart",
      "trend",
      "time series",
      "series",
      "history",
      "chart",
      "graph"
    ]
  },
  {
    "name": "PieChart",
    "page": "pie-chart",
    "category": "charts",
    "summary": "Parts of one whole, as a ring or a solid pie, listed with their amounts in a legend that selects",
    "keywords": [
      "pie chart",
      "donut",
      "doughnut",
      "ring",
      "share",
      "proportion",
      "parts of a whole",
      "chart",
      "graph"
    ]
  },
  {
    "name": "Chart",
    "page": "chart",
    "category": "charts",
    "summary": "The frame every chart sits in: heading, plot, legend, readout and the loading, empty and error states",
    "keywords": [
      "chart",
      "frame",
      "legend",
      "readout",
      "plot",
      "graph",
      "data visualization",
      "empty",
      "loading"
    ]
  },
  {
    "name": "RadarChart",
    "page": "radar-chart",
    "category": "charts",
    "summary": "Several measures of one thing, or a few things compared, as shapes on a web",
    "keywords": [
      "radar chart",
      "spider chart",
      "web chart",
      "star chart",
      "skills",
      "scores",
      "profile",
      "compare",
      "chart",
      "graph"
    ]
  },
  {
    "name": "Heatmap",
    "page": "heatmap",
    "category": "charts",
    "summary": "A number for each pair of two categories, or for each day, as shaded cells",
    "keywords": [
      "heatmap",
      "heat map",
      "matrix",
      "calendar heatmap",
      "contributions",
      "activity",
      "density",
      "chart",
      "graph"
    ]
  },
  {
    "name": "ScatterChart",
    "page": "scatter-chart",
    "category": "charts",
    "summary": "Points placed by two numbers, to show how one goes with the other",
    "keywords": [
      "scatter chart",
      "scatter plot",
      "bubble chart",
      "xy chart",
      "correlation",
      "distribution",
      "points",
      "chart",
      "graph"
    ]
  },
  {
    "name": "CandlestickChart",
    "page": "candlestick-chart",
    "category": "charts",
    "summary": "Prices over time as candles: open, high, low and close",
    "keywords": [
      "candlestick chart",
      "ohlc",
      "stock chart",
      "price chart",
      "k line",
      "finance",
      "trading",
      "chart",
      "graph"
    ]
  },
  {
    "name": "SankeyChart",
    "page": "sankey-chart",
    "category": "charts",
    "summary": "Amounts flowing between stages, each flow a band as wide as its amount",
    "keywords": [
      "sankey chart",
      "sankey",
      "flow chart",
      "flows",
      "funnel",
      "budget",
      "alluvial",
      "chart",
      "graph"
    ]
  },
  {
    "name": "FunnelChart",
    "page": "funnel-chart",
    "category": "charts",
    "summary": "Stages that narrow in order, with the share kept from one to the next",
    "keywords": [
      "funnel chart",
      "funnel",
      "conversion",
      "pipeline",
      "stages",
      "drop-off",
      "chart",
      "graph"
    ]
  },
  {
    "name": "WaterfallChart",
    "page": "waterfall-chart",
    "category": "charts",
    "summary": "A starting amount, the changes that move it, and the totals they reach",
    "keywords": [
      "waterfall chart",
      "bridge chart",
      "profit and loss",
      "breakdown",
      "running total",
      "variance",
      "chart",
      "graph"
    ]
  },
  {
    "name": "GaugeChart",
    "page": "gauge-chart",
    "category": "charts",
    "summary": "How far a measure has come against its scale: a dial, rings or bullet bars",
    "keywords": [
      "gauge chart",
      "gauge",
      "dial",
      "meter",
      "progress ring",
      "activity rings",
      "bullet chart",
      "target",
      "kpi",
      "chart"
    ]
  },
  {
    "name": "BoxplotChart",
    "page": "boxplot-chart",
    "category": "charts",
    "summary": "How values spread within each group: median, middle half, range and outliers",
    "keywords": [
      "box plot",
      "boxplot",
      "box and whisker",
      "distribution",
      "quartiles",
      "median",
      "outliers",
      "latency",
      "chart"
    ]
  },
  {
    "name": "TreemapChart",
    "page": "treemap-chart",
    "category": "charts",
    "summary": "Parts of a whole as tiles, each as large as its amount, in groups",
    "keywords": [
      "treemap",
      "tree map",
      "storage",
      "budget",
      "hierarchy",
      "part of whole",
      "chart"
    ]
  },
  {
    "name": "ChartOverview",
    "page": "chart-overview",
    "category": "charts",
    "summary": "A whole series small, with a range that sets the part a chart shows",
    "keywords": [
      "overview",
      "zoom",
      "pan",
      "brush",
      "range",
      "navigator",
      "time series",
      "window",
      "scroll chart"
    ]
  },
  {
    "name": "VideoPlayer",
    "page": "video-player",
    "category": "media",
    "summary": "A video with its controls, over the picture or under it, and full screen",
    "keywords": [
      "video",
      "player",
      "movie",
      "stream",
      "hls",
      "media",
      "playback",
      "fullscreen",
      "controls",
      "scrubber",
      "captions",
      "subtitles"
    ]
  },
  {
    "name": "Carousel",
    "page": "carousel",
    "category": "media",
    "summary": "A few pages to swipe through, one at a time",
    "keywords": [
      "carousel",
      "slider",
      "slideshow",
      "gallery",
      "pager",
      "swipe",
      "onboarding"
    ]
  },
  {
    "name": "Thumbnail",
    "page": "thumbnail",
    "category": "media",
    "summary": "A small picture that stands for a bigger one",
    "keywords": [
      "thumbnail",
      "image",
      "picture",
      "photo",
      "preview",
      "tile"
    ]
  },
  {
    "name": "Lightbox",
    "page": "lightbox",
    "category": "media",
    "summary": "Pictures and videos one at a time, over the whole screen",
    "keywords": [
      "lightbox",
      "image viewer",
      "gallery",
      "photo",
      "video",
      "fullscreen",
      "zoom",
      "pinch",
      "preview"
    ]
  },
  {
    "name": "WebView",
    "page": "web-view",
    "category": "media",
    "summary": "An embedded web page, inline or expanded into a 70% sheet or full screen without reloading",
    "keywords": [
      "webview",
      "iframe",
      "html",
      "embed",
      "map",
      "picker",
      "sheet",
      "web"
    ]
  },
  {
    "name": "AudioPlayer",
    "page": "audio-player",
    "category": "media",
    "summary": "Draws an lx.audio player: artwork, the scrubber, the transport, speed, repeat, chapters and the list",
    "keywords": [
      "audio",
      "player",
      "podcast",
      "music",
      "voice message",
      "now playing",
      "chapters",
      "queue",
      "scrubber",
      "lx.audio"
    ]
  },
  {
    "name": "JinshuView",
    "page": "jinshu-view",
    "category": "documents",
    "summary": "A Jinshu document, read: text, media, tables and custom blocks, with resume and reading observations",
    "keywords": [
      "document",
      "reader",
      "rich text",
      "article",
      "lesson",
      "course",
      "blocks",
      "markdown",
      "viewer",
      "jinshu"
    ]
  },
  {
    "name": "JinshuEditor",
    "page": "jinshu-editor",
    "category": "documents",
    "summary": "A Jinshu document, edited block by block, with history, saving, and a review of what an agent changed or asks",
    "keywords": [
      "editor",
      "document editor",
      "rich text",
      "block editor",
      "wysiwyg",
      "review",
      "suggestions",
      "track changes",
      "jinshu"
    ]
  },
  {
    "name": "JinshuDiff",
    "page": "jinshu-diff",
    "category": "documents",
    "summary": "What changed between two versions of a Jinshu document, block by block, with words struck and inserted",
    "keywords": [
      "diff",
      "compare",
      "changes",
      "revision",
      "version history",
      "track changes",
      "redline",
      "jinshu"
    ]
  },
  {
    "name": "HuapingView",
    "page": "huaping-view",
    "category": "documents",
    "summary": "A hand-drawn whiteboard drawing, read: pan, zoom, fit and links",
    "keywords": [
      "whiteboard",
      "drawing",
      "sketch",
      "diagram",
      "canvas",
      "flowchart",
      "hand-drawn",
      "arrows",
      "viewer",
      "huaping"
    ]
  },
  {
    "name": "HuapingEditor",
    "page": "huaping-editor",
    "category": "documents",
    "summary": "A hand-drawn whiteboard, edited: shapes, arrows, notes, pen, text and pictures, with an agent's suggestions to review",
    "keywords": [
      "whiteboard",
      "drawing",
      "sketch",
      "diagram",
      "editor",
      "canvas",
      "pen",
      "arrows",
      "flowchart",
      "hand-drawn",
      "sticky note",
      "huaping"
    ]
  },
  {
    "name": "Sign in",
    "page": "sign-in",
    "category": "patterns",
    "summary": "A sign-in form that validates and reports errors",
    "keywords": []
  },
  {
    "name": "Settings",
    "page": "settings",
    "category": "patterns",
    "summary": "A settings screen of rows, switches and a confirmation",
    "keywords": []
  },
  {
    "name": "Uploads",
    "page": "uploads",
    "category": "patterns",
    "summary": "Long-running work with progress, failure and retry",
    "keywords": []
  },
  {
    "name": "List & detail",
    "page": "list-and-detail",
    "category": "patterns",
    "summary": "A list of records beside the open one: two panes on a wide screen, one at a time on a phone",
    "keywords": []
  },
  {
    "name": "Dashboard",
    "page": "dashboard",
    "category": "patterns",
    "summary": "A period's figures, their charts and a table, laid out for a phone and for a desk",
    "keywords": []
  },
  {
    "name": "Conversation",
    "page": "conversation",
    "category": "patterns",
    "summary": "Messages in runs with day breaks, one that failed with a way to send it again, and a composer that keeps the newest in view",
    "keywords": []
  }
];

export const galleryCategories: GalleryCategory[] = [
  {
    "id": "foundations",
    "title": "Foundations",
    "icon": "palette",
    "description": "Color, type, shape and motion",
    "page": "category-foundations",
    "count": 8
  },
  {
    "id": "actions",
    "title": "Actions",
    "icon": "click",
    "description": "Buttons and toggles",
    "page": "category-actions",
    "count": 5
  },
  {
    "id": "inputs",
    "title": "Inputs",
    "icon": "text-input",
    "description": "Text, dates and amounts",
    "page": "category-inputs",
    "count": 16
  },
  {
    "id": "selection",
    "title": "Selection",
    "icon": "checklist",
    "description": "One, several, on or off",
    "page": "category-selection",
    "count": 10
  },
  {
    "id": "navigation",
    "title": "Navigation",
    "icon": "compass",
    "description": "Tabs, steps and pages",
    "page": "category-navigation",
    "count": 10
  },
  {
    "id": "feedback",
    "title": "Feedback",
    "icon": "notifications",
    "description": "Status and progress",
    "page": "category-feedback",
    "count": 7
  },
  {
    "id": "overlays",
    "title": "Overlays",
    "icon": "layers",
    "description": "Dialogs, sheets and menus",
    "page": "category-overlays",
    "count": 8
  },
  {
    "id": "content",
    "title": "Content",
    "icon": "rows",
    "description": "Cards, rows and tables",
    "page": "category-content",
    "count": 24
  },
  {
    "id": "charts",
    "title": "Charts",
    "icon": "chart",
    "description": "Figures and small charts",
    "page": "category-charts",
    "count": 17
  },
  {
    "id": "media",
    "title": "Media and embeds",
    "icon": "play",
    "description": "Pictures, video, audio and web pages",
    "page": "category-media",
    "count": 6
  },
  {
    "id": "documents",
    "title": "Documents",
    "icon": "document",
    "description": "Read, edit and compare",
    "page": "category-documents",
    "count": 5
  },
  {
    "id": "patterns",
    "title": "Patterns",
    "icon": "template",
    "description": "Whole screens, put together",
    "page": "category-patterns",
    "count": 6
  }
];

export const version = "0.2.0";
export const packageStatus: 'preview' | 'stable' = "preview";
