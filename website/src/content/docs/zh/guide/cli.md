---
title: CLI
description: lingxia 与 lxdev 各自负责什么，以及为什么参数以 --help 为准。
sidebar:
  order: 13
---

LingXia 提供两个可执行文件。记住它们的分工即可，具体参数以 `--help` 为准。

| 可执行文件 | 负责 | 命令 |
|---|---|---|
| `lingxia` | 项目本身：创建、运行、构建、发布 | `new`、`dev`、`check`、`build`、`package`、`publish`、`gen`、`clean`；`api`、`ui`、`theme`、`i18n`、`icon`、`template`；`device`；`account`、`store`；`doctor`、`pin`、`upgrade`、`skill`、`version` |
| `lxdev` | 一个运行中的 `lingxia dev` 会话 | `sessions`、`doctor`、`logs`、`test`、`mock`、`network`、`app`、`page`、`host`、`browser`、`device`、`desktop` |

`lingxia dev` 负责构建、安装或启动，并维持开发会话。`lxdev` 从不启动会话：它连接、执行一条命令、打印结果然后退出。少数命令会一直运行到结束或被你停止：`logs -f`、`test`、`network devtools`。

```bash
lingxia --help
lingxia new --help
lxdev --help
lxdev page --help
lxdev page find --help
```

`lxdev <命令族> <命令> --help` 给出与当前会话版本匹配的参考。本站不重复这些参数。

## 启动、接管、停止

```bash
lingxia dev                  # 交互式；会话归这个终端所有
lingxia dev --background     # 会话就绪后返回
lingxia dev stop             # 结束本项目的会话
```

每个项目在每个平台上只有一个会话；再次运行 `lingxia dev` 会接管它。不同平台可以并行。有多个会话时，在命令族之前加 `lxdev --session <名称|平台|序号> …`。

## 写代码时的查询

```bash
lingxia check                     # 不构建，列出所有类型错误和编写问题
lingxia api lx.nav.go             # 查逻辑 API 的成员、命名空间、类型或关键词
lingxia ui search "date picker"   # 按用户看到的内容搜索琉璃组件
lingxia ui info DateInput         # 查看一个组件的导入方式和 props
```

## 原生宿主的主界面

```bash
lingxia new my-app -t native-app -p macos,windows -y
lingxia new my-terminal -t native-app --main terminal --control native -y
lingxia new my-browser -t native-app -p windows --main browser --control lxapp -y
```

`--main` 和 `--control` 只适用于原生宿主。`--framework react|html` 选用 WebView 页面而不是 GPU View，`--no-app-service` 让宿主里的 lxapp 不带 JS 逻辑。见 [构建形态](../what-you-build/) 和 [原生宿主应用](../native-host-apps/)。

## 接下来读什么

- [快速开始](../getting-started/) —— 安装并创建项目
- [开发工作流](../development-workflow/) —— 重载、驱动与验证
- [测试](../testing/) —— `@lingxia/test` 与 `lxdev test`
- [Agent 控制](../agent-control/) —— 已交付产品自己的命令行，而不是 `lxdev`
