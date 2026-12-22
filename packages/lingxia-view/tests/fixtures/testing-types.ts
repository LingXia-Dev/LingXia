// `@lingxia/view/testing` checks the environment a test gives against the page's `Env`.
import { defaultEnv, render } from '../../src/testing/index.js';

const env = defaultEnv({ appearance: 'dark' });
void (env.viewport.width satisfies number);
// @ts-expect-error a misspelled field is caught
defaultEnv({ apperance: 'dark' });
// @ts-expect-error a field takes its own values
defaultEnv({ appearance: 'dim' });
void render('page.tsx', { env: { appearance: 'dark' } });
// @ts-expect-error a misspelled field is caught in render too
void render('page.tsx', { env: { apperance: 'dark' } });
