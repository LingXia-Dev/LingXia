import { defineStore } from '@lingxia/logic';

/** Best results, kept across launches. */
export const scores = defineStore(
  { pond: 0, rides: 0 },
  { persist: { key: 'scores' } },
);
