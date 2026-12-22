// The page runtime the Logic worker runs, which `mount` from `@lingxia/logic/testing` runs in Node.
import { copyFileSync } from 'node:fs';

copyFileSync(
  new URL('../../../crates/lingxia-lxapp/src/appservice/scripts/Page.js', import.meta.url),
  new URL('../page-runtime.js', import.meta.url),
);
