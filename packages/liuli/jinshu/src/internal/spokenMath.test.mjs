import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage, zh } from '../testing/harness.mjs';

/** What each formula is called, on a page in `env`'s language. */
async function say(formulas, options) {
  const screen = await renderPage(
    linked => `import { spokenMath } from ${JSON.stringify(`${linked}/src/internal/spokenMath`)};
const formulas = ${JSON.stringify(formulas)};
export function render() {
  return <page>{formulas.map((latex, i) => <view key={i} data-testid={'f' + i} aria-label={spokenMath(latex)} role="img" />)}</page>;
}
`,
    options,
  );
  return formulas.map((_, i) => screen.getByTestId(`f${i}`).props.ariaLabel);
}

const cases = [
  ['E = mc^2', 'E equals m c squared', 'E 等于 m c 的平方'],
  ['\\frac{1}{2}', '1 over 2', '2 分之 1'],
  ['\\frac{a+b}{c}', 'the fraction with numerator a plus b, and denominator c,', '分子为 a 加 b、分母为 c 的分式'],
  ['x^{n+1}', 'x to the n plus 1 power', 'x 的 n 加 1 次方'],
  ['a_1 + a_{n-1}', 'a sub 1 plus a sub n minus 1, end sub,', 'a 下标 1 加 a 下标 n 减 1，下标结束'],
  ['-b \\pm \\sqrt{b^2 - 4ac}', 'minus b plus or minus the square root of b squared minus 4 a c, end root,', '负 b 正负 根号 b 的平方 减 4 a c，根号结束'],
  ['\\sqrt[3]{x}', 'the cube root of x', '三次根号 x'],
  ['\\sum_{i=1}^{n} i', 'the sum from i equals 1 to n of i', '从 i 等于 1 到 n 的总和 i'],
  ['\\lim_{x \\to 0} \\sin x', 'the limit as x goes to 0 of sine x', '当 x 趋于 0 时的极限 正弦 x'],
  ['\\int f(x) dx', 'the integral of f open parenthesis x close parenthesis d x', '积分 f 左括号 x 右括号 d x'],
  ['\\alpha \\le \\Omega', 'alpha is at most capital Omega', 'alpha 小于等于 大写 Omega'],
  ["f'(0) = 90^\\circ", 'f prime open parenthesis 0 close parenthesis equals 90 degrees', 'f 撇 左括号 0 右括号 等于 90 度'],
  ['\\log_2 8', 'log base 2 8', '以 2 为底的对数 8'],
  ['\\vec{v} \\in \\mathbb{R}^n', 'v vector is in the real numbers to the n power', '向量 v 属于 实数集 的 n 次方'],
  ['\\binom{n}{k}', 'n choose k', 'n 中取 k 的组合数'],
  ['\\ce{2H2 + O2 -> 2H2O}', '2H2 + O2 yields 2H2O', '2H2 + O2 生成 2H2O'],
  ['\\begin{pmatrix} 1 & 0 \\\\ 0 & 1 \\end{pmatrix}', 'a 2 by 2 matrix: row 1: 1, 0; row 2: 0, 1', '2 行 2 列的矩阵：第 1 行：1、0；第 2 行：0、1'],
  ['😀_𝑥 + \\mathbb{𝑦}', '😀 sub 𝑥 plus 𝑦', '😀 下标 𝑥 加 𝑦'],
  ['|x| = \\begin{cases} x & x \\ge 0 \\\\ -x & x < 0 \\end{cases}', 'vertical bar x vertical bar equals 2 cases: x x is at least 0; minus x x is less than 0', '竖线 x 竖线 等于 分 2 种情况：x x 大于等于 0；负 x x 小于 0'],
];

test('a formula is read in words, not LaTeX, and says where a fraction or a root ends', async () => {
  const [en, cn] = [await say(cases.map(([latex]) => latex)), await say(cases.map(([latex]) => latex), zh)];
  cases.forEach(([latex, english, chinese], i) => assert.deepEqual([en[i], cn[i]], [english, chinese], latex));
});

test('no command of LaTeX is read out: unfinished or unknown formulas still give words', async () => {
  const spoken = await say(['\\frac{1}', '\\sqrt', '\\unknown x']);
  for (const words of spoken) assert.doesNotMatch(words, /[\\{}]/);
});
