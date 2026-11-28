export * from "./generated/authoring.js";
// `Weekday` comes from the View contract; the two are the same 1..7 union.
export { dateParts, fromDateParts, isTimeZone, type DateParts, type TimeZoneOptions, type WallTime } from "@lingxia/types/time";
export type { Format, DateShape, DateOptions, NumberOptions, ListOptions, RelativeTimeUnit, RelativeTimeOptions, DurationUnit, DurationParts, DurationOptions, UnitScaleOptions, TimeShape } from "@lingxia/types/format";
import type { Format } from "@lingxia/types/format";
/** Render-only locale-aware formatter bound to the page's environment (`language`, `timeZone`, `hourCycle`). */
export declare const format: Format;
