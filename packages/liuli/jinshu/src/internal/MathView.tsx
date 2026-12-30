import { cx, type Child } from '@lingxia/view';
import { envDelimiters, isFlat, mapChars, mathWeight, nodesToInlineString, parseLatex, spacingOf, SUB_MAP, SUPER_MAP, type MathNode } from './mathParse';
import { drawText } from './InlineRuns';
import { mathRecipe as m } from './MathView.recipe';

function BracketEdge({ kind }: { readonly kind: '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖' }) {
  if (kind === '[') return <view aria-hidden className={m.bracket.squareOpen} />;
  if (kind === ']') return <view aria-hidden className={m.bracket.squareClose} />;
  if (kind === '|') return <view aria-hidden className={m.bracket.bar} />;
  if (kind === '‖') {
    return (
      <view aria-hidden className={m.bracket.doubleBar}>
        <view className={m.bracket.barLine} />
        <view className={m.bracket.barLine} />
      </view>
    );
  }
  if (kind === '(') return <view aria-hidden className={m.bracket.roundOpen} />;
  if (kind === ')') return <view aria-hidden className={m.bracket.roundClose} />;
  return <text aria-hidden className={m.bracket.glyph}>{kind}</text>;
}

// `compact`: a fraction's or a script's smaller type; `tight`: script style, where TeX sets relations and operators without space.
function renderMathNodes(nodes: readonly MathNode[], keyPrefix: string, compact = false, tight = false): Child[] {
  const textCls = compact ? m.text.compact : m.text.base;
  const scriptCls = m.script.text;
  const spacing = tight ? [] : spacingOf(nodes);

  return nodes.map((node, idx) => {
    const key = `${keyPrefix}-${idx}`;
    switch (node.kind) {
      case 'text':
        return (
          <text key={key} className={cx(textCls, node.italic && m.text.italic, node.bold && m.text.bold, node.isUnknown && m.text.unknown)}>
            {node.value}
          </text>
        );
      case 'op': {
        const space = spacing[idx];
        // A face's U+2212 can be narrower than its plus; it takes the plus's width so a sum stays even.
        if (node.value === '−') {
          return (
            <view key={key} className={cx(m.minus.base, space && m.space[space][compact ? 'compact' : 'base'])}>
              <text aria-hidden className={cx(textCls, m.minus.ghost)}>+</text>
              <text className={cx(textCls, m.minus.glyph)}>−</text>
            </view>
          );
        }
        return (
          <text key={key} className={cx(textCls, space && m.space[space][compact ? 'compact' : 'base'])}>
            {node.value}
          </text>
        );
      }
      case 'frac': {
        const inner = (
          <view className={m.frac.base}>
            <view className={m.frac.part}>
              {renderMathNodes(node.num, `${key}-n`, true)}
            </view>
            {!node.noBar && <view aria-hidden className={m.frac.bar} />}
            <view className={m.frac.part}>
              {renderMathNodes(node.den, `${key}-d`, true)}
            </view>
          </view>
        );
        if (node.noBar) {
          return (
            <view key={key} className={m.frac.binomial}>
              <BracketEdge kind="(" />
              {inner}
              <BracketEdge kind=")" />
            </view>
          );
        }
        return <view key={key}>{inner}</view>;
      }
      case 'sqrt':
        return (
          <view key={key} className={m.sqrt.base}>
            {node.index && (
              <view className={m.sqrt.index}>
                <text className={scriptCls}>{nodesToInlineString(node.index)}</text>
              </view>
            )}
            <text className={cx(textCls, m.sqrt.sign)}>√</text>
            <view className={m.sqrt.body}>
              {renderMathNodes(node.body, `${key}-sq`, compact, tight)}
            </view>
          </view>
        );
      case 'overline':
        return (
          <view key={key} className={m.overline.base}>
            {renderMathNodes(node.body, `${key}-ov`, compact, tight)}
          </view>
        );
      case 'underline':
        return (
          <view key={key} className={m.underline.base}>
            {renderMathNodes(node.body, `${key}-un`, compact, tight)}
          </view>
        );
      case 'xarrow':
        return (
          <view key={key} className={m.xarrow.base}>
            <view className={m.row.baseline}>
              {renderMathNodes(node.above, `${key}-xa`, true, true)}
            </view>
            <text className={textCls}>{node.dir === 'right' ? '───→' : '←───'}</text>
            {node.below && (
              <view className={m.row.baseline}>
                {renderMathNodes(node.below, `${key}-xb`, true, true)}
              </view>
            )}
          </view>
        );
      case 'bigop':
        if (node.isTextOp) {
          return (
            <view key={key} className={m.bigop.textOp}>
              <text className={textCls}>{node.symbol}</text>
              {node.sub && (
                <view className={m.row.baseline}>
                  {renderMathNodes(node.sub, `${key}-lsub`, true, true)}
                </view>
              )}
            </view>
          );
        }
        return (
          <view key={key} className={m.bigop.base}>
            <text className={m.bigop.symbol}>{node.symbol}</text>
            {(node.sup || node.sub) && (
              <view className={m.bigop.limits}>
                <view className={m.row.baseline}>
                  {node.sup ? renderMathNodes(node.sup, `${key}-sup`, true, true) : <text className={scriptCls}> </text>}
                </view>
                <view className={m.row.baseline}>
                  {node.sub ? renderMathNodes(node.sub, `${key}-sub`, true, true) : <text className={scriptCls}> </text>}
                </view>
              </view>
            )}
          </view>
        );
      case 'script': {
        // Only treat simple non-nested runs as flat; nested scripts like `e^{-x^2}` render as uniform small text
        // without mixing Unicode `²` and baseline `-` in the same string!
        const toPlainScript = (ns: readonly MathNode[]): string =>
          ns
            .map(n => {
              if (n.kind === 'text' || n.kind === 'op') return n.value;
              if (n.kind === 'script') {
                const b = toPlainScript([n.base]);
                const sp = n.sup ? (mapChars(toPlainScript(n.sup), SUPER_MAP) ?? `^(${toPlainScript(n.sup)})`) : '';
                const sb = n.sub ? (mapChars(toPlainScript(n.sub), SUB_MAP) ?? `_(${toPlainScript(n.sub)})`) : '';
                return `${b}${sb}${sp}`;
              }
              return nodesToInlineString([n]);
            })
            .join('');
        const scriptPart = (ns: readonly MathNode[], suffix: string) =>
          isFlat(ns) ? <text className={scriptCls}>{toPlainScript(ns)}</text> : renderMathNodes(ns, `${key}-${suffix}`, true, true);
        const rowAlign = node.sup && !node.sub ? m.script.raised : node.sub && !node.sup ? m.script.lowered : m.script.centered;
        return (
          <view key={key} className={cx(m.script.base, rowAlign)}>
            {renderMathNodes([node.base], `${key}-b`, compact, tight)}
            <view className={node.sup && node.sub ? m.script.both : undefined}>
              {node.sup && <view className={cx(m.row.baseline, !node.sub && m.script.supOnly)}>{scriptPart(node.sup, 'sup')}</view>}
              {node.sub && <view className={cx(m.row.baseline, !node.sup && m.script.subOnly)}>{scriptPart(node.sub, 'sub')}</view>}
            </view>
          </view>
        );
      }
      case 'env': {
        const { left, right } = envDelimiters(node.envName);
        const isCases = node.envName === 'cases';
        const isAligned = node.envName.startsWith('align') || node.envName === 'split';
        return (
          <view key={key} className={m.env.base}>
            {left && <BracketEdge kind={left as '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖'} />}
            <view className={m.env.rows}>
              {node.rows.map((row, rIdx) => (
                <view key={`${key}-r-${rIdx}`} className={cx(m.env.row, isCases || isAligned ? m.env.rowAligned : m.env.rowMatrix)}>
                  {row.map((cell, cIdx) => (
                    <view
                      key={`${key}-c-${rIdx}-${cIdx}`}
                      className={cx(m.env.cell, isCases || isAligned ? m.env.cellAligned : m.env.cellMatrix)}
                    >
                      {renderMathNodes(cell, `${key}-cell-${rIdx}-${cIdx}`, compact, tight)}
                    </view>
                  ))}
                </view>
              ))}
            </view>
            {right && <BracketEdge kind={right as '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖'} />}
          </view>
        );
      }
    }
  });
}

/**
 * Native GPU View renderer for display LaTeX formulas:
 * stacked fractions, binomials, nth roots, matrices (`pmatrix`/`bmatrix`/`vmatrix`),
 * piecewise `cases`, `aligned` equations, big operators & `\lim`, `\ce{...}` chemistry, and full symbol table.
 */
export function MathFormulaView({ latex, isWritten = false }: { readonly latex: string; /** As its LaTeX, where the page has no room for more. */ readonly isWritten?: boolean }) {
  const nodes = isWritten || mathWeight(latex).isWritten ? [] : parseLatex(latex);
  return (
    <view className={m.root.base}>
      {nodes.length > 0 ? renderMathNodes(nodes, 'm') : drawText(latex, m.text.base)}
    </view>
  );
}
