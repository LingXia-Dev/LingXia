// Chinese text may break between any two characters, also inside a word. On the Chinese landing page this marks
// the places between words with <wbr>; global.css then allows a break only there.
import { defineMiddleware } from 'astro:middleware';

const words = new Intl.Segmenter('zh', { granularity: 'word' });
const HAN = /\p{Script=Han}/u;
/** What never starts a line: particles and the short words that lean on the one before. */
const LEANS = /^(?:[的了着过们里上中时后地得器色于次]|之后|之间|[^\p{L}\p{N}]+)$/u;
/** Words the segmenter cuts in two. */
const WHOLE = /两个|字体|品牌|页面|小程序|宿主|更新服务|新版本|运行时|自研|开源|过山车|默认值|不支持|或明或暗|装到|悬停|接入|命令行|输入框|另一个|液态玻璃|桌面窗口|下拉刷新|吸顶标题|虚拟列表|折叠屏|侧边栏|标签栏|标签页|块编辑器|渲染器|发布页|安装包|工具链|触控笔|读屏|语义树|实时会话|换色|即时生效/g;
const KEEP = /^<(script|style|title|pre|code|svg)\b/i;
const TAG = /<!--[\s\S]*?-->|<(?:"[^"]*"|'[^']*'|[^'">])*>/g;

const mark = (text: string) => {
  if (!HAN.test(text)) return text;
  let out = '';
  let before = '';
  // An entity such as &amp; is one piece, not words.
  for (const part of text.split(/(&[^;\s]+;)/)) {
    if (part.startsWith('&')) { out += part; before = part; continue; }
    const inside = new Set([...part.matchAll(WHOLE)].flatMap((m) => Array.from(m[0], (_, i) => m.index + i).slice(1)));
    for (const { segment, index } of words.segment(part)) {
      const between = before && !inside.has(index) && !/[\s（“《]$/u.test(before) && !LEANS.test(segment) && (HAN.test(before) || HAN.test(segment) || /[，。；：、？！）]$/u.test(before));
      out += (between ? '<wbr>' : '') + segment;
      before = segment;
    }
  }
  return out;
};

export const onRequest = defineMiddleware(async (context, next) => {
  const response = await next();
  if (!/\/zh\/?$/.test(context.url.pathname)) return response;
  const html = await response.text();
  let out = '', at = 0, inside = '';
  for (const { 0: tag, index } of html.matchAll(TAG)) {
    const text = html.slice(at, index);
    out += inside ? text : mark(text);
    out += tag;
    at = index + tag.length;
    if (inside) { if (new RegExp(`^</${inside}`, 'i').test(tag)) inside = ''; }
    else inside = tag.endsWith('/>') ? '' : (tag.match(KEEP)?.[1] ?? '');
  }
  return new Response(out + html.slice(at), response);
});
