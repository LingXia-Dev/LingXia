// The fixed texts Liuli's typesetting is judged on, in its own components; `typesetting.mjs` names the sample.
import type { View } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Dialog } from '@liulidesign/core/Dialog';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Markdown } from '@liulidesign/core/Markdown';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { Section } from '@liulidesign/core/Section';
import { Table } from '@liulidesign/core/Table';
import { Tabs } from '@liulidesign/core/Tabs';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';
import { createDocument, heading, paragraph, quote, table } from '@liulidesign/jinshu/schema';

interface Data {
  sample: keyof typeof samples | 'reply';
  isSpaced: boolean;
  /** For `reply`: the characters that have come, whether that is all, and whether lines stay plain until then. */
  shown?: number;
  isDone?: boolean;
  waits?: boolean;
}

const news = '国产大模型2026年上半年报告：推理成本下降47%，中小企业开始用上AI助手';
const council = 'City council approves a new cycling network after months of public debate';
const mixed = [
  '在Settings里打开Bluetooth，等待约30秒；如果没有看到设备，请重启App再试一次。',
  '把 config.json 放进 src/assets 目录，然后运行 npm install，需要 Node.js 22.4.1 以上版本。',
  '会议改到2026年12月31日下午3点，地点在B座1207室，请提前10分钟到。',
  'この機能はiOS 18とAndroid 15で使えます。設定は3分で終わります。',
];
const english = 'Changes are saved as you make them and reach your other devices within a few seconds, so you can close the page at any time.';
const reply = '可以。先在Settings里关掉省电模式，再把App更新到0.41版，然后重新连接设备。多数情况下30秒内就能恢复；如果还是不行，把log.txt发给我，我来看看是哪一步出了问题。';
const files = ['季度报告v2.pdf', '会议纪要2026-12-31.docx', 'IMG_0420副本.png', '安装包v0.41.0（正式版）.zip'];
const spacing = ['使用 GPU 渲染 3 个页面', '使用GPU渲染3个页面', '使用 GPU渲染 3个页面'];
const prices = [
  { name: 'Type-C数据线1米', price: '¥29.90', stock: '库存128件' },
  { name: '蓝牙耳机Air 3', price: '¥1,299', stock: '库存6件' },
  { name: '4K显示器27英寸', price: '¥2,199起', stock: '预计3天到货' },
];
const priceColumns = [{ field: 'name', header: '商品' }, { field: 'price', header: '价格', align: 'end' as const }, { field: 'stock', header: '库存' }];
const guide = `# 安装和更新\n\n${mixed[0]}\n\n## 常见问题\n\n${mixed[2]}\n\n### Before you start\n\n${english}\n\n#### 版本说明\n\n${mixed[1]}`;
const report = createDocument({
  title: news,
  blocks: [
    paragraph(reply, { id: 'p1' }),
    heading(2, council, { id: 'h1' }),
    paragraph(`${english} ${english}`, { id: 'p2' }),
    table(['步骤', '说明'], [['第1步', '打开Settings，关掉省电模式'], ['第2步', '把App更新到0.41版，再重新连接设备']], { id: 't1' }),
    quote([paragraph(mixed[2], { id: 'q2' })], { id: 'q1' }),
  ],
});

const none = () => {};

const samples = {
  lines: () => <view className="gap-3">{[...mixed, ...spacing].map(line => <text key={line} className="text-body text-text">{line}</text>)}</view>,
  code: () => <Markdown source={'行内代码`npm test`和**Bold粗体**、[docs链接](https://example.com)放在一起，再看`src/index.ts`第12行。'} onLinkClick={none} />,
  labels: () => (
    <view className="gap-4">
      <Tabs label="分类" items={[{ value: 'a', label: '全部12' }, { value: 'b', label: 'AI助手' }, { value: 'c', label: '未读3条' }]} value="a" onChange={none} />
      <view className="flex-row flex-wrap gap-2">{['已完成8项', 'Pro会员', 'NEW新品', '第3版'].map(label => <Badge key={label} label={label} />)}</view>
      <view className="gap-1">{files.map(file => <text key={file} className="text-footnote text-text">{file}</text>)}</view>
    </view>
  ),
  prices: () => <Table label="价格" columns={priceColumns} rows={prices} keyField="name" />,
  chat: () => (
    <view className="gap-2">
      <MessageBubble text="周六上午9点在地铁2号线A口见可以吗？" />
      <MessageBubble side="end" text="可以，我大概8:50到。要带iPad吗" />
      <MessageBubble text="带上吧，顺便把PPT第12页再看一遍，那一页的数字好像还是上个月的" />
      <MessageBubble side="end" text="Sounds good, see you there on Saturday morning then" />
    </view>
  ),
  titles: () => (
    <view className="gap-6">
      <Section title={news}><text className="text-body text-text">{mixed[3]}</text></Section>
      <Section title={council}><text className="text-body text-text">How to read a contract</text></Section>
      <EmptyState title="还没有任何同步过的文件" description="把文件放进来以后，会同步到你的其他设备，通常只需要几秒钟。" />
    </view>
  ),
  dialog: () => <Dialog open onOpenChange={none} label={news} description={mixed[2]}><text className="text-body text-text">{english}</text></Dialog>,
  headings: () => <Markdown source={`# ${news}\n\n${mixed[0]}\n\n## ${council}\n\n${english}`} />,
  guide: () => <Markdown source={guide} />,
  comment: () => <Markdown source={guide} size="sm" />,
  article: () => <Markdown source={`${mixed.join('\n\n')}\n\n${english}\n\n${reply}`} />,
  document: () => <JinshuView doc={report} />,
};

export function render({ data }: View<{}, Data>) {
  const { sample, isSpaced, shown = 0, isDone = false, waits = false } = data;
  return (
    <page className={isSpaced ? 'bg-canvas text-autospace' : 'bg-canvas text-no-autospace'}>
      <view className="p-4">
        {sample === 'reply'
          ? <MessageBubble><Markdown source={[...reply].slice(0, shown).join('')} streaming={waits && !isDone} /></MessageBubble>
          : samples[sample]()}
      </view>
    </page>
  );
}
