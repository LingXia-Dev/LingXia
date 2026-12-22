import { defineStore } from '@lingxia/logic';

/** Game progress, kept across launches. */
export const scores = defineStore(
  { pond: 0, rides: 0, marble: 0, forest: '', photos: 0 },
  { persist: { key: 'scores' } },
);
