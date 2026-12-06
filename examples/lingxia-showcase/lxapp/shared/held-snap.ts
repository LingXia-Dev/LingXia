/** Snap positions the page decides: a pager and a panel whose index lives in page data. */
export interface HeldSnap { page: number; panel: number }
export interface HeldChoice { index: number; slow: boolean }

export const heldSnap = (): HeldSnap => ({ page: 0, panel: 1 });
