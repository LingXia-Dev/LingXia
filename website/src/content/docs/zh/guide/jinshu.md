---
title: 文档编辑器（锦书）
description: 在应用里放一份文档，让人和自己的助手一起写。
---

**锦书**（Jinshu）是一个可以放进页面的块编辑器：标题、列表、表格、代码、公式、分栏，还可以加入你自己的块。输入 `/` 就能插入。

它适合一个人和自己的 AI 助手一起写文档，最后怎么改由人决定。

## 用户看到什么

- **助手改过的每一块都有标记。** 按一下就能撤销那处修改，人自己写的内容不受影响。
- **先建议，不擅自改动。** 在 `suggest` 模式下，助手的修改先逐词标在原文处，等人接受或拒绝。如果改的正是人在输入的那一块，它总会变成建议。
- **不会悄悄覆盖。** 文档在别处被改过时，会显示新版本；如果你有还没保存的修改，锦书会问你保留哪一个。

它适合一个人和自己的助手，不支持多人同时输入。

## 加入页面

```bash
npm install @liulidesign/jinshu
```

读取和保存由 Logic 完成，这两个函数由你来写：

```ts
// pages/doc/index.ts
import { definePage } from '@lingxia/logic';
import {
  createJinshuSources, emptyJinshuPageState,
} from '@liulidesign/jinshu/source';
import { api } from '../../shared/api';

const documents = createJinshuSources((key: string) => ({
  // 返回 { doc, version }
  load: () => api.load(key),
  // 返回 { status: 'saved', version }
  save: ({ doc, baseVersion }) => api.save(key, doc, baseVersion),
}));

export default definePage({
  data: { doc: emptyJinshuPageState() },
  setup(page) {
    const shown = documents.bind(page, (d, doc) => { d.doc = doc; });
    return {
      onLoad() { void shown.show('notes'); },
      actions: { syncDoc: documents.serve },
    };
  },
});
```

View 显示编辑器：

```tsx
// pages/doc/index.tsx
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { View } from './$types';

export function render({ actions }: View) {
  return (
    <page className="bg-canvas">
      <JinshuEditor channel={actions.syncDoc} docKey="notes" scrollable
        className="grow basis-0 min-h-0 px-4" />
    </page>
  );
}
```

## 让助手来写

`createJinshuTools` 给你五个工具，交给助手就行：列出、读取、编辑、撤销和保存。它们操作的就是屏幕上那份文档。你要告诉它有哪些文档：

```ts
const tools = createJinshuTools({
  documents,
  list: query => [{ key: 'notes', title: 'Notes' }]
    .filter(d => d.title.includes(query)),
});
```

## 还有几点

- 锦书目前是预览版，名称和属性还可能变。
- 文档存成 JSON；加上 `format: 'markdown'`，就存成普通的 Markdown 文件。
- `JinshuView` 只显示，不编辑。`JinshuDiff` 比较两个版本。
