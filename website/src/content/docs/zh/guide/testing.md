---
title: 测试
description: 像用户那样操作你的应用，并在真实设备上运行测试。
---

LingXia 的测试**在真实的应用里**运行。它在手机或 Runner 里点击、输入、查看，所以测试通过，就说明功能在那里确实可用。

## 写一个测试

```ts
// tests/pages/notes.test.ts
import { test, expect } from '@lingxia/test';

test('a saved note appears in the list', { start: { page: 'notes' } }, async t => {
  const view = t.app.view;
  await view.getByRole('textbox', { name: 'Title' }).fill('Groceries');
  await view.getByRole('button', { name: 'Add' }).click();
  await expect(view.testId('note-list')).toContainText('Groceries');
});
```

打开一个页面，做一件事，再说明结果应该是什么。`start` 会重新启动应用并停在那个页面。用过 Playwright 的话，会觉得很熟悉。

## 运行

先启动 `lingxia dev`，然后：

```bash
lxdev test                                  # tests/ 里的全部
lxdev test tests/pages/notes.test.ts        # 一个文件
lxdev test --grep notes                     # 按名称
lxdev test --changed                        # 你的改动可能影响到的
lxdev test --last-failed                    # 上次失败的
```

每次运行都会在 `test-results/` 里写一份报告，打开 `report.html` 就能看。

## 按名称找元素

用角色和名称：`getByRole('button', { name: 'Add' })`。读屏软件也是这样找到按钮的，所以测试同时证明了你的页面能配合读屏使用。没有名称的东西，比如一个列表，给它加上 `data-testid`，再用 `testId` 找。

不要按类名找。设计一改，类名就变。

## 不用写等待时间

`expect` 会一直看，直到出现你要的结果，或者超时。所以永远不需要写停顿：

```ts
await expect(view.testId('total')).toHaveText('€ 42');
```

写死停顿的测试，在你的电脑上能过，在慢一点的电脑上就会失败。

## 试试出错的情况

出错的情况特别值得测。用 `t.app.network.route(pattern, handler)` 自己应答请求，返回一个错误，看看页面有没有给出有用的提示。

## 从干净的状态开始

测试之间共用应用保存的数据，前一个留下的东西可能影响后一个。让它们在一份空数据上运行，你自己的数据不受影响：

```bash
lxdev test --profile empty
```

在测试里，`t.defer` 登记的清理工作，无论成功失败，最后都会执行。

## 不需要应用的快速测试

有些内容用不着设备。下面这些在普通的 Node 里运行，只要几毫秒：

- **Logic**：`@lingxia/logic/testing` 的 `mount(page)` 运行页面的操作，然后检查它的 `data`。
- **页面内容**：`@lingxia/view/testing` 的 `render(file, { data })` 渲染一个页面，然后查找里面的按钮和文字。

把它们放在 `tests/logic/` 里，用 `npm test` 运行：

```ts
// tests/logic/packing.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import home from '../../pages/home/index.ts';

test('add puts an item on the list', async () => {
  const lx = createLxMock({
    storage: { get: async () => undefined, set: async () => {} },
  });
  const page = await mount(home, { lx });
  await page.actions.add({ text: '头灯' });
  assert.ok(page.data.items.some(item => item.text === '头灯'));
  await page.unmount();
});
```

测试里用替身代替了真正的存储，所以不会真的保存东西。布局、真实输入和设备能力，仍然要用 `lxdev test`。

## 什么值得测

优先测那些坏了不容易发现、后果又麻烦的功能：保存、支付、登录，还有你刚修好的问题。颜色和间距，用眼睛看就行。

## 还有几点

- 还没修好的问题也可以先写测试：`test.fail` 预期它失败，等它开始通过时会提醒你。
- 测试默认用英文运行，可以用 `--language` 指定别的语言。
- 密码用 `--secret-arg` 传入，报告里会隐藏。
