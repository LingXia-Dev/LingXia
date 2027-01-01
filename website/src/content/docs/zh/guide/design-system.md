---
title: 设计系统（Liuli）
description: 现成的按钮、输入框、列表和图表，在每个平台上都跟随你的主题。
---

**Liuli**（琉璃）是 LingXia 的组件库。有了它，你不必再画一遍按钮，也不必研究日期选择器在读屏软件里该怎么表现。

| 包 | 里面有什么 |
|---|---|
| `@liulidesign/core` | 按钮、输入框、列表、对话框、底部弹层、导航、图标 |
| `@liulidesign/charts` | 折线图、柱状图、饼图、散点图等 |
| `@liulidesign/jinshu` | [文档编辑器](../jinshu/)，供人和自己的助手一起写 |

新项目已经带有 `core`。其他的自己加，例如 `npm install @liulidesign/charts`。

## 使用组件

每个组件从自己的路径引入。不需要样式表，也不需要在外面包一层。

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

## 找到合适的组件

用英文描述你想看到的东西：

```bash
lingxia ui search "a row with a status"
lingxia ui info Button        # 它的属性，以及示例在哪里
```

也可以从整个页面开始，比如设置页或登录页，连 Logic 和测试都有：

```bash
lingxia ui patterns
lingxia ui scaffold settings prefs
```

## 换成你的风格

选一个颜色，写进 `theme.json`，就有了整套主题：

```json
{ "accent": "#0f766e" }
```

浅色、深色和高对比度都由它推算出来。想管得更细，还可以单独设置某些颜色、圆角或字体。见[主题](../../view/theme/)。

```bash
lingxia theme preview
lingxia theme preview themes/ink.json
lingxia theme preview --shots out/
lingxia theme check
```

在 macOS 和 Windows 上，预览命令会直接打开示例工作台，无需构建应用。不指定文件时，预览会使用当前应用或 lxapp 的主题。插件目录和普通文件夹里的 `theme.json` 也能直接预览。没有主题时使用 LingXia 的默认主题。

在 Runner 中选一部手机就能看到窄屏布局。只有应用窗口使用 `shell`，示例页不显示它。要看自己的页面，请运行 `lingxia dev`。

保存主题文件或它继承的文件，示例就会更新。如果校验失败，终端会指出出错的文件，示例继续显示上一次通过校验的主题。按 1–4 选择浅色、深色、高对比度浅色或高对比度深色，按空格或回车依次切换，按 q 退出。

`--shots out/` 会等每种外观绘制完成后截图，然后自动退出，无需终端输入。它只会覆盖该目录中的 `light.png`、`dark.png`、`high-contrast-light.png` 和 `high-contrast-dark.png`。截图失败时，命令会报错退出。

`lingxia theme check` 会找出看不清的文字。构建时也会做同样的检查，对比度不足时会停止构建。

新建的 lxapp 默认跟随宿主的主题。只有页面需要不同的样式时，才给这个 lxapp 单独写一份 `theme.json`。

## 玻璃

菜单和选择器本身就是玻璃效果，不用你做什么。浮在内容上的按钮，写 `variant="glass"`。玻璃只留给浮起来的东西，要读的文字应该放在实色背景上。用户要求减少透明效果，或者设备太慢时，LingXia 会改用实色。

## 让用户自己选

你可以提供一个设置页，让用户挑选颜色和圆角。[Control app](../control-app/) 用 `lx.control.preferences.theme` 来设置，它还能检查一个选择是否看得清，并自动修正。

## 还有几点

- Liuli 还没到 1.0，组件的属性在版本之间可能会变。
- 它只能用在 GPU 页面里，不能用在 React 或 HTML 页面里。
- 你自己的字体和设计变量写在 `theme/index.css` 里，构建会把它用到每个页面。
