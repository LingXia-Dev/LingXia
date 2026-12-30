---
title: 设计系统（Liuli）
description: 用 Liuli 的无障碍组件和图表搭建 GPU 页面，并在命令行里找到合适的组件。
sidebar:
  order: 6
---

**Liuli**（琉璃）是 LingXia 为 GPU View 页面准备的设计系统：按钮、表单项、菜单、底部面板、列表、表格、列表–详情布局等，另有图表包和块文档包。组件以 TSX 源码形式与你的页面一起编译，因此在 Android、iOS、macOS、HarmonyOS 和 Windows 上布局一致、无障碍树一致。Liuli 有自己的版本线，目前为 0.1，组件的属性仍可能随版本调整。

| 包 | 内容 |
|---|---|
| `@liulidesign/core` | 控件、表单项、列表行、对话框与面板、导航、布局部件（`ListDetail`、`Split`、`TopBar`）、图标 |
| `@liulidesign/charts` | 折线图、柱状图、饼图、散点图、雷达图、热力图、矩形树图等图表，以及迷你趋势图和数据卡片 |
| `@liulidesign/jinshu` | 锦书（Jinshu），人与 agent 共同编辑的块文档：查看器、编辑器和差异对比 |

Liuli 只用于 GPU View 页面，不用于 WebView 页面。

## 添加依赖

```bash
npm install @liulidesign/core @liulidesign/charts
```

不需要引入样式表，也不需要包一层 provider。颜色来自应用的主题，所有可见或会被朗读的文字都通过 prop 传入。

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

export function render({ actions }: View) {
  const name = useLocal('');
  return (
    <page className="p-4 gap-3">
      <TextInput bind={name} label="Name" />
      <Button label="Save" variant="primary" disabled={!name.value}
        onClick={() => actions.save({ name: name.value })} />
    </page>
  );
}
```

每个组件从它自己的路径导入（`@liulidesign/core/Button`、`@liulidesign/charts/LineChart`）。

## 找到合适的组件

先用 Liuli 组件，再考虑自己用基础元素拼。`lingxia ui` 按"用户看到的是什么"搜索项目依赖包中的组件目录：

```bash
lingxia ui search "a row with a status"
lingxia ui info Button
```

也可以直接生成整页：`lingxia ui patterns` 列出可用的模式，`lingxia ui scaffold <模式> <页面>` 写出一个页面，连同它的逻辑、文案和测试。

`search` 按匹配度列出每个组件的名称、导入路径和简介；`info` 显示一个组件的导入方式、props（必填的在前）以及带示例的文档位置。`lingxia skill install`（`lingxia new` 和 `lingxia dev` 也会执行）会把 Liuli 自带的 agent skill 装进项目，让 AI 助手同样了解这些组件。

## 主题

Liuli 和你自己的类名读取同一套主题角色（`bg-surface`、`text-muted`、`bg-accent-solid` 等），所以会一起跟随浅色、深色和高对比度。在 lxapp 根目录放一个 `theme.json` 就能给它独立的外观，一个强调色即可推导出其余颜色：

```bash
lingxia theme new       # 从一个强调色开始一个主题文件
lingxia theme check     # 检查浅色、深色、高对比度下的每组对比度
lingxia theme preview   # 在 Runner 中以该主题运行 lxapp
```

任何一组颜色对比度不达标，构建都会失败。没有 `theme.json` 时，页面使用宿主的主题。样式与主题详见 [Styling](../../../view/styling/)（英文）。

你自己的 token（`@theme`、`@utility`、`@font-face`）写在 `theme/index.css` 里；构建会把它应用到每个页面，页面不需要也不能再 import 它。构建还会把主题的字号、圆角、间距和动效档位写到 `.lingxia/theme/tokens.css`。在 `theme.json` 里加上 `"names": "@liulidesign/core"`，这个文件就会同时带上 Liuli 的命名；在 `theme/index.css` 里 `@import "../.lingxia/theme/tokens.css";` 可让编辑器补全它们，WebView 页面的 Tailwind 入口 import 它即可跟随主题。

## 锦书（Jinshu）

`@liulidesign/jinshu`（锦书）为应用页面提供块编辑器，适合由人和 agent 共同撰写的文档。文字在阅读的位置直接编辑，切换时页面不会跳动；输入 `/` 可以插入任意块：标题、列表、表格、代码、公式、分栏，或你自定义的类型。

文档存放在逻辑中。每个 key 对应一个 source，负责加载和保存；显示该文档的页面都绑定到它：

```ts
// pages/doc/index.ts
import { definePage } from '@lingxia/logic';
import { createJinshuSources, emptyJinshuPageState } from '@liulidesign/jinshu/source';
import { api } from '../../shared/api';

const documents = createJinshuSources((key: string) => ({
  load: () => api.load(key),                                             // { doc, version }
  save: ({ doc, baseVersion }) => api.save(key, doc, baseVersion),       // { status: 'saved', version }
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

```tsx
// pages/doc/index.tsx
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { View } from './$types';

export function render({ actions }: View) {
  return (
    <page className="bg-canvas">
      <JinshuEditor channel={actions.syncDoc} docKey="notes" scrollable className="grow basis-0 min-h-0 px-4" />
    </page>
  );
}
```

Agent 通过同一个 source 写入，结果由人决定：

- **有标记**——agent 改过的块带有标记，按一下就能撤销那次改动，不影响人自己的修改。
- **可建议**——`suggest` 模式下，修改以建议的形式留在原处，逐词标出差异，等待接受或拒绝。人正在输入的块，agent 的修改会自动转为建议。
- **可接入**——`createJinshuTools({ documents })` 返回五个 agent 工具（`jinshu_list`、`_read`、`_edit`、`_undo`、`_save`），由宿主提供给它的 agent。

文档以 JSON 保存；设置 `format: 'markdown'` 后保存为普通 Markdown 文件。`JinshuView` 用于阅读，`JinshuDiff` 用于对比两个版本。锦书面向一个人和他们的 agent：两个人保存同一份文档时需要处理版本冲突，不支持多人实时协同。
