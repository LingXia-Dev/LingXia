/** Movement past which a press becomes a pan, in points: under the smallest platform slop, so a pan never starts on what the engine still counts as a tap. */
export const PAN_START = 8;
/** The shortest swipe, in points: three slops, so a tap that slipped is no swipe. */
export const SWIPE_DISTANCE = 24;
/** The release speed a short swipe needs, in points per second, as platform pagers ask before turning a page. */
export const SWIPE_VELOCITY = 400;
/** A slow drag this long is still a swipe: the content does not follow a swipe, so a deliberate one must count. */
export const SWIPE_FAR = 96;
/** The main axis's displacement over the other's: within about 27° of an axis; a diagonal is no swipe. */
export const SWIPE_AXIS_RATIO = 2;
/** The engine's double-tap window, in ms; waiting longer would never see a second tap. */
export const DOUBLE_TAP_WAIT = 300;
/** How much of the movement past a limit is followed, as a `drag` element follows it. */
export const RUBBER_BAND = 0.35;
/** Seconds of release velocity a glide carries on for, as a `drag` element projects it. */
export const GLIDE = 0.15;
