// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ActionSheet } from '@liulidesign/core/ActionSheet';
import { Avatar } from '@liulidesign/core/Avatar';
import { Badge } from '@liulidesign/core/Badge';
import { Banner } from '@liulidesign/core/Banner';
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { Calendar } from '@liulidesign/core/Calendar';
import { Card } from '@liulidesign/core/Card';
import { Carousel } from '@liulidesign/core/Carousel';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { CheckboxList } from '@liulidesign/core/CheckboxList';
import { CodeBlock } from '@liulidesign/core/Code';
import { Combobox } from '@liulidesign/core/Combobox';
import { CommandPalette } from '@liulidesign/core/CommandPalette';
import { Composer } from '@liulidesign/core/Composer';
import { CopyButton } from '@liulidesign/core/CopyButton';
import { DateInput } from '@liulidesign/core/DateInput';
import { DateRangeInput } from '@liulidesign/core/DateRangeInput';
import { Details } from '@liulidesign/core/Details';
import { Dialog } from '@liulidesign/core/Dialog';
import { Divider } from '@liulidesign/core/Divider';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Field } from '@liulidesign/core/Field';
import { FileInput } from '@liulidesign/core/FileInput';
import { FormLayout } from '@liulidesign/core/FormLayout';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { InfoTip } from '@liulidesign/core/InfoTip';
import { InputGroup } from '@liulidesign/core/InputGroup';
import { Item } from '@liulidesign/core/Item';
import { Kbd } from '@liulidesign/core/Kbd';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { ListInput } from '@liulidesign/core/ListInput';
import { Markdown } from '@liulidesign/core/Markdown';
import { Menu } from '@liulidesign/core/Menu';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { MultiSelect } from '@liulidesign/core/MultiSelect';
import { NavList } from '@liulidesign/core/NavList';
import { NumberInput } from '@liulidesign/core/NumberInput';
import { OverflowList } from '@liulidesign/core/OverflowList';
import { PageControl } from '@liulidesign/core/PageControl';
import { Pagination } from '@liulidesign/core/Pagination';
import { Popover } from '@liulidesign/core/Popover';
import { Progress } from '@liulidesign/core/Progress';
import { QRCode } from '@liulidesign/core/QRCode';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { SearchField } from '@liulidesign/core/SearchField';
import { Section } from '@liulidesign/core/Section';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Select } from '@liulidesign/core/Select';
import { Skeleton } from '@liulidesign/core/Skeleton';
import { Slider } from '@liulidesign/core/Slider';
import { StatusDot } from '@liulidesign/core/StatusDot';
import { Stepper } from '@liulidesign/core/Stepper';
import { Switch } from '@liulidesign/core/Switch';
import { Table } from '@liulidesign/core/Table';
import { Tabs } from '@liulidesign/core/Tabs';
import { TextArea } from '@liulidesign/core/TextArea';
import { TextInput } from '@liulidesign/core/TextInput';
import { Thumbnail } from '@liulidesign/core/Thumbnail';
import { TimeInput } from '@liulidesign/core/TimeInput';
import { Timer } from '@liulidesign/core/Timer';
import { Timestamp } from '@liulidesign/core/Timestamp';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { Token } from '@liulidesign/core/Token';
import { Tokenizer } from '@liulidesign/core/Tokenizer';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { TreeList } from '@liulidesign/core/TreeList';
import { playground as ActionSheetFixture } from '../../core/src/ActionSheet/ActionSheet.examples';
import { playground as BreadcrumbFixture } from '../../core/src/Breadcrumb/Breadcrumb.examples';
import { playground as ButtonGroupFixture } from '../../core/src/ButtonGroup/ButtonGroup.examples';
import { playground as CardFixture } from '../../core/src/Card/Card.examples';
import { playground as CarouselFixture } from '../../core/src/Carousel/Carousel.examples';
import { playground as CheckboxListFixture } from '../../core/src/CheckboxList/CheckboxList.examples';
import { playground as ComboboxFixture } from '../../core/src/Combobox/Combobox.examples';
import { playground as CommandPaletteFixture } from '../../core/src/CommandPalette/CommandPalette.examples';
import { playground as ComposerFixture } from '../../core/src/Composer/Composer.examples';
import { playground as CopyButtonFixture } from '../../core/src/CopyButton/CopyButton.examples';
import { playground as DateRangeInputFixture } from '../../core/src/DateRangeInput/DateRangeInput.examples';
import { playground as DetailsFixture } from '../../core/src/Details/Details.examples';
import { playground as DialogFixture } from '../../core/src/Dialog/Dialog.examples';
import { playground as FieldFixture } from '../../core/src/Field/Field.examples';
import { playground as FileInputFixture } from '../../core/src/FileInput/FileInput.examples';
import { playground as FormLayoutFixture } from '../../core/src/FormLayout/FormLayout.examples';
import { playground as InputGroupFixture } from '../../core/src/InputGroup/InputGroup.examples';
import { playground as KbdFixture } from '../../core/src/Kbd/Kbd.examples';
import { playground as LightboxFixture } from '../../core/src/Lightbox/Lightbox.examples';
import { playground as ListInputFixture } from '../../core/src/ListInput/ListInput.examples';
import { playground as MenuFixture } from '../../core/src/Menu/Menu.examples';
import { playground as MetadataListFixture } from '../../core/src/MetadataList/MetadataList.examples';
import { playground as MultiSelectFixture } from '../../core/src/MultiSelect/MultiSelect.examples';
import { playground as NavListFixture } from '../../core/src/NavList/NavList.examples';
import { playground as OverflowListFixture } from '../../core/src/OverflowList/OverflowList.examples';
import { playground as PageControlFixture } from '../../core/src/PageControl/PageControl.examples';
import { playground as PaginationFixture } from '../../core/src/Pagination/Pagination.examples';
import { playground as PopoverFixture } from '../../core/src/Popover/Popover.examples';
import { playground as RadioGroupFixture } from '../../core/src/RadioGroup/RadioGroup.examples';
import { playground as SectionFixture } from '../../core/src/Section/Section.examples';
import { playground as SegmentedControlFixture } from '../../core/src/SegmentedControl/SegmentedControl.examples';
import { playground as SelectFixture } from '../../core/src/Select/Select.examples';
import { playground as StepperFixture } from '../../core/src/Stepper/Stepper.examples';
import { playground as TableFixture } from '../../core/src/Table/Table.examples';
import { playground as TabsFixture } from '../../core/src/Tabs/Tabs.examples';
import { playground as TokenizerFixture } from '../../core/src/Tokenizer/Tokenizer.examples';
import { playground as TooltipFixture } from '../../core/src/Tooltip/Tooltip.examples';
import { playground as TreeListFixture } from '../../core/src/TreeList/TreeList.examples';

export interface PlaygroundControl { name: string; required: boolean; kind: 'boolean' | 'text' | 'number' | 'choice'; options?: string[] }
/** A prop the playground holds: a plain value, or the data a component reports through its handler (a date, a list). */
type Leaf = string | number | boolean | null;
type Flat = Leaf | readonly Leaf[] | { readonly [key: string]: Leaf };
export type PlaygroundValue = Flat | readonly Flat[] | { readonly [key: string]: Flat };
export type PlaygroundProps = Record<string, PlaygroundValue>;
/** `fixed`: props the examples file gives, not plain values. `binds`: a state prop and the handler the playground keeps it through. `opener`: the label of the stage's button that opens it. */
export interface PlaygroundEntry { name: string; component: string; defaults: PlaygroundProps; controls: PlaygroundControl[]; fixed: string[]; binds: Record<string, string>; opener?: string }

export const playgroundEntries: PlaygroundEntry[] = [
  {
    "name": "ActionSheet",
    "component": "ActionSheet",
    "defaults": {
      "open": false,
      "label": "This photo"
    },
    "controls": [
      {
        "name": "open",
        "required": true,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "cancelLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {
      "open": "onOpenChange"
    },
    "opener": "Photo options"
  },
  {
    "name": "Avatar",
    "component": "Avatar",
    "defaults": {
      "name": "Ana Lima",
      "size": "md",
      "shape": "circle",
      "status": "online",
      "statusLabel": "Online"
    },
    "controls": [
      {
        "name": "name",
        "required": true,
        "kind": "text"
      },
      {
        "name": "src",
        "required": false,
        "kind": "text"
      },
      {
        "name": "initials",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "xs",
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "shape",
        "required": false,
        "kind": "choice",
        "options": [
          "circle",
          "rounded"
        ]
      },
      {
        "name": "status",
        "required": false,
        "kind": "choice",
        "options": [
          "away",
          "busy",
          "offline",
          "online"
        ]
      },
      {
        "name": "statusLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "surface",
        "required": false,
        "kind": "choice",
        "options": [
          "raised",
          "sunken",
          "surface"
        ]
      },
      {
        "name": "decorative",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Badge",
    "component": "Badge",
    "defaults": {
      "label": "In review",
      "tone": "warning",
      "size": "md"
    },
    "controls": [
      {
        "name": "tone",
        "required": false,
        "kind": "choice",
        "options": [
          "accent",
          "danger",
          "info",
          "neutral",
          "success",
          "warning"
        ]
      },
      {
        "name": "emphasis",
        "required": false,
        "kind": "choice",
        "options": [
          "soft",
          "solid"
        ]
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "icon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Banner",
    "component": "Banner",
    "defaults": {
      "title": "Storage almost full",
      "description": "You have used 9.6 of 10 GB.",
      "tone": "warning"
    },
    "controls": [
      {
        "name": "dismissLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "collapsible",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "toggleLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "defaultOpen",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "title",
        "required": false,
        "kind": "text"
      },
      {
        "name": "fallback",
        "required": false,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "tone",
        "required": false,
        "kind": "choice",
        "options": [
          "danger",
          "info",
          "neutral",
          "success",
          "warning"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Breadcrumb",
    "component": "Breadcrumb",
    "defaults": {
      "label": "Breadcrumb"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "maxItems",
        "required": false,
        "kind": "number"
      },
      {
        "name": "moreLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {}
  },
  {
    "name": "Button",
    "component": "Button",
    "defaults": {
      "label": "Save changes",
      "variant": "primary",
      "size": "md",
      "disabled": false,
      "loading": false
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "destructive",
          "ghost",
          "glass",
          "glass-prominent",
          "link",
          "primary",
          "secondary",
          "tonal"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "startIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "endIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "width",
        "required": false,
        "kind": "choice",
        "options": [
          "content",
          "fill"
        ]
      },
      {
        "name": "edge",
        "required": false,
        "kind": "choice",
        "options": [
          "end",
          "start"
        ]
      },
      {
        "name": "keepFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "id",
        "required": false,
        "kind": "text"
      },
      {
        "name": "expanded",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "ButtonGroup",
    "component": "ButtonGroup",
    "defaults": {
      "label": "Draft actions"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "attached",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "destructive",
          "ghost",
          "glass",
          "glass-prominent",
          "link",
          "primary",
          "secondary",
          "tonal"
        ]
      },
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      },
      {
        "name": "overflow",
        "required": false,
        "kind": "choice",
        "options": [
          "menu",
          "wrap"
        ]
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {}
  },
  {
    "name": "Calendar",
    "component": "Calendar",
    "defaults": {
      "value": "2026-11-19",
      "label": "Due date",
      "today": "2026-11-15"
    },
    "controls": [
      {
        "name": "selection",
        "required": false,
        "kind": "choice",
        "options": [
          "day",
          "range"
        ]
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "month",
        "required": false,
        "kind": "text"
      },
      {
        "name": "min",
        "required": false,
        "kind": "text"
      },
      {
        "name": "max",
        "required": false,
        "kind": "text"
      },
      {
        "name": "today",
        "required": false,
        "kind": "text"
      },
      {
        "name": "monthButtons",
        "required": false,
        "kind": "choice",
        "options": [
          "both",
          "next",
          "previous"
        ]
      },
      {
        "name": "hasWeekNumbers",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "minRangeSpan",
        "required": false,
        "kind": "number"
      },
      {
        "name": "maxRangeSpan",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Card",
    "component": "Card",
    "defaults": {},
    "controls": [
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "floating",
          "outlined",
          "raised",
          "sunken"
        ]
      },
      {
        "name": "padding",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg",
          "none"
        ]
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {}
  },
  {
    "name": "Carousel",
    "component": "Carousel",
    "defaults": {
      "label": "Photos of the house",
      "dots": "over",
      "value": 0
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "dots",
        "required": false,
        "kind": "choice",
        "options": [
          "below",
          "none",
          "over"
        ]
      },
      {
        "name": "itemWidth",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasButtons",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "loop",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "previousLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "nextLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "itemLabel",
      "children"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Checkbox",
    "component": "Checkbox",
    "defaults": {
      "value": false,
      "label": "Email me a weekly summary",
      "description": "Every Monday morning."
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "failedMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "indeterminate",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "CheckboxList",
    "component": "CheckboxList",
    "defaults": {
      "label": "Notify me about"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "hasSelectAll",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "selectAllLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "divided",
          "list"
        ]
      },
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "value",
      "items"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Code",
    "component": "CodeBlock",
    "defaults": {
      "code": "npm run build",
      "label": "Build command",
      "title": "Terminal"
    },
    "controls": [
      {
        "name": "hasLineNumbers",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "startLineNumber",
        "required": false,
        "kind": "number"
      },
      {
        "name": "diff",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "contextLines",
        "required": false,
        "kind": "number"
      },
      {
        "name": "diffLayout",
        "required": false,
        "kind": "choice",
        "options": [
          "split",
          "unified"
        ]
      },
      {
        "name": "wrapped",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "code",
        "required": true,
        "kind": "text"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "title",
        "required": false,
        "kind": "text"
      },
      {
        "name": "language",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasCopyButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "maxHeight",
        "required": false,
        "kind": "number"
      },
      {
        "name": "collapsedLines",
        "required": false,
        "kind": "number"
      },
      {
        "name": "userSelect",
        "required": false,
        "kind": "choice",
        "options": [
          "none",
          "text"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Combobox",
    "component": "Combobox",
    "defaults": {
      "value": null,
      "label": "Country",
      "placeholder": "Choose a country",
      "searchLabel": "Search countries",
      "noMatchesLabel": "No country matches"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "searchLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "searchPlaceholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "noMatchesLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "moreLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasCloseButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "closeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "CommandPalette",
    "component": "CommandPalette",
    "defaults": {
      "open": false,
      "label": "Search commands",
      "placeholder": "Type a command or a place",
      "noMatchesLabel": "No commands match"
    },
    "controls": [
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "inline",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "glass",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "noMatchesLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "promptLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "groups",
      "onSelect"
    ],
    "binds": {
      "open": "onOpenChange"
    },
    "opener": "Open commands"
  },
  {
    "name": "Composer",
    "component": "Composer",
    "defaults": {
      "value": "",
      "label": "Message",
      "placeholder": "Message Kai",
      "sendLabel": "Send"
    },
    "controls": [
      {
        "name": "stopLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "longPasteLength",
        "required": false,
        "kind": "number"
      },
      {
        "name": "sendLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "sending",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "onSubmit"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "CopyButton",
    "component": "CopyButton",
    "defaults": {
      "label": "Copy link"
    },
    "controls": [
      {
        "name": "label",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "destructive",
          "ghost",
          "glass",
          "glass-prominent",
          "link",
          "primary",
          "secondary",
          "tonal"
        ]
      }
    ],
    "fixed": [
      "text"
    ],
    "binds": {}
  },
  {
    "name": "DateInput",
    "component": "DateInput",
    "defaults": {
      "value": null,
      "label": "Start date"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "hasTime",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "step",
        "required": false,
        "kind": "number"
      },
      {
        "name": "dateLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "timeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "min",
        "required": false,
        "kind": "text"
      },
      {
        "name": "max",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "DateRangeInput",
    "component": "DateRangeInput",
    "defaults": {
      "label": "Stay",
      "today": "2026-11-15"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "today",
        "required": false,
        "kind": "text"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "min",
        "required": false,
        "kind": "text"
      },
      {
        "name": "max",
        "required": false,
        "kind": "text"
      },
      {
        "name": "minRangeSpan",
        "required": false,
        "kind": "number"
      },
      {
        "name": "maxRangeSpan",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasCloseButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "closeLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "value"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Details",
    "component": "Details",
    "defaults": {
      "open": false,
      "label": "What counts as an active member?"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "icon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "value",
        "required": false,
        "kind": "text"
      },
      {
        "name": "defaultOpen",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {
      "open": "onOpenChange"
    }
  },
  {
    "name": "Dialog",
    "component": "Dialog",
    "defaults": {
      "open": false,
      "label": "Delete the file?",
      "description": "It goes to the bin for 30 days."
    },
    "controls": [
      {
        "name": "open",
        "required": true,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "contentScrolls",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasCloseButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "closeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "closedBy",
        "required": false,
        "kind": "choice",
        "options": [
          "any",
          "closerequest",
          "none"
        ]
      },
      {
        "name": "glass",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "placement",
        "required": false,
        "kind": "choice",
        "options": [
          "bottom",
          "center",
          "end",
          "start"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg",
          "full"
        ]
      },
      {
        "name": "detents",
        "required": false,
        "kind": "choice",
        "options": [
          "expandable",
          "fit"
        ]
      }
    ],
    "fixed": [
      "actions"
    ],
    "binds": {
      "open": "onOpenChange"
    },
    "opener": "Delete the file"
  },
  {
    "name": "Divider",
    "component": "Divider",
    "defaults": {
      "orientation": "horizontal"
    },
    "controls": [
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      },
      {
        "name": "inset",
        "required": false,
        "kind": "choice",
        "options": [
          "both",
          "none",
          "start"
        ]
      },
      {
        "name": "label",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "EmptyState",
    "component": "EmptyState",
    "defaults": {
      "title": "No notes yet",
      "description": "Notes you write show up here.",
      "size": "md"
    },
    "controls": [
      {
        "name": "title",
        "required": true,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Field",
    "component": "Field",
    "defaults": {
      "label": "Billing period",
      "description": "You can change it later."
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {}
  },
  {
    "name": "FileInput",
    "component": "FileInput",
    "defaults": {
      "label": "Documents",
      "pickLabel": "Choose files",
      "description": "PDF or image, up to 25 MB each"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "pickLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "files",
      "onPick",
      "onRemove",
      "removeLabel",
      "progressLabel"
    ],
    "binds": {}
  },
  {
    "name": "FormLayout",
    "component": "FormLayout",
    "defaults": {},
    "controls": [
      {
        "name": "labelPlacement",
        "required": false,
        "kind": "choice",
        "options": [
          "above",
          "beside"
        ]
      },
      {
        "name": "marks",
        "required": false,
        "kind": "choice",
        "options": [
          "optional",
          "required"
        ]
      }
    ],
    "fixed": [
      "columns",
      "children",
      "actions"
    ],
    "binds": {}
  },
  {
    "name": "Icon",
    "component": "Icon",
    "defaults": {
      "name": "calendar",
      "size": "md"
    },
    "controls": [
      {
        "name": "name",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg",
          "inline"
        ]
      },
      {
        "name": "label",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "IconButton",
    "component": "IconButton",
    "defaults": {
      "label": "Settings",
      "icon": "settings"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "icon",
        "required": true,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "destructive",
          "ghost",
          "glass",
          "glass-prominent",
          "link",
          "primary",
          "secondary",
          "tonal"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "edge",
        "required": false,
        "kind": "choice",
        "options": [
          "end",
          "start"
        ]
      },
      {
        "name": "keepFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasTooltip",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "expanded",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "InfoTip",
    "component": "InfoTip",
    "defaults": {
      "open": false,
      "label": "About seats",
      "content": "A seat is one person who can edit. People who only read are free."
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "content",
        "required": true,
        "kind": "text"
      },
      {
        "name": "placement",
        "required": false,
        "kind": "choice",
        "options": [
          "bottom",
          "end",
          "start",
          "top"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {
      "open": "onOpenChange"
    }
  },
  {
    "name": "InputGroup",
    "component": "InputGroup",
    "defaults": {
      "label": "Price"
    },
    "controls": [
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {}
  },
  {
    "name": "Item",
    "component": "Item",
    "defaults": {
      "label": "Notifications",
      "description": "Mentions and replies",
      "startIcon": "notifications",
      "hasChevron": true
    },
    "controls": [
      {
        "name": "hasChevron",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "selected",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "default",
          "destructive"
        ]
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "descriptionLines",
        "required": false,
        "kind": "number"
      },
      {
        "name": "startIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "density",
        "required": false,
        "kind": "choice",
        "options": [
          "comfortable",
          "compact"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Kbd",
    "component": "Kbd",
    "defaults": {
      "label": "Command K"
    },
    "controls": [
      {
        "name": "label",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      }
    ],
    "fixed": [
      "keys"
    ],
    "binds": {}
  },
  {
    "name": "Lightbox",
    "component": "Lightbox",
    "defaults": {
      "open": false,
      "label": "Photos of the house",
      "value": 0
    },
    "controls": [
      {
        "name": "open",
        "required": true,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "autoPlay",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "closeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasZoom",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "zoomInLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "zoomOutLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "items",
      "itemLabel"
    ],
    "binds": {
      "value": "onChange",
      "open": "onOpenChange"
    },
    "opener": "View photos"
  },
  {
    "name": "ListInput",
    "component": "ListInput",
    "defaults": {
      "label": "Phone numbers",
      "addLabel": "Add a phone number",
      "min": 1,
      "max": 4
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "addLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "max",
        "required": false,
        "kind": "number"
      },
      {
        "name": "min",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [
      "rowKeys",
      "renderRow",
      "onAdd",
      "onRemove",
      "removeLabel"
    ],
    "binds": {}
  },
  {
    "name": "Markdown",
    "component": "Markdown",
    "defaults": {
      "source": "**Bold**, _italic_ and `code`, in a short note."
    },
    "controls": [
      {
        "name": "source",
        "required": true,
        "kind": "text"
      },
      {
        "name": "taskDoneLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "taskOpenLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "userSelect",
        "required": false,
        "kind": "choice",
        "options": [
          "none",
          "text"
        ]
      },
      {
        "name": "hasCodeCopyButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "streaming",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Menu",
    "component": "Menu",
    "defaults": {
      "open": false,
      "label": "Sort by"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "keepOpen",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "glass",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "openOn",
        "required": false,
        "kind": "choice",
        "options": [
          "context",
          "press"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "placement",
        "required": false,
        "kind": "choice",
        "options": [
          "bottom",
          "top"
        ]
      },
      {
        "name": "alignment",
        "required": false,
        "kind": "choice",
        "options": [
          "center",
          "end",
          "start"
        ]
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "items",
      "children"
    ],
    "binds": {
      "open": "onOpenChange"
    }
  },
  {
    "name": "MessageBubble",
    "component": "MessageBubble",
    "defaults": {
      "text": "See you at six?",
      "side": "start",
      "author": "Ana Lima"
    },
    "controls": [
      {
        "name": "text",
        "required": false,
        "kind": "text"
      },
      {
        "name": "streaming",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "side",
        "required": false,
        "kind": "choice",
        "options": [
          "end",
          "start"
        ]
      },
      {
        "name": "author",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasAvatarSpace",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "meta",
        "required": false,
        "kind": "text"
      },
      {
        "name": "status",
        "required": false,
        "kind": "choice",
        "options": [
          "failed",
          "sending",
          "sent"
        ]
      },
      {
        "name": "joinedBefore",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "joinedAfter",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "MetadataList",
    "component": "MetadataList",
    "defaults": {
      "label": "Invoice details"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "layout",
        "required": false,
        "kind": "choice",
        "options": [
          "rows",
          "stacked"
        ]
      },
      {
        "name": "maxItems",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {}
  },
  {
    "name": "MultiSelect",
    "component": "MultiSelect",
    "defaults": {
      "label": "Labels",
      "addLabel": "Add a label"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "addLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasSearch",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasSelectAll",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "selectAllLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "maxTokens",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [
      "value",
      "items",
      "removeLabel"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "NavList",
    "component": "NavList",
    "defaults": {
      "label": "Workspace",
      "value": "inbox"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "rail",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "sections"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "NumberInput",
    "component": "NumberInput",
    "defaults": {
      "value": 2,
      "label": "Guests",
      "decrementLabel": "Fewer guests",
      "incrementLabel": "More guests",
      "min": 1,
      "max": 12
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "min",
        "required": false,
        "kind": "number"
      },
      {
        "name": "max",
        "required": false,
        "kind": "number"
      },
      {
        "name": "step",
        "required": false,
        "kind": "number"
      },
      {
        "name": "decimals",
        "required": false,
        "kind": "number"
      },
      {
        "name": "decrementLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "incrementLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasSteppers",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "prefix",
        "required": false,
        "kind": "text"
      },
      {
        "name": "suffix",
        "required": false,
        "kind": "text"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "OverflowList",
    "component": "OverflowList",
    "defaults": {},
    "controls": [
      {
        "name": "collapseFrom",
        "required": false,
        "kind": "choice",
        "options": [
          "end",
          "start"
        ]
      },
      {
        "name": "minVisible",
        "required": false,
        "kind": "number"
      },
      {
        "name": "label",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "items",
      "renderItem",
      "renderOverflow"
    ],
    "binds": {}
  },
  {
    "name": "PageControl",
    "component": "PageControl",
    "defaults": {
      "label": "Welcome steps",
      "count": 4,
      "value": 0
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "count",
        "required": true,
        "kind": "number"
      },
      {
        "name": "tone",
        "required": false,
        "kind": "choice",
        "options": [
          "accent",
          "on-media"
        ]
      }
    ],
    "fixed": [
      "itemLabel"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Pagination",
    "component": "Pagination",
    "defaults": {
      "label": "Results pages",
      "value": 3,
      "pageCount": 12,
      "previousLabel": "Previous page",
      "nextLabel": "Next page"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "pageCount",
        "required": false,
        "kind": "number"
      },
      {
        "name": "itemCount",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasMore",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "previousLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "nextLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "siblings",
        "required": false,
        "kind": "number"
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "auto",
          "compact",
          "input",
          "pages"
        ]
      },
      {
        "name": "pageSize",
        "required": false,
        "kind": "number"
      },
      {
        "name": "pageSizeLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "pageLabel",
      "positionLabel"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Popover",
    "component": "Popover",
    "defaults": {
      "open": false,
      "title": "Show in the list"
    },
    "controls": [
      {
        "name": "anchor",
        "required": false,
        "kind": "text"
      },
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "openOn",
        "required": false,
        "kind": "choice",
        "options": [
          "interest",
          "press"
        ]
      },
      {
        "name": "hasCloseButton",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "modal",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "openDelayMs",
        "required": false,
        "kind": "number"
      },
      {
        "name": "closeDelayMs",
        "required": false,
        "kind": "number"
      },
      {
        "name": "title",
        "required": false,
        "kind": "text"
      },
      {
        "name": "label",
        "required": false,
        "kind": "text"
      },
      {
        "name": "placement",
        "required": false,
        "kind": "choice",
        "options": [
          "bottom",
          "end",
          "start",
          "top"
        ]
      },
      {
        "name": "alignment",
        "required": false,
        "kind": "choice",
        "options": [
          "center",
          "end",
          "start"
        ]
      },
      {
        "name": "glass",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "content",
      "children"
    ],
    "binds": {
      "open": "onOpenChange"
    }
  },
  {
    "name": "Progress",
    "component": "Progress",
    "defaults": {
      "label": "Uploading photos",
      "value": 40,
      "valueLabel": "3 of 8",
      "size": "md",
      "tone": "accent"
    },
    "controls": [
      {
        "name": "value",
        "required": false,
        "kind": "number"
      },
      {
        "name": "max",
        "required": false,
        "kind": "number"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "valueLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "tone",
        "required": false,
        "kind": "choice",
        "options": [
          "accent",
          "danger",
          "success",
          "warning"
        ]
      },
      {
        "name": "shape",
        "required": false,
        "kind": "choice",
        "options": [
          "bar",
          "ring"
        ]
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "QRCode",
    "component": "QRCode",
    "defaults": {
      "value": "https://lingxia.app",
      "label": "Code for LingXia",
      "size": "md",
      "logo": "public/lingxia-logo.png"
    },
    "controls": [
      {
        "name": "value",
        "required": true,
        "kind": "text"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "level",
        "required": false,
        "kind": "choice",
        "options": [
          "H",
          "L",
          "M",
          "Q"
        ]
      },
      {
        "name": "logo",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "RadioGroup",
    "component": "RadioGroup",
    "defaults": {
      "label": "Delivery",
      "value": "standard"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "card",
          "divided",
          "list"
        ]
      },
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "SearchField",
    "component": "SearchField",
    "defaults": {
      "value": "",
      "label": "Search",
      "clearLabel": "Clear search",
      "placeholder": "Search files"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "resultsLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "resultsLabelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "searchDelayMs",
        "required": false,
        "kind": "number"
      },
      {
        "name": "autoFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "glass",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Section",
    "component": "Section",
    "defaults": {
      "title": "Recent notes",
      "description": "Edited in the last week"
    },
    "controls": [
      {
        "name": "title",
        "required": true,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "action",
      "children"
    ],
    "binds": {}
  },
  {
    "name": "SegmentedControl",
    "component": "SegmentedControl",
    "defaults": {
      "label": "Units",
      "value": "km"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "width",
        "required": false,
        "kind": "choice",
        "options": [
          "content",
          "fill"
        ]
      },
      {
        "name": "keepFocus",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Select",
    "component": "Select",
    "defaults": {
      "value": null,
      "label": "Country",
      "placeholder": "Choose a country"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "items"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Skeleton",
    "component": "Skeleton",
    "defaults": {
      "shape": "text",
      "lines": 3
    },
    "controls": [
      {
        "name": "shape",
        "required": false,
        "kind": "choice",
        "options": [
          "block",
          "circle",
          "text"
        ]
      },
      {
        "name": "textSize",
        "required": false,
        "kind": "choice",
        "options": [
          "body",
          "callout",
          "caption",
          "display",
          "footnote",
          "title"
        ]
      },
      {
        "name": "lines",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Slider",
    "component": "Slider",
    "defaults": {
      "value": 40,
      "label": "Volume",
      "min": 0,
      "max": 100
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "minStepsBetweenThumbs",
        "required": false,
        "kind": "number"
      },
      {
        "name": "valueLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasValueBubble",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "bufferedValue",
        "required": false,
        "kind": "number"
      },
      {
        "name": "min",
        "required": false,
        "kind": "number"
      },
      {
        "name": "max",
        "required": false,
        "kind": "number"
      },
      {
        "name": "step",
        "required": false,
        "kind": "number"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "row",
          "standalone"
        ]
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "StatusDot",
    "component": "StatusDot",
    "defaults": {
      "label": "Running",
      "tone": "success",
      "size": "md",
      "labelHidden": false
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "tone",
        "required": false,
        "kind": "choice",
        "options": [
          "accent",
          "danger",
          "info",
          "neutral",
          "success",
          "warning"
        ]
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "pulsing",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Stepper",
    "component": "Stepper",
    "defaults": {
      "label": "Checkout steps",
      "value": 1
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "doneLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "upcomingLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "errorLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "orientation",
        "required": false,
        "kind": "choice",
        "options": [
          "horizontal",
          "vertical"
        ]
      }
    ],
    "fixed": [
      "steps"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Switch",
    "component": "Switch",
    "defaults": {
      "value": true,
      "label": "Wi-Fi",
      "description": "Join known networks"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "failedMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "row",
          "standalone"
        ]
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Table",
    "component": "Table",
    "defaults": {
      "label": "Invoices"
    },
    "controls": [
      {
        "name": "hasMore",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "maxHeight",
        "required": false,
        "kind": "number"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "layout",
        "required": false,
        "kind": "choice",
        "options": [
          "auto",
          "columns",
          "scroll",
          "stacked"
        ]
      },
      {
        "name": "density",
        "required": false,
        "kind": "choice",
        "options": [
          "comfortable",
          "compact"
        ]
      },
      {
        "name": "emptyLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "emptyHint",
        "required": false,
        "kind": "text"
      },
      {
        "name": "error",
        "required": false,
        "kind": "text"
      },
      {
        "name": "retryLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "presorted",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [
      "value",
      "columns",
      "rows",
      "keyField"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Tabs",
    "component": "Tabs",
    "defaults": {
      "label": "Project",
      "value": "overview"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "width",
        "required": false,
        "kind": "choice",
        "options": [
          "content",
          "fill"
        ]
      }
    ],
    "fixed": [
      "items",
      "children"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "TextArea",
    "component": "TextArea",
    "defaults": {
      "value": "",
      "label": "Comment",
      "placeholder": "Add a comment"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "rows",
        "required": false,
        "kind": "number"
      },
      {
        "name": "maxRows",
        "required": false,
        "kind": "number"
      },
      {
        "name": "inputMode",
        "required": false,
        "kind": "choice",
        "options": [
          "decimal",
          "email",
          "numeric",
          "tel",
          "text"
        ]
      },
      {
        "name": "autoComplete",
        "required": false,
        "kind": "choice",
        "options": [
          "bday",
          "cc-csc",
          "cc-exp",
          "cc-number",
          "country",
          "current-password",
          "email",
          "family-name",
          "given-name",
          "name",
          "new-password",
          "off",
          "on",
          "one-time-code",
          "postal-code",
          "street-address",
          "tel",
          "username"
        ]
      },
      {
        "name": "enterKeyHint",
        "required": false,
        "kind": "choice",
        "options": [
          "done",
          "enter",
          "go",
          "next",
          "previous",
          "search",
          "send"
        ]
      },
      {
        "name": "autoCapitalize",
        "required": false,
        "kind": "choice",
        "options": [
          "characters",
          "none",
          "sentences",
          "words"
        ]
      },
      {
        "name": "spellCheck",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "autoFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "maxLength",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasCount",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "TextInput",
    "component": "TextInput",
    "defaults": {
      "value": "",
      "label": "Email",
      "placeholder": "you@example.com"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "type",
        "required": false,
        "kind": "choice",
        "options": [
          "email",
          "number",
          "password",
          "tel",
          "text"
        ]
      },
      {
        "name": "inputMode",
        "required": false,
        "kind": "choice",
        "options": [
          "decimal",
          "email",
          "numeric",
          "tel",
          "text"
        ]
      },
      {
        "name": "autoComplete",
        "required": false,
        "kind": "choice",
        "options": [
          "bday",
          "cc-csc",
          "cc-exp",
          "cc-number",
          "country",
          "current-password",
          "email",
          "family-name",
          "given-name",
          "name",
          "new-password",
          "off",
          "on",
          "one-time-code",
          "postal-code",
          "street-address",
          "tel",
          "username"
        ]
      },
      {
        "name": "enterKeyHint",
        "required": false,
        "kind": "choice",
        "options": [
          "done",
          "enter",
          "go",
          "next",
          "previous",
          "search",
          "send"
        ]
      },
      {
        "name": "autoCapitalize",
        "required": false,
        "kind": "choice",
        "options": [
          "characters",
          "none",
          "sentences",
          "words"
        ]
      },
      {
        "name": "spellCheck",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "autoFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "maxLength",
        "required": false,
        "kind": "number"
      },
      {
        "name": "readOnly",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "startIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "prefix",
        "required": false,
        "kind": "text"
      },
      {
        "name": "suffix",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Thumbnail",
    "component": "Thumbnail",
    "defaults": {
      "src": "public/photos/photo-1.png",
      "alt": "Coast, November",
      "size": "md"
    },
    "controls": [
      {
        "name": "src",
        "required": true,
        "kind": "text"
      },
      {
        "name": "alt",
        "required": true,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg",
          "full"
        ]
      },
      {
        "name": "ratio",
        "required": false,
        "kind": "choice",
        "options": [
          "landscape",
          "square",
          "wide"
        ]
      },
      {
        "name": "selected",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "removeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "TimeInput",
    "component": "TimeInput",
    "defaults": {
      "value": null,
      "label": "Reminder"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "min",
        "required": false,
        "kind": "text"
      },
      {
        "name": "max",
        "required": false,
        "kind": "text"
      },
      {
        "name": "step",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Timer",
    "component": "Timer",
    "defaults": {
      "seconds": 125,
      "size": "lg",
      "hasHours": false
    },
    "controls": [
      {
        "name": "seconds",
        "required": false,
        "kind": "number"
      },
      {
        "name": "since",
        "required": false,
        "kind": "number"
      },
      {
        "name": "until",
        "required": false,
        "kind": "number"
      },
      {
        "name": "label",
        "required": false,
        "kind": "text"
      },
      {
        "name": "hasHours",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Timestamp",
    "component": "Timestamp",
    "defaults": {
      "value": "2026-11-14T09:42",
      "now": "2026-11-14T10:05"
    },
    "controls": [
      {
        "name": "value",
        "required": true,
        "kind": "text"
      },
      {
        "name": "now",
        "required": false,
        "kind": "text"
      },
      {
        "name": "format",
        "required": false,
        "kind": "choice",
        "options": [
          "date",
          "date-time",
          "relative",
          "time"
        ]
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "ToggleButton",
    "component": "ToggleButton",
    "defaults": {
      "label": "Unread",
      "value": false
    },
    "controls": [
      {
        "name": "icon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "pressedIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "variant",
        "required": false,
        "kind": "choice",
        "options": [
          "ghost",
          "glass",
          "secondary"
        ]
      },
      {
        "name": "keepFocus",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Token",
    "component": "Token",
    "defaults": {
      "label": "Travel",
      "size": "md",
      "selected": false,
      "disabled": false
    },
    "controls": [
      {
        "name": "removeLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "startIcon",
        "required": false,
        "kind": "choice",
        "options": [
          "add",
          "add-circle",
          "add-reaction",
          "align-center",
          "align-end",
          "align-start",
          "archive",
          "arrow-down",
          "arrow-end",
          "arrow-start",
          "arrow-up",
          "attach",
          "blocked",
          "bluetooth",
          "bold",
          "bolt",
          "bookmark",
          "bookmark-filled",
          "calendar",
          "camera",
          "cancel",
          "cart",
          "chart",
          "check",
          "checklist",
          "chevron-down",
          "chevron-end",
          "chevron-start",
          "chevron-up",
          "circle",
          "click",
          "clock",
          "close",
          "cloud",
          "cloud-filled",
          "code",
          "collapse",
          "columns",
          "compass",
          "copy",
          "dark",
          "delete",
          "devices",
          "document",
          "download",
          "edit",
          "error",
          "expand",
          "external-link",
          "file",
          "filter",
          "flag",
          "folder",
          "folder-filled",
          "formula",
          "forward",
          "globe",
          "grid",
          "grip",
          "heading",
          "heart",
          "heart-filled",
          "help",
          "hidden",
          "highlight",
          "history",
          "home",
          "image",
          "images",
          "inbox",
          "info",
          "italic",
          "key",
          "layers",
          "light",
          "like",
          "link",
          "list",
          "location",
          "lock",
          "mail",
          "menu",
          "message",
          "message-filled",
          "microphone",
          "more",
          "more-vertical",
          "mute",
          "note",
          "notifications",
          "notifications-filled",
          "notifications-off",
          "palette",
          "pause",
          "payment",
          "phone",
          "pin",
          "play",
          "print",
          "qr-code",
          "redo",
          "refresh",
          "remove",
          "reply",
          "route",
          "rows",
          "save",
          "search",
          "send",
          "settings",
          "share",
          "shield",
          "shield-filled",
          "sidebar",
          "sign-in",
          "sign-out",
          "sliders",
          "sort",
          "sparkles",
          "star",
          "star-filled",
          "stop",
          "strikethrough",
          "subscript",
          "success",
          "superscript",
          "table",
          "tag",
          "template",
          "terminal",
          "text-input",
          "transfer",
          "underline",
          "undo",
          "unlock",
          "upload",
          "user",
          "users",
          "video",
          "visible",
          "volume",
          "warning",
          "wifi",
          "window",
          "zoom-in",
          "zoom-out"
        ]
      },
      {
        "name": "selected",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md"
        ]
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      }
    ],
    "fixed": [],
    "binds": {}
  },
  {
    "name": "Tokenizer",
    "component": "Tokenizer",
    "defaults": {
      "label": "Tags",
      "placeholder": "Add a tag"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "labelHidden",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "description",
        "required": false,
        "kind": "text"
      },
      {
        "name": "required",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "hasRequiredMark",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "optionalLabel",
        "required": false,
        "kind": "text"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabledMessage",
        "required": false,
        "kind": "text"
      },
      {
        "name": "size",
        "required": false,
        "kind": "choice",
        "options": [
          "sm",
          "md",
          "lg"
        ]
      },
      {
        "name": "placeholder",
        "required": false,
        "kind": "text"
      },
      {
        "name": "loading",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "maxEntries",
        "required": false,
        "kind": "number"
      },
      {
        "name": "hasClear",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "clearLabel",
        "required": false,
        "kind": "text"
      }
    ],
    "fixed": [
      "value",
      "removeLabel"
    ],
    "binds": {
      "value": "onChange"
    }
  },
  {
    "name": "Tooltip",
    "component": "Tooltip",
    "defaults": {
      "content": "Undo",
      "open": false
    },
    "controls": [
      {
        "name": "content",
        "required": true,
        "kind": "text"
      },
      {
        "name": "placement",
        "required": false,
        "kind": "choice",
        "options": [
          "bottom",
          "end",
          "start",
          "top"
        ]
      },
      {
        "name": "open",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "disabled",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "openDelayMs",
        "required": false,
        "kind": "number"
      },
      {
        "name": "closeDelayMs",
        "required": false,
        "kind": "number"
      }
    ],
    "fixed": [
      "children"
    ],
    "binds": {
      "open": "onOpenChange"
    }
  },
  {
    "name": "TreeList",
    "component": "TreeList",
    "defaults": {
      "label": "Folders",
      "value": "coast"
    },
    "controls": [
      {
        "name": "label",
        "required": true,
        "kind": "text"
      },
      {
        "name": "hasLineGuides",
        "required": false,
        "kind": "boolean"
      },
      {
        "name": "density",
        "required": false,
        "kind": "choice",
        "options": [
          "comfortable",
          "compact"
        ]
      }
    ],
    "fixed": [
      "items",
      "defaultOpenBranches"
    ],
    "binds": {
      "value": "onChange"
    }
  }
];

/** The chosen component, drawn from the props in hand; `set` keeps a state prop it reports. */
export function PlaygroundSubject({ name, props, set }: { name: string; props: PlaygroundProps; set: (prop: string, value: PlaygroundValue) => void }) {
  if (name === "ActionSheet") return <ActionSheet {...(ActionSheetFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "Avatar") return <Avatar {...(props as any)} />;
  if (name === "Badge") return <Badge {...(props as any)} />;
  if (name === "Banner") return <Banner {...(props as any)} />;
  if (name === "Breadcrumb") return <Breadcrumb {...(BreadcrumbFixture() as any)} {...(props as any)} />;
  if (name === "Button") return <Button {...(props as any)} />;
  if (name === "ButtonGroup") return <ButtonGroup {...(ButtonGroupFixture() as any)} {...(props as any)} />;
  if (name === "Calendar") return <Calendar {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Card") return <Card {...(CardFixture() as any)} {...(props as any)} />;
  if (name === "Carousel") return <Carousel {...(CarouselFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Checkbox") return <Checkbox {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "CheckboxList") return <CheckboxList {...(CheckboxListFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Code") return <CodeBlock {...(props as any)} />;
  if (name === "Combobox") return <Combobox {...(ComboboxFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "CommandPalette") return <CommandPalette {...(CommandPaletteFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "Composer") return <Composer {...(ComposerFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "CopyButton") return <CopyButton {...(CopyButtonFixture() as any)} {...(props as any)} />;
  if (name === "DateInput") return <DateInput {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "DateRangeInput") return <DateRangeInput {...(DateRangeInputFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Details") return <Details {...(DetailsFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "Dialog") return <Dialog {...(DialogFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "Divider") return <Divider {...(props as any)} />;
  if (name === "EmptyState") return <EmptyState {...(props as any)} />;
  if (name === "Field") return <Field {...(FieldFixture() as any)} {...(props as any)} />;
  if (name === "FileInput") return <FileInput {...(FileInputFixture() as any)} {...(props as any)} />;
  if (name === "FormLayout") return <FormLayout {...(FormLayoutFixture() as any)} {...(props as any)} />;
  if (name === "Icon") return <Icon {...(props as any)} />;
  if (name === "IconButton") return <IconButton {...(props as any)} />;
  if (name === "InfoTip") return <InfoTip {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "InputGroup") return <InputGroup {...(InputGroupFixture() as any)} {...(props as any)} />;
  if (name === "Item") return <Item {...(props as any)} />;
  if (name === "Kbd") return <Kbd {...(KbdFixture() as any)} {...(props as any)} />;
  if (name === "Lightbox") return <Lightbox {...(LightboxFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "ListInput") return <ListInput {...(ListInputFixture() as any)} {...(props as any)} />;
  if (name === "Markdown") return <Markdown {...(props as any)} />;
  if (name === "Menu") return <Menu {...(MenuFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "MessageBubble") return <MessageBubble {...(props as any)} />;
  if (name === "MetadataList") return <MetadataList {...(MetadataListFixture() as any)} {...(props as any)} />;
  if (name === "MultiSelect") return <MultiSelect {...(MultiSelectFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "NavList") return <NavList {...(NavListFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "NumberInput") return <NumberInput {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "OverflowList") return <OverflowList {...(OverflowListFixture() as any)} {...(props as any)} />;
  if (name === "PageControl") return <PageControl {...(PageControlFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Pagination") return <Pagination {...(PaginationFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Popover") return <Popover {...(PopoverFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "Progress") return <Progress {...(props as any)} />;
  if (name === "QRCode") return <QRCode {...(props as any)} />;
  if (name === "RadioGroup") return <RadioGroup {...(RadioGroupFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "SearchField") return <SearchField {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Section") return <Section {...(SectionFixture() as any)} {...(props as any)} />;
  if (name === "SegmentedControl") return <SegmentedControl {...(SegmentedControlFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Select") return <Select {...(SelectFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Skeleton") return <Skeleton {...(props as any)} />;
  if (name === "Slider") return <Slider {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "StatusDot") return <StatusDot {...(props as any)} />;
  if (name === "Stepper") return <Stepper {...(StepperFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Switch") return <Switch {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Table") return <Table {...(TableFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Tabs") return <Tabs {...(TabsFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "TextArea") return <TextArea {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "TextInput") return <TextInput {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Thumbnail") return <Thumbnail {...(props as any)} />;
  if (name === "TimeInput") return <TimeInput {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Timer") return <Timer {...(props as any)} />;
  if (name === "Timestamp") return <Timestamp {...(props as any)} />;
  if (name === "ToggleButton") return <ToggleButton {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Token") return <Token {...(props as any)} />;
  if (name === "Tokenizer") return <Tokenizer {...(TokenizerFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  if (name === "Tooltip") return <Tooltip {...(TooltipFixture() as any)} {...(props as any)} onOpenChange={(next: unknown) => set("open", next as PlaygroundValue)} />;
  if (name === "TreeList") return <TreeList {...(TreeListFixture() as any)} {...(props as any)} onChange={(next: unknown) => set("value", next as PlaygroundValue)} />;
  return null;
}
