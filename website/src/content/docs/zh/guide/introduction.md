---
title: LingXia 是什么？
description: 由 Rust 驱动的跨平台应用运行时，页面在 Android、iOS、macOS、HarmonyOS 与 Windows 上原生渲染。
sidebar:
  order: 1
  label: LingXia 是什么？
---

LingXia（灵匣，意为“承光之器”）是一个**由 Rust 驱动的跨平台应用运行时**。用一套代码构建页面式 **lxapp**，以及承载它们的**原生宿主应用**，交付到 Android、iOS、macOS、HarmonyOS 与 Windows。Linux 支持在规划中，暂无具体时间表。

每个页面都分成两半：

- **视图（View）** 负责绘制页面。默认是 **GPU View**：用 TSX 编写，构建时编译，由 LingXia 的原生渲染器完成布局、文字排版与绘制，不经过任何浏览器引擎。已有的 Web 代码也可以用 React 或 HTML 跑在 WebView 里。
- **逻辑（Logic）** 掌管状态、网络和 `lx.*` 平台 API——运行在 JavaScript 运行时中，需要原生能力时用 Rust。
- **桥（bridge）** 把状态从逻辑送到视图，再把 action 送回逻辑。

同一个页面在五个平台上布局一致、渲染器相同、无障碍树一致；文字默认使用各系统自己的字体，也可以打包自己的字体并在主题中设定；导航栏、文字输入、读屏等仍由宿主以各平台原生的方式提供。

## 适合谁

- 需要把一个产品交付到多个原生平台、又不想维护多套代码的团队。
- 想用类似 React 的写法（TSX、hooks、Tailwind 类名），底层又要原生渲染与原生输入的开发者。
- 想用一个命令行完成创建、运行、测试、发布（`lingxia`），再用一个命令行驱动和检查运行中的应用（`lxdev`）的人。

## 下一步

- [快速开始](../getting-started/) —— 安装命令行并运行第一个 lxapp。
- [架构](../architecture/) —— 视图/桥/逻辑的分工。
- [LxApp 页面](../lxapp-pages/) —— 写一个页面。
- [View 语言](../../../view/) —— 完整的 GPU View 指南（英文）。
- [CLI](../cli/) —— `lingxia` 与 `lxdev` 各自负责什么。
