/// <reference types="@webgpu/types" />
export * from "./generated/authoring.js";
// `Weekday` comes from the View contract; the two are the same 1..7 union.
export { dateParts, fromDateParts, isTimeZone, type DateParts, type TimeZoneOptions, type WallTime } from "@lingxia/logic/time";
export type { Format, DateShape, DateOptions, NumberOptions, ListOptions, RelativeTimeUnit, RelativeTimeOptions, DurationUnit, DurationParts, DurationOptions, UnitScaleOptions, TimeShape } from "@lingxia/logic/format";
import type { Format } from "@lingxia/logic/format";
export type { PageConfig } from "@lingxia/logic/internal/page-config";
/** Locale-aware formatter bound to the page's environment (`language`, `timeZone`, `hourCycle`), in render, handlers and `paintFrame`. */
export declare const format: Format;
