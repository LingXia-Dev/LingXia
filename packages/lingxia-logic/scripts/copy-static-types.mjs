import { copyFile, mkdir } from 'node:fs/promises';

await mkdir(new URL('../dist/generated/', import.meta.url), { recursive: true });
await Promise.all([
  copyFile(new URL('../src/logic-globals.d.ts', import.meta.url), new URL('../dist/logic-globals.d.ts', import.meta.url)),
  copyFile(new URL('../src/generated/logic-web.d.ts', import.meta.url), new URL('../dist/generated/logic-web.d.ts', import.meta.url)),
]);
