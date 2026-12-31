---
title: 关于 Logic JS API
description: lx.* 参考里有什么，这些类型从哪里来。
sidebar:
  order: 0
---

**Logic JS API** 是 lxapp 的 Logic 里能用的 JavaScript / TypeScript 接口。最常用的是 `lx`，从 `@lingxia/logic` 导入。`definePage`、`defineApp`、生命周期、错误，以及各种参数和返回值的类型，也都在参考里。

[Logic JS API](../../reference/api/) 按功能分组：导航、界面外壳、文件、媒体、设备、网络和宿主应用，每个 `lx.*` 成员的签名和参数都能查到。如果还不熟悉页面怎么写，先看[页面与逻辑](../../guide/lxapp-pages/)。

:::note
参考由代码自动生成，中英文共用一份，所以内容是英文的。
:::

## 类型从哪里来

这些类型不是手写的文档，而是从源码生成的：

1. 和运行时对应的类型，来自 `crates/lingxia-logic` 里的 Rust 代码。
2. 只在 TypeScript 里有的类型，比如联合类型、回调和生命周期，也声明在同一个地方。
3. `rong-typegen` 根据它们生成 `packages/lingxia-logic/src/generated/logic.ts`，以及 Logic 里可用的 Web API 声明（不含 DOM）。
4. 生成的结果随 `@lingxia/logic` 一起发布，你不用装 Rust，也不用装生成器。
5. 网站构建时读取这个包，生成上面的参考页面。

参考页会标明它对应的包版本，可能比你安装的版本新。想看自己项目里的准确类型，在编辑器里输入 `lx.`，把鼠标停在成员上就行。

## 这里没有的

- View 里用的框架绑定和 hooks 在 `@lingxia/webview` 里（React 用 `@lingxia/webview/react`）。
- 你自己用 Rust 写的原生接口，由命令行工具为项目生成 `@lingxia/native` 来调用，不属于 `lx.*`。
