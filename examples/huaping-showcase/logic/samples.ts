import { type Drawing, FILLS, STROKES, sketch } from '@liulidesign/huaping/schema';

/** Who signs in, and what happens when it fails. */
export const signIn = (): Drawing =>
  sketch()
    .shape('start', 'ellipse', [0, 40, 140, 80], { text: '打开应用', backgroundColor: FILLS.cream })
    .shape('login', 'rectangle', [250, 35, 170, 90], { text: '登录', backgroundColor: FILLS.sky, strokeColor: STROKES.blue, rounded: true })
    .shape('valid', 'diamond', [540, 10, 180, 140], { text: '通过？', backgroundColor: FILLS.mint, strokeColor: STROKES.green })
    .shape('home', 'rectangle', [850, 35, 170, 90], { text: '首页', backgroundColor: FILLS.lilac, strokeColor: STROKES.violet, rounded: true })
    .shape('hint', 'stickynote', [250, 260, 180, 150], { text: '连错五次后\n等十分钟' })
    .arrow('a1', 'start', 'login')
    .arrow('a2', 'login', 'valid')
    .arrow('yes', 'valid', 'home', { text: '是', strokeColor: STROKES.green })
    .arrow('no', { id: 'valid', side: 'bottom' }, { id: 'login', side: 'bottom' }, { text: '否', strokeColor: STROKES.red, strokeStyle: 'dashed', elbowed: true })
    .drawing();

/** Notes from a meeting, sorted into two frames. */
export const ideas = (): Drawing => {
  const plan = sketch();
  const notes = [
    ['离线也能画', '#ffdf6b'], ['手写笔更顺手', FILLS.mint], ['模板库', FILLS.sky],
    ['导出成图片', FILLS.peach], ['多人同时画', FILLS.pink], ['语音批注', FILLS.lilac],
  ] as const;
  notes.forEach(([text, backgroundColor], i) => plan.shape(`n${i}`, 'stickynote', [30 + (i % 3) * 190 + (i > 2 ? 660 : 0), 40, 170, 150], { text, backgroundColor }));
  return plan
    .frame('now', '这一版', { around: ['n0', 'n1', 'n2'] })
    .frame('later', '以后再说', { around: ['n3', 'n4', 'n5'] })
    .pen('mark', [[40, 250], [120, 238], [230, 252], [330, 240], [430, 250], [560, 236]], { strokeColor: STROKES.red, strokeWidth: 2 })
    .text('why', '先做每天都会用到的', [180, 270], { fontSize: 28, strokeColor: STROKES.red })
    .drawing();
};

/** What the server keeps: a plan that is saved by hand. */
export const teamPlan = (): Drawing =>
  sketch()
    .shape('w1', 'rectangle', [0, 0, 200, 80], { text: '第一周：草图', backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
    .shape('w2', 'rectangle', [0, 140, 200, 80], { text: '第二周：原型', backgroundColor: FILLS.mint, fillStyle: 'hachure', strokeColor: STROKES.green })
    .shape('w3', 'rectangle', [0, 280, 200, 80], { text: '第三周：试用', backgroundColor: FILLS.cream, fillStyle: 'hachure', strokeColor: STROKES.yellow })
    .arrow('p1', 'w1', 'w2')
    .arrow('p2', 'w2', 'w3')
    .shape('risk', 'stickynote', [320, 110, 180, 150], { text: '原型要在两台手机上试' })
    .arrow('p3', 'risk', 'w2', { strokeStyle: 'dashed' })
    .drawing();

/** 3,000 elements: what a year of one board comes to. */
export const large = (): Drawing => {
  const plan = sketch();
  const kinds = ['rectangle', 'ellipse', 'diamond', 'stickynote'] as const;
  const fills = [FILLS.sky, FILLS.mint, FILLS.cream, FILLS.pink, FILLS.lilac, FILLS.none];
  for (let i = 0; i < 1000; i++) {
    const [column, row] = [i % 40, Math.floor(i / 40)];
    plan.shape(`s${i}`, kinds[i % 4], [column * 260, row * 200, 150, 100], { text: `第 ${i + 1} 项`, backgroundColor: fills[i % 6] });
    if (column) plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`);
  }
  return plan.drawing();
};
