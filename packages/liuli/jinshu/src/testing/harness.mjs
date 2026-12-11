// The render helpers of Liuli core's test harness, bound to this package.
import { fileURLToPath } from 'node:url';
import { harnessFor } from '../../../core/src/testing/harness.mjs';

export const { renderPage, renderExample, described } = harnessFor(fileURLToPath(new URL('../..', import.meta.url)));

export const zh = { env: { language: 'zh-CN' } };
