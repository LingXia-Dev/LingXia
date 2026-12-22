---
title: 测试
description: 用 @lingxia/test 编写可重复的用例，用 lxdev test 在运行中的应用里执行，并在 Node 中对逻辑和视图做单元测试。
sidebar:
  order: 11
---

LingXia 的测试**在运行中的应用里**执行，而不是针对模拟环境。`lingxia dev` 持有会话，`lxdev test` 把用例加载进去，驱动真实的逻辑和真实的页面——GPU View 或 WebView 都一样。用例通过，就说明这个行为在该平台上确实可用。

用例用 `@lingxia/test` 编写（脚手架生成的项目已经依赖它）。它们运行在**目标设备上**（手机或桌面 Runner）的测试 worker 中，与逻辑和页面相互隔离，所以 `fetch('http://127.0.0.1:…')` 访问的是设备自己的回环地址。保持 `@lingxia/test` 与命令行版本一致。

## 编写用例

```ts
// tests/pages/notes.test.ts
import { test, expect } from '@lingxia/test';

test('saving a note lists it', { start: { page: 'notes' } }, async (t) => {
  await t.app.view.testId('note-title').fill('Groceries');
  await t.app.view.getByRole('button', { name: 'Save' }).click();
  await expect(t.app.view.testId('note-list')).toContainText('Groceries');
});
```

- `{ start: { page } }` 会在用例体执行前把应用重新启动到该页面。
- `t.app.view.testId(id)` 找到 `data-testid="id"` 的元素；`getByRole(role, { name })` 按无障碍角色和名称查找，用的正是读屏软件读的那棵树。给元素一个稳定的 `data-testid`，不要按样式匹配。
- `expect(locator)` 会重试，直到条件成立或超时；`expect(value)` 只检查一次。
- 每个操作都要 `await`：用例是在和另一个进程通信。

用 `t.app.page<typeof page>({ name })` 读取页面逻辑的 `data` 或直接调用它的 action，用 `t.app.logic.eval(({ lx }) => …)` 在逻辑中求值——只用于界面上看不到的东西。被测行为本身要通过界面触发。

## 等待，而不是 sleep

状态什么时候到就什么时候到。等你真正关心的条件：

```ts
await expect(t.app.view.testId('total')).toBeVisible();
await expect.poll(async () => {
  const response = await fetch(statusUrl);
  return (await response.json()).status;
}).toBe('submitted');
```

固定延时是“本机通过、CI 失败”最常见的原因。用 `t.defer` 注册清理，无论成功失败都会执行。用 `t.app.network.route(pattern, handler)` 伪造逻辑的网络请求，经由真实的数据层触达错误和加载状态。

## 按“坏在哪一层”组织

| 目录 | 内容 |
| --- | --- |
| `tests/api/` | 逻辑契约——`lx.*` 和你的 action 返回什么、拒绝什么 |
| `tests/pages/` | 页面行为——渲染、输入、页面内导航 |
| `tests/flows/` | 跨页面的用户流程 |

## 运行

```bash
lingxia dev --background
lxdev test                          # tests/ 下的全部用例
lxdev test tests/pages/notes.test.ts:12
lxdev test --grep checkout
lxdev test --changed                # 只跑未提交改动可能影响的用例
lxdev test --last-failed            # 上次失败的用例
lingxia dev stop
```

迭代时用 `--changed` 或文件路径，修复时用 `--last-failed`，推送前完整跑一次。用 `--arg key=value` 传入参数（用 `t.arg('key')` 读取）；`--secret-arg` 的值在所有报告里都显示为 `***`。除非传入 `--language`，应用以 `en-US` 运行。

结果边跑边打印，并写入 `test-results/<run-id>/`（`report.html`、`report.json`、`junit.xml`）。`lxdev test report` 会再次打印上一次运行的结果。

## 暂存，而不是删除

```ts
test.skip('resumes an interrupted upload', { reason: 'needs the retry API' });

test('reconnects an offline client', async (t) => {
  const offline = await findOfflineClient(t);
  if (!offline) t.skip('this account has no offline client');
  // …
});

test.fail('rejects an over-quota upload', { expected: { code: 'E_QUOTA' } }, async (t) => {
  await uploadLargeFile(t);
});
```

`test.fail` 声明一个已知有问题的用例：预期中的失败报告为 `xfail`，用例体顺利跑完则是意外通过，会让本次运行失败。写明你预期的失败，这样别的失败仍然会报出来。

## 在 Node 中做单元测试

不需要设备的行为，在 Node 里用任意测试框架（`node --test`、vitest）跑得更快：

- **页面逻辑**——`@lingxia/logic/testing` 的 `mount(page, { params, lx })` 用模拟的 `lx`（`createLxMock`）运行页面的 `definePage`，可以调用 action 并断言 `data`。
- **GPU View 组件**——`@lingxia/view/testing` 的 `render(file, { data })` 渲染页面；像读屏一样按角色和名字找元素（`getByRole('button', { name: '保存' })`），用与设备测试相同的动词操作（`click`、`fill`、`type`、`press`、`selectOption`），再读回 `text`、`value`、`checked`。

布局、真实输入和平台行为，仍然需要在设备上用 `lxdev test` 验证。

## 值得写成永久测试的行为

永久用例的价值在于守护不能悄悄改变的契约：API 返回什么、页面如何处理输入、一条流程端到端保证什么。一次性的视觉打磨，直接看运行中的应用更合适。
