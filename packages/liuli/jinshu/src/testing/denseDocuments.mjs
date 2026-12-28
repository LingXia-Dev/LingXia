/** Valid documents of more nodes to a screen than one page draws, each told by what makes it so. */
import { callout, codeBlock, createDocument, details, list, listItem, mathBlock, paragraph, quote, run, table } from '../schema/index.ts';

export const seq = (n, make) => Array.from({ length: n }, (_, i) => make(i));
const rowsOf = rows => rows.join(String.raw` \\ `);
export const FORMULAS = {
  equations: String.raw`\begin{aligned} \nabla \cdot \mathbf{E} &= \frac{\rho}{\varepsilon_0} \\ \nabla \cdot \mathbf{B} &= 0 \\ \nabla \times \mathbf{E} &= -\frac{\partial \mathbf{B}}{\partial t} \\ \nabla \times \mathbf{B} &= \mu_0\mathbf{J} + \mu_0\varepsilon_0\frac{\partial \mathbf{E}}{\partial t} \end{aligned}`,
  matrix: String.raw`\begin{pmatrix} ${rowsOf(seq(6, r => seq(6, c => `a_{${r}${c}}`).join(' & ')))} \end{pmatrix}`,
  derivation: String.raw`\begin{aligned} ${rowsOf(seq(8, i => String.raw`f_{${i}}(x) &= \int_0^{${i}} \frac{\sin(${i}x)}{x^{${i}}}\,dx + \sum_{k=1}^{n} \frac{1}{k^2}`))} \end{aligned}`,
};
/** `n` fractions in one line. */
export const terms = n => seq(n, i => String.raw`\frac{x_{${i}}^2}{\sqrt{y_{${i}}}}`).join('+');

const maths = (n, latex, id) => seq(n, i => mathBlock(latex, { id: `${id}-${i}` }));
const columns = (n, blocks, id = 'cols') => ({ id, type: 'columns', columns: seq(n, c => ({ id: `${id}-${c}`, blocks: blocks(c) })) });
const marked = n => seq(n, i => run(`w${i} `, i % 2 ? { bold: true } : {}));
const code = (n, id) => codeBlock(seq(n, i => `const value${i}: number = compute(${i}, "${i}"); // step ${i}`).join('\n'), { language: 'ts', id });
const packed = (n, id) => codeBlock(seq(n, i => `if (a${i} === 1 && "x" !== b) return [1, "2", 3, "4", null, true]; // c`).join('\n'), { language: 'ts', id });
const steps = (n, inner) => list('ordered', seq(n, i => listItem(`Step ${i}`, { id: `s${i}`, blocks: [inner(`c${i}`)] })), { id: 'steps' });
const media = (type, i, chapters) => ({ id: `v${i}`, type, src: `https://example.com/${i}.${type === 'video' ? 'mp4' : 'mp3'}`, ...(type === 'audio' ? { title: 'Talk' } : {}), durationMs: 600_000, ...(chapters ? { chapters: seq(chapters, c => ({ atMs: c * 1000, title: `Chapter ${c}` })) } : {}) });

const DENSE = {
  '3 columns of 6 matrices': () => [columns(3, c => maths(6, FORMULAS.matrix, `m${c}`))],
  '4 columns of 6 matrices': () => [columns(4, c => maths(6, FORMULAS.matrix, `m${c}`))],
  '3 columns of 5 derivations': () => [columns(3, c => maths(5, FORMULAS.derivation, `m${c}`))],
  '3 columns of 12 lines of 6 fractions': () => [columns(3, c => maths(12, terms(6), `m${c}`))],
  '12 times 3 columns of 4 matrices': () => seq(12, k => columns(3, c => maths(4, FORMULAS.matrix, `m${k}-${c}`), `k${k}`)),
  '4 columns of 14 code blocks of 8 lines': () => [columns(4, c => seq(14, i => code(8, `c${c}-${i}`)))],
  '3 columns of 50 paragraphs of 24 runs': () => [columns(3, c => seq(50, i => paragraph(marked(24), { id: `p${c}-${i}` })))],
  '50 steps of 9 lines of code': () => [steps(50, id => code(9, id))],
  '30 steps of 6 packed lines of code': () => [steps(30, id => packed(6, id))],
  '60 code blocks of 12 packed lines': () => seq(60, i => packed(12, `c${i}`)),
  '85 code blocks of 12 lines': () => seq(85, i => code(12, `c${i}`)),
  'a table of 10 rows of 50 cells of 10 runs': () => [table(seq(50, c => `h${c}`), seq(10, () => seq(50, () => marked(10))), { id: 't' })],
  'a table of 200 rows of 6 cells of 12 runs': () => [table(seq(6, c => `h${c}`), seq(200, () => seq(6, () => marked(12))), { id: 't' })],
  '100 pictures with captions of 60 runs': () => seq(100, i => ({ id: `im${i}`, type: 'image', src: `https://example.com/${i}.png`, alt: 'a', width: 800, height: 80, caption: marked(60) })),
  '60 callouts with titles of 60 runs': () => seq(60, i => ({ ...callout('info', [paragraph('x', { id: `cp${i}` })], { id: `co${i}` }), title: marked(60) })),
  '200 paragraphs of 30 bold links': () => seq(200, i => paragraph(seq(30, j => run(`w${j} `, { link: `https://example.com/${j}`, bold: true })), { id: `p${i}` })),
  '40 lines of 30 fractions': () => maths(40, terms(30), 'm'),
  '30 callouts of 3 lines of 12 fractions': () => seq(30, i => callout('info', maths(3, terms(12), `m${i}`), { id: `c${i}` })),
  '20 open toggles of 8 matrices': () => seq(20, i => ({ ...details('More', maths(8, FORMULAS.matrix, `m${i}`), { id: `d${i}` }), defaultOpen: true })),
  '10 quotes of callouts of lists with code': () => seq(10, i => quote([callout('info', [list('bullet', seq(12, j => listItem(`item ${j}`, { id: `i${i}-${j}`, blocks: [code(8, `c${i}-${j}`)] })), { id: `l${i}` })], { id: `co${i}` })], { id: `q${i}` })),
  '6 videos of 200 chapters': () => seq(6, i => media('video', i, 200)),
  '40 recordings of 40 chapters': () => seq(40, i => media('audio', i, 40)),
};
/** `[name, document]` of each. */
export const denseDocuments = () => Object.entries(DENSE).map(([name, blocks]) => [name, createDocument({ title: 'T', blocks: [paragraph('Alpha', { id: 'first' }), ...blocks(), paragraph('Omega', { id: 'last' })] })]);
/** Six callouts of three long formulas above a list with a formula in each item. */
export const underCallouts = (items = 12, fractions = 9) => createDocument({
  blocks: [
    ...seq(6, i => callout('info', maths(3, terms(14), `m${i}`), { id: `c${i}` })),
    list('bullet', seq(items, k => listItem(k === 3 ? 'write here' : `item ${k}`, { id: `i${k}`, blocks: [mathBlock(terms(fractions), { id: `q${k}` })] })), { id: 'x' }),
    ...seq(8, i => callout('info', maths(3, terms(14), `m${20 + i}`), { id: `c${20 + i}` })),
  ],
});
/** A phone upright and on its side, a window, a tall one. */
export const SCREENS = [[390, 844], [844, 390], [1100, 760], [1100, 1400]];
export const envOf = ([width, height]) => ({ sizeClass: width < 600 ? 'compact' : 'regular', pointer: Math.min(width, height) < 600 ? 'coarse' : 'fine', viewport: { width, height }, textScale: 1 });
